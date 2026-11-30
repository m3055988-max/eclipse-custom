//! Resource usage of the app's own process tree (app + WebView2 children),
//! for the load badge on Home. Same accounting as `scripts/measure.ps1`.

use std::collections::{HashMap, HashSet};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_VM_READ,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageSample {
    /// Total kernel + user CPU time of the tree, in 100 ns units.
    pub cpu_time: u64,
    /// Sum of private bytes.
    pub private_bytes: u64,
    pub processes: u32,
}

fn filetime(ft: FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

/// Pids of `root` and all its descendants.
fn process_tree(root: u32) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    // SAFETY: snapshot iteration with a correctly sized entry; handle closed.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return vec![root];
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                children
                    .entry(entry.th32ParentProcessID)
                    .or_default()
                    .push(entry.th32ProcessID);
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    let mut seen = HashSet::new();
    let mut stack = vec![root];
    let mut out = Vec::new();
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        out.push(pid);
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids.iter().copied().filter(|&k| k != 0));
        }
    }
    out
}

/// Samples the current process and its descendants.
pub fn sample_own_tree() -> UsageSample {
    // SAFETY: plain query.
    let root = unsafe { GetCurrentProcessId() };
    let mut sample = UsageSample::default();
    for pid in process_tree(root) {
        // SAFETY: handles are closed on every path; structs are sized.
        unsafe {
            let Ok(h) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                false,
                pid,
            ) else {
                continue;
            };
            let (mut c, mut e, mut k, mut u) = Default::default();
            if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok() {
                sample.cpu_time += filetime(k) + filetime(u);
            }
            let mut mem = PROCESS_MEMORY_COUNTERS_EX {
                cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                ..Default::default()
            };
            if GetProcessMemoryInfo(
                h,
                (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
                mem.cb,
            )
            .is_ok()
            {
                sample.private_bytes += mem.PrivateUsage as u64;
            }
            sample.processes += 1;
            let _ = CloseHandle(h);
        }
    }
    sample
}

/// CPU percent of all logical cores between two samples `wall_secs` apart.
pub fn cpu_percent(prev: &UsageSample, cur: &UsageSample, wall_secs: f64, cores: usize) -> f64 {
    if wall_secs <= 0.0 || cores == 0 {
        return 0.0;
    }
    let busy = cur.cpu_time.saturating_sub(prev.cpu_time) as f64 / 1e7;
    (busy / wall_secs / cores as f64 * 100.0).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_own_process() {
        let s = sample_own_tree();
        assert!(s.processes >= 1);
        assert!(
            s.private_bytes > 1024 * 1024,
            "test process uses some memory"
        );
    }

    #[test]
    fn cpu_percent_math() {
        let a = UsageSample {
            cpu_time: 0,
            ..Default::default()
        };
        // 1 s of CPU over 2 s wall on 4 cores = 12.5 %.
        let b = UsageSample {
            cpu_time: 10_000_000,
            ..Default::default()
        };
        assert!((cpu_percent(&a, &b, 2.0, 4) - 12.5).abs() < 1e-9);
        assert_eq!(cpu_percent(&b, &a, 2.0, 4), 0.0);
        assert_eq!(cpu_percent(&a, &b, 0.0, 4), 0.0);
    }
}
