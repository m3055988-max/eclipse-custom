use windows::core::BOOL;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};

/// Geometry of one monitor in physical pixels (virtual-screen coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    pub monitor: RECT,
    pub work: RECT,
}

impl MonitorRect {
    pub fn width(&self) -> i32 {
        self.monitor.right - self.monitor.left
    }

    pub fn height(&self) -> i32 {
        self.monitor.bottom - self.monitor.top
    }

    /// Y of the ground relative to the monitor top: the top of the taskbar,
    /// or the bottom edge when the taskbar is on another side or auto-hidden.
    pub fn floor(&self) -> i32 {
        self.work.bottom - self.monitor.top
    }
}

pub fn enumerate() -> Vec<MonitorRect> {
    let mut out: Vec<MonitorRect> = Vec::new();

    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        // SAFETY: lparam is the &mut Vec passed below, alive during the call.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<MonitorRect>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            out.push(MonitorRect {
                monitor: info.rcMonitor,
                work: info.rcWork,
            });
        }
        true.into()
    }

    // SAFETY: the callback only touches `out`, which outlives the call.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut out as *mut _ as isize),
        );
    }
    out
}
