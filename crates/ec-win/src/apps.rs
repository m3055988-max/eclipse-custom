//! Apps for the dock: running windows, icons, launching, shortcuts, the
//! taskbar's auto-hide state and AppBar registration.
//!
//! COM calls (shortcuts, icons, display names) need COM initialized on the
//! calling thread (`CoInitializeEx`, apartment threaded); the dock thread
//! does that.

use ec_core::dock::{normalize_key, RunningApp, APPS_FOLDER};
use std::collections::HashMap;
use std::path::Path;
use windows::core::{Interface, BOOL, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_LWIN,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItem2, IShellItemImageFactory, IShellLinkW, SHAppBarMessage,
    SHCreateItemFromParsingName, SHGetNameFromIDList, ShellExecuteW, ShellLink, ABE_BOTTOM,
    ABE_LEFT, ABE_RIGHT, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABS_AUTOHIDE, APPBARDATA, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostMessageW, SetForegroundWindow, ShowWindow, GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER, SW_HIDE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOWNA, SW_SHOWNORMAL, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

/// `PKEY_AppUserModel_ID`.
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};
/// `PKEY_FileDescription`.
const PKEY_FILE_DESCRIPTION: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x0CEF7D53_FA64_11D1_A203_0000F81FEDEE),
    pid: 3,
};

fn wide(s: &str) -> HSTRING {
    HSTRING::from(s)
}

/// Full executable path of a process.
pub fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: plain Win32 calls; the handle is closed on every path.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: fills a fixed buffer.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    // SAFETY: writes a u32 of the given size.
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut value as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        )
    };
    ok.is_ok() && value != 0
}

/// Would this window get a taskbar button?
fn is_app_window(hwnd: HWND) -> bool {
    // SAFETY: read-only queries on a window handle (may be stale: then false).
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if ex & WS_EX_APPWINDOW.0 == 0
            && (owned || ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0)
        {
            return false;
        }
    }
    if cloaked(hwnd) {
        return false;
    }
    !matches!(
        class_name(hwnd).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

/// The packaged-app id of a window, if it is a Store app frame.
fn window_aumid(hwnd: HWND) -> Option<String> {
    // SAFETY: COM calls on this thread; PROPVARIANT is cleared after reading.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let mut value: PROPVARIANT = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let text = value.to_string();
        let _ = PropVariantClear(&mut value);
        (!text.is_empty()).then_some(text)
    }
}

/// Running apps with taskbar-like windows, grouped by executable (or by
/// AUMID for Store apps), in z-order of their frontmost window.
/// `names` caches display names between calls.
pub fn running_apps(names: &mut HashMap<String, String>) -> Vec<RunningApp> {
    let mut windows: Vec<HWND> = Vec::new();

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Vec passed below, alive during EnumWindows.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        if is_app_window(hwnd) {
            out.push(hwnd);
        }
        true.into()
    }
    // SAFETY: the callback only touches `windows`, which outlives the call.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize));
    }

    let mut apps: Vec<RunningApp> = Vec::new();
    let mut paths: HashMap<u32, Option<String>> = HashMap::new();
    for hwnd in windows {
        let mut pid = 0u32;
        // SAFETY: hwnd may be stale; pid then stays 0.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let Some(exe) = paths
            .entry(pid)
            .or_insert_with(|| process_path(pid))
            .clone()
        else {
            continue;
        };
        let is_frame = exe.to_lowercase().ends_with("applicationframehost.exe");
        let path = match window_aumid(hwnd) {
            Some(id) if is_frame => format!("{APPS_FOLDER}{id}"),
            _ if is_frame => continue,
            _ => exe,
        };
        let key = normalize_key(&path);
        match apps.iter_mut().find(|a| a.key == key) {
            Some(app) => app.windows.push(hwnd.0 as isize),
            None => {
                let name = names
                    .entry(key.clone())
                    .or_insert_with(|| display_name(&path))
                    .clone();
                apps.push(RunningApp {
                    key,
                    path,
                    name,
                    windows: vec![hwnd.0 as isize],
                });
            }
        }
    }
    apps
}

