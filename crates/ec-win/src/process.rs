use std::collections::BTreeSet;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
    GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

/// Process id that owns `hwnd`, or 0.
pub(crate) fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: hwnd may be stale; the call then just returns 0.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// Lowercase executable file name of a process, e.g. `game.exe`.
///
/// Uses PROCESS_QUERY_LIMITED_INFORMATION, which works for other users'
/// and most elevated processes without admin rights.
pub(crate) fn process_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: plain Win32 calls; the handle is closed on every path.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(ec_core::governor::normalize_process_name(&path))
    }
}

/// Executable names of processes that currently show a visible, titled
/// top-level window (suggestions for the exception lists).
pub fn list_window_processes() -> Vec<String> {
    let mut pids: BTreeSet<u32> = BTreeSet::new();

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut BTreeSet passed below, alive for EnumWindows.
        let pids = unsafe { &mut *(lparam.0 as *mut BTreeSet<u32>) };
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        let titled = unsafe { GetWindowTextLengthW(hwnd) } > 0;
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if visible && titled && ex_style & WS_EX_TOOLWINDOW.0 == 0 {
            pids.insert(window_pid(hwnd));
        }
        true.into()
    }

    // SAFETY: the callback only touches `pids`, which outlives the call.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut pids as *mut _ as isize));
    }

    let own = unsafe { GetCurrentProcessId() };
    let names: BTreeSet<String> = pids
        .into_iter()
        .filter(|&pid| pid != own)
        .filter_map(process_name)
        .filter(|n| !matches!(n.as_str(), "explorer.exe" | "applicationframehost.exe"))
        .collect();
    names.into_iter().collect()
}
