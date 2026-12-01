//! Win32 integration of Eclipse Custom.
//!
//! Only data collection and system I/O live here; decisions are made in
//! `ec_core`.

#![cfg(windows)]

pub mod apps;
pub mod cursors;
pub mod glass;
pub mod keys;
mod process;
pub mod usage;
mod watcher;

pub use process::list_window_processes;
pub use watcher::spawn_system_watcher;

/// Current month (1–12) in local time.
pub fn local_month() -> u32 {
    // SAFETY: returns a plain struct.
    u32::from(unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wMonth)
}

/// Local weekday (0 = Monday … 6 = Sunday) and minutes after midnight.
pub fn local_weekday_minute() -> (u8, u16) {
    // SAFETY: returns a plain struct.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    // SYSTEMTIME counts 0 = Sunday.
    let weekday = ((t.wDayOfWeek + 6) % 7) as u8;
    (weekday, t.wHour * 60 + t.wMinute)
}

/// Seconds since the last keyboard or mouse input in this session.
pub fn idle_seconds() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: fills a sized struct; tick counts wrap, so subtract with wrapping.
    unsafe {
        if !GetLastInputInfo(&mut info).as_bool() {
            return 0;
        }
        u64::from(GetTickCount().wrapping_sub(info.dwTime)) / 1000
    }
}

/// Windows build number (CurrentBuild), 0 if unreadable.
pub fn os_build() -> u32 {
    use ec_core::journal::RegValue;
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    match cursors::read_value_in(HKEY_LOCAL_MACHINE, key, "CurrentBuild") {
        Ok(Some(RegValue::String { data } | RegValue::ExpandString { data })) => {
            data.trim().parse().unwrap_or(0)
        }
        _ => 0,
    }
}

/// Windows version for diagnostics, e.g. "Windows 11 Pro 24H2 (build 26100.2605)".
pub fn windows_version() -> String {
    use ec_core::journal::RegValue;
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name: &str| match cursors::read_value_in(HKEY_LOCAL_MACHINE, key, name) {
        Ok(Some(RegValue::String { data } | RegValue::ExpandString { data })) => data,
        Ok(Some(RegValue::Dword { data })) => data.to_string(),
        _ => String::new(),
    };
    let build: u32 = text("CurrentBuild").parse().unwrap_or(0);
    // ProductName still says "Windows 10" on Windows 11; the build decides.
    let eleven = if build >= 22000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let product = text("ProductName").replace("Windows 10", eleven);
    format!(
        "{product} {} (build {build}.{})",
        text("DisplayVersion"),
        text("UBR")
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn os_build_is_windows_11() {
        assert!(super::os_build() >= 22000, "{}", super::os_build());
    }

    #[test]
    fn windows_version_names_a_build() {
        let v = super::windows_version();
        assert!(v.starts_with("Windows "), "{v}");
        assert!(v.contains("(build 2") || v.contains("(build 1"), "{v}");
    }
}