fn shell_item(path: &str) -> Option<IShellItem> {
    // SAFETY: COM call with a valid wide string.
    unsafe { SHCreateItemFromParsingName(&wide(path), None).ok() }
}

/// A friendly name: the file description of an .exe ("Google Chrome"),
/// otherwise the shell's display name (shortcut or Store app name).
pub fn display_name(path: &str) -> String {
    let fallback = || {
        Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string())
    };
    let Some(item) = shell_item(path) else {
        return fallback();
    };
    // SAFETY: COM calls; returned strings are freed with CoTaskMemFree.
    unsafe {
        if path.to_lowercase().ends_with(".exe") {
            if let Ok(item2) = item.cast::<IShellItem2>() {
                if let Ok(desc) = item2.GetString(&PKEY_FILE_DESCRIPTION) {
                    let text = desc.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(desc.0 as *const _));
                    if !text.trim().is_empty() {
                        return text.trim().to_string();
                    }
                }
            }
        }
        if let Ok(name) = item.GetDisplayName(SIGDN_NORMALDISPLAY) {
            let text = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as *const _));
            if !text.is_empty() {
                return text;
            }
        }
    }
    fallback()
}

/// The executable a shortcut points to (empty for Store-app shortcuts).
pub fn shortcut_target(lnk: &str) -> Option<String> {
    // SAFETY: COM object creation and calls on this thread.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&wide(lnk), STGM_READ)
            .ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
        let target = expand_env(&from_wide(&buf));
        if target.is_empty() {
            // Shell-namespace shortcuts (File Explorer's pin points at
            // "This PC"/"Home") open in explorer.exe.
            let pidl = link.GetIDList().ok()?;
            let name = SHGetNameFromIDList(pidl, SIGDN_DESKTOPABSOLUTEPARSING);
            CoTaskMemFree(Some(pidl as *const _));
            let name = name.ok()?;
            let parsing = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as *const _));
            if parsing.starts_with("::") {
                let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
                return Some(format!(r"{windir}\explorer.exe"));
            }
            return None;
        }
        // Squirrel installers (Discord, Slack…) pin "Update.exe --processStart
        // App.exe": the app's file name is what runs.
        if target.to_lowercase().ends_with(r"\update.exe") {
            let mut args = [0u16; 1024];
            if link.GetArguments(&mut args).is_ok() {
                let args = from_wide(&args);
                let mut words = args.split_whitespace();
                while let Some(w) = words.next() {
                    if w.eq_ignore_ascii_case("--processStart") {
                        if let Some(exe) = words.next() {
                            return Some(exe.trim_matches('"').to_string());
                        }
                    }
                }
            }
        }
        Some(target)
    }
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let var = &after[..end];
                match std::env::var(var) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(var);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Shortcuts pinned to the Windows taskbar, oldest pin first.
pub fn taskbar_pins() -> Vec<String> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let dir =
        Path::new(&appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut pins: Vec<(std::time::SystemTime, String)> = entries
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
        })
        .map(|e| {
            let created = e
                .metadata()
                .and_then(|m| m.created())
                .unwrap_or(std::time::UNIX_EPOCH);
            (created, e.path().to_string_lossy().into_owned())
        })
        .collect();
    pins.sort();
    pins.into_iter().map(|(_, p)| p).collect()
}

/// Premultiplied BGRA pixels of an icon, `size`×`size` or close to it.
pub struct IconPixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// The shell's icon for a file, shortcut or `shell:AppsFolder\…` item.
pub fn icon(path: &str, size: u32) -> Option<IconPixels> {
    let item = shell_item(path)?;
    // SAFETY: COM + GDI calls; the bitmap and DC are released on every path.
    unsafe {
        let factory: IShellItemImageFactory = item.cast().ok()?;
        let side = size.max(16) as i32;
        let bitmap = factory
            .GetImage(
                SIZE { cx: side, cy: side },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?;
        let pixels = bitmap_pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

unsafe fn bitmap_pixels(bitmap: HBITMAP) -> Option<IconPixels> {
    unsafe {
        let mut info = BITMAP::default();
        if GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some(&mut info as *mut _ as *mut _),
        ) == 0
        {
            return None;
        }
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut header,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        premultiply_if_straight(&mut bgra);
        Some(IconPixels {
            width: w as u32,
            height: h as u32,
            bgra,
        })
    }
}

/// Shell icons usually come premultiplied, but not always; a color channel
/// above alpha is only possible with straight alpha.
fn premultiply_if_straight(bgra: &mut [u8]) {
    let straight = bgra
        .chunks_exact(4)
        .any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]);
    if !straight {
        return;
    }
    for p in bgra.chunks_exact_mut(4) {
        let a = u16::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

/// Opens a file, shortcut or `shell:AppsFolder\…` item.
pub fn launch(path: &str) -> bool {
    // SAFETY: ShellExecute with valid wide strings; result > 32 = success.
    let result = unsafe {
        ShellExecuteW(
            None,
            &wide("open"),
            &wide(path),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    result.0 as usize > 32
}

/// Brings a window to the front (restoring it if minimized); when it is
/// already in front, minimizes it, like the taskbar does.
pub fn activate_or_minimize(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: plain window calls; a stale handle makes them fail harmlessly.
    unsafe {
        let front = GetForegroundWindow();
        let front_root = GetAncestor(front, GA_ROOTOWNER);
        if (front == hwnd || front_root == hwnd) && !IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
            return;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// A window's title bar text.
pub fn window_title(hwnd: isize) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: fills a fixed buffer; a stale handle gives 0.
    let n = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(HWND(hwnd as *mut _), &mut buf)
    };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Asks a window to close (it may show a "save changes?" prompt).
pub fn close_window(hwnd: isize) {
    // SAFETY: posting a message to a possibly stale handle is harmless.
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Opens the Start menu (as if the Windows key was pressed).
pub fn open_start_menu() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_LWIN,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [key(Default::default()), key(KEYEVENTF_KEYUP)];
    // SAFETY: two well-formed keyboard inputs.
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn appbar_data(hwnd: Option<HWND>) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd.unwrap_or_default(),
        ..Default::default()
    }
}

/// Is the Windows taskbar set to auto-hide?
pub fn taskbar_autohide() -> bool {
    let mut data = appbar_data(None);
    // SAFETY: documented query with a sized struct.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) };
    state as u32 & ABS_AUTOHIDE != 0
}

/// Turns taskbar auto-hide on or off (the same switch as in Settings).
pub fn set_taskbar_autohide(on: bool) {
    let mut data = appbar_data(None);
    // SAFETY: documented calls with a sized struct.
    unsafe {
        let state = SHAppBarMessage(ABM_GETSTATE, &mut data) as u32;
        let new = if on {
            state | ABS_AUTOHIDE
        } else {
            state & !ABS_AUTOHIDE
        };
        data.lParam = LPARAM(new as isize);
        SHAppBarMessage(ABM_SETSTATE, &mut data);
    }
}

/// Screen edges an AppBar can occupy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Bottom,
    Left,
    Right,
}

impl Edge {
    fn abe(self) -> u32 {
        match self {
            Edge::Bottom => ABE_BOTTOM,
            Edge::Left => ABE_LEFT,
            Edge::Right => ABE_RIGHT,
        }
    }
}

/// Registers `hwnd` as an AppBar; the shell sends `callback` messages to it.
pub fn appbar_register(hwnd: isize, callback: u32) -> bool {
    let mut data = appbar_data(Some(HWND(hwnd as *mut _)));
    data.uCallbackMessage = callback;
    // SAFETY: documented call with a sized struct.
    unsafe { SHAppBarMessage(ABM_NEW, &mut data) != 0 }
}

/// Reserves `thickness` pixels at `edge` of `monitor` [l, t, r, b]; returns
/// the rectangle the shell granted (may be moved by other AppBars).
pub fn appbar_set_pos(hwnd: isize, edge: Edge, monitor: [i32; 4], thickness: i32) -> [i32; 4] {
    let [l, t, r, b] = monitor;
    let mut data = appbar_data(Some(HWND(hwnd as *mut _)));
    data.uEdge = edge.abe();
    data.rc = RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    };
    // SAFETY: documented query/set sequence with a sized struct.
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut data);
        match edge {
            Edge::Bottom => data.rc.top = data.rc.bottom - thickness,
            Edge::Left => data.rc.right = data.rc.left + thickness,
            Edge::Right => data.rc.left = data.rc.right - thickness,
        }
        SHAppBarMessage(ABM_SETPOS, &mut data);
    }
    [data.rc.left, data.rc.top, data.rc.right, data.rc.bottom]
}

pub fn appbar_remove(hwnd: isize) {
    let mut data = appbar_data(Some(HWND(hwnd as *mut _)));
    // SAFETY: documented call with a sized struct.
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut data);
    }
}

/// Tells Explorer that taskbar settings changed (applies alignment live).
pub fn notify_tray_settings() {
    let what = HSTRING::from("TraySettings");
    // SAFETY: documented broadcast; the string outlives the call.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW(
            windows::Win32::UI::WindowsAndMessaging::HWND_BROADCAST,
            windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(what.as_ptr() as isize),
            windows::Win32::UI::WindowsAndMessaging::SMTO_ABORTIFHUNG,
            1000,
            None,
        );
    }
}

/// Every app Start knows about (classic and Store), as (name, launch path).
/// The path is `shell:AppsFolder\<id>`: it launches and gives an icon.
pub fn all_apps() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    // SAFETY: COM enumeration of the Apps folder; strings are freed after use.
    unsafe {
        let Some(folder) = shell_item("shell:AppsFolder") else {
            return out;
        };
        let Ok(items) = folder.BindToHandler::<_, windows::Win32::UI::Shell::IEnumShellItems>(
            None::<&windows::Win32::System::Com::IBindCtx>,
            &windows::Win32::UI::Shell::BHID_EnumItems,
        ) else {
            return out;
        };
        loop {
            let mut batch: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = batch[0].take() else {
                break;
            };
            let text = |kind| {
                item.GetDisplayName(kind).ok().map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                })
            };
            let (Some(name), Some(id)) = (
                text(SIGDN_NORMALDISPLAY),
                text(windows::Win32::UI::Shell::SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            let lower = name.to_lowercase();
            // Uninstallers, readmes and web links are clutter in a launcher.
            if name.trim().is_empty()
                || lower.contains("uninstall")
                || lower.starts_with("удал")
                || id.to_lowercase().ends_with(".url")
                || id.to_lowercase().ends_with(".txt")
                || id.to_lowercase().ends_with(".chm")
                || id.starts_with("http")
            {
                continue;
            }
            out.push((name, format!("{APPS_FOLDER}{id}")));
        }
    }
    out.sort_by_key(|(n, _)| n.to_lowercase());
    out.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    out
}

/// Runs a program with arguments and no window (e.g. `shutdown.exe /r /t 0`).
pub fn run_hidden(exe: &str, args: &str) -> bool {
    // SAFETY: ShellExecute with valid wide strings; result > 32 = success.
    let result = unsafe {
        ShellExecuteW(
            None,
            &wide("open"),
            &wide(exe),
            &wide(args),
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
        )
    };
    result.0 as usize > 32
}

/// Brings our own window to the front even when another app holds the
/// foreground lock (the dock is not the active app when the Win key is used).
pub fn force_foreground(hwnd: isize) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: thread input is attached only for the duration of the call.
    unsafe {
        let front = GetForegroundWindow();
        let front_thread = GetWindowThreadProcessId(front, None);
        let me = GetCurrentThreadId();
        let attach = front_thread != 0 && front_thread != me;
        if attach {
            let _ = AttachThreadInput(me, front_thread, true);
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd));
        if attach {
            let _ = AttachThreadInput(me, front_thread, false);
        }
    }
}

/// Is the system Start menu (or its search) in front?
pub fn system_start_in_front() -> bool {
    // SAFETY: read-only queries on the foreground window.
    let pid = unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(front, Some(&mut pid));
        pid
    };
    process_path(pid).is_some_and(|p| {
        let p = p.to_lowercase();
        p.ends_with("startmenuexperiencehost.exe") || p.ends_with("searchhost.exe")
    })
}

/// Closes the system Start menu (Esc to the foreground window).
pub fn dismiss_system_start() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [
        key(windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0)),
        key(KEYEVENTF_KEYUP),
    ];
    // SAFETY: sized array of keyboard inputs.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Window classes of the taskbar on the primary and other monitors.
const TASKBAR_CLASSES: [&str; 2] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// Is this one of the taskbar windows?
pub fn is_taskbar(hwnd: isize) -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: fills a fixed buffer; a stale handle yields 0.
    let n = unsafe { GetClassNameW(HWND(hwnd as *mut _), &mut buf) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    TASKBAR_CLASSES.contains(&class.as_str())
}

/// All taskbar windows (one per monitor).
pub fn taskbars() -> Vec<isize> {
    let mut out = Vec::new();
    for class in TASKBAR_CLASSES {
        let class = HSTRING::from(class);
        let mut after: Option<HWND> = None;
        loop {
            // SAFETY: plain lookup by class name.
            let next = unsafe { FindWindowExW(None, after, &class, PCWSTR::null()) };
            match next {
                Ok(h) if !h.is_invalid() => {
                    out.push(h.0 as isize);
                    after = Some(h);
                }
                _ => break,
            }
        }
    }
    out
}

/// Process id of Explorer's taskbar (changes when Explorer restarts).
pub fn taskbar_process() -> u32 {
    let Some(&h) = taskbars().first() else {
        return 0;
    };
    let mut pid = 0u32;
    // SAFETY: plain query.
    unsafe { GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid)) };
    pid
}

/// Shows or hides every taskbar window. Returns true if one changed. Explorer
/// shows them again on its own restart, so hiding never outlives Explorer.
pub fn set_taskbars_visible(visible: bool) -> bool {
    let mut changed = false;
    for h in taskbars() {
        let hwnd = HWND(h as *mut _);
        // SAFETY: ShowWindow on another process's top-level window is allowed.
        unsafe {
            if IsWindowVisible(hwnd).as_bool() != visible {
                let _ = ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
                changed = true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_vars_expand() {
        std::env::set_var("EC_TEST_DIR", r"C:\X");
        assert_eq!(expand_env(r"%EC_TEST_DIR%\a.exe"), r"C:\X\a.exe");
        assert_eq!(expand_env(r"%EC_NOPE%\a"), r"%EC_NOPE%\a");
        assert_eq!(expand_env("plain"), "plain");
        assert_eq!(expand_env("50%"), "50%");
    }

    #[test]
    fn straight_alpha_is_premultiplied_once() {
        let mut px = vec![255, 255, 255, 128];
        premultiply_if_straight(&mut px);
        assert_eq!(px, vec![128, 128, 128, 128]);
        let before = px.clone();
        premultiply_if_straight(&mut px);
        assert_eq!(px, before, "already premultiplied is left alone");
    }

    #[test]
    fn running_apps_lists_without_crashing() {
        let mut names = HashMap::new();
        let apps = running_apps(&mut names);
        assert!(apps.iter().all(|a| !a.windows.is_empty()));
    }
}
