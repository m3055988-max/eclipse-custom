//! System cursor scheme: registry access under HKCU and refresh.
//!
//! Every write here is meant to be preceded by a State Journal record of the
//! original value (see `ec_core::journal`); this module only does the I/O.

use ec_core::journal::RegValue;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, REG_DWORD,
    REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETCURSORS,
};

pub const CURSORS_KEY: &str = r"Control Panel\Cursors";
pub const ACCESSIBILITY_KEY: &str = r"Software\Microsoft\Accessibility";

/// Reads a value under HKCU. `Ok(None)` when it does not exist.
pub fn read_value(key: &str, name: &str) -> windows::core::Result<Option<RegValue>> {
    read_value_in(HKEY_CURRENT_USER, key, name)
}

/// Reads a value under any hive (read-only use of HKLM for diagnostics).
pub fn read_value_in(hive: HKEY, key: &str, name: &str) -> windows::core::Result<Option<RegValue>> {
    let (key_w, name_w) = (HSTRING::from(key), HSTRING::from(name));
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    // SAFETY: first call queries type and size only.
    let probe = unsafe {
        RegGetValueW(
            hive,
            &key_w,
            &name_w,
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_RT_REG_DWORD | RRF_NOEXPAND,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
    };
    if probe == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    probe.ok()?;

    let mut buf = vec![0u8; size as usize];
    // SAFETY: buffer sized by the probe above.
    unsafe {
        RegGetValueW(
            hive,
            &key_w,
            &name_w,
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_RT_REG_DWORD | RRF_NOEXPAND,
            Some(&mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()?;
    }
    buf.truncate(size as usize);

    let value = if kind == REG_DWORD {
        let bytes: [u8; 4] = buf
            .get(..4)
            .and_then(|b| b.try_into().ok())
            .unwrap_or([0; 4]);
        RegValue::Dword {
            data: u32::from_le_bytes(bytes),
        }
    } else {
        let wide: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0)
            .collect();
        let data = String::from_utf16_lossy(&wide);
        if kind == REG_EXPAND_SZ {
            RegValue::ExpandString { data }
        } else {
            RegValue::String { data }
        }
    };
    Ok(Some(value))
}

/// Writes (creates or replaces) a value under HKCU.
pub fn write_value(key: &str, name: &str, value: &RegValue) -> windows::core::Result<()> {
    let (key_w, name_w) = (HSTRING::from(key), HSTRING::from(name));
    let (kind, bytes): (REG_VALUE_TYPE, Vec<u8>) = match value {
        RegValue::Dword { data } => (REG_DWORD, data.to_le_bytes().to_vec()),
        RegValue::String { data } | RegValue::ExpandString { data } => {
            let kind = if matches!(value, RegValue::String { .. }) {
                REG_SZ
            } else {
                REG_EXPAND_SZ
            };
            let wide: Vec<u8> = data
                .encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            (kind, wide)
        }
    };
    // SAFETY: pointer and length describe `bytes`.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key_w,
            &name_w,
            kind.0,
            Some(bytes.as_ptr().cast()),
            bytes.len() as u32,
        )
        .ok()
    }
}

/// Deletes a value under HKCU; a missing value is not an error.
pub fn delete_value(key: &str, name: &str) -> windows::core::Result<()> {
    let (key_w, name_w) = (HSTRING::from(key), HSTRING::from(name));
    // SAFETY: plain registry call.
    let err = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key_w, PCWSTR(name_w.as_ptr())) };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    err.ok()
}

/// Applies or restores a value: `None` deletes it.
pub fn set_or_delete(key: &str, name: &str, value: Option<&RegValue>) -> windows::core::Result<()> {
    match value {
        Some(v) => write_value(key, name, v),
        None => delete_value(key, name),
    }
}

/// Makes Windows reload the cursor scheme and size from the registry.
pub fn refresh_cursors() -> windows::core::Result<()> {
    // SAFETY: documented broadcast-style system call without buffers.
    let result = unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    match result {
        // SPI_SETCURSORS can return FALSE without setting a last error even
        // though the cursors were reloaded; an error code of 0 is success.
        Err(e) if e.code().is_ok() => {
            log::info!("SPI_SETCURSORS returned FALSE with no error code; treated as success");
            Ok(())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, BITMAP, HGDIOBJ};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyCursor, GetIconInfo, LoadImageW, HCURSOR, HICON, ICONINFO, IMAGE_CURSOR,
        LR_LOADFROMFILE,
    };

    fn content() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/cursors")
    }

    /// Loads a cursor file at a requested size; returns the bitmap width.
    fn loaded_width(path: &std::path::Path, size: i32) -> Option<i32> {
        let path = HSTRING::from(path.as_os_str());
        // SAFETY: load, inspect and free a cursor; all handles are released.
        unsafe {
            let handle = LoadImageW(None, &path, IMAGE_CURSOR, size, size, LR_LOADFROMFILE).ok()?;
            let mut info = ICONINFO::default();
            GetIconInfo(HICON(handle.0), &mut info).ok()?;
            let bmp = if !info.hbmColor.is_invalid() {
                info.hbmColor
            } else {
                info.hbmMask
            };
            let mut bitmap = BITMAP::default();
            GetObjectW(
                HGDIOBJ(bmp.0),
                size_of::<BITMAP>() as i32,
                Some((&mut bitmap as *mut BITMAP).cast()),
            );
            let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
            let _ = DestroyCursor(HCURSOR(handle.0));
            Some(bitmap.bmWidth)
        }
    }

    #[test]
    fn every_built_in_cursor_loads_at_requested_sizes() {
        let mut checked = 0;
        for set in std::fs::read_dir(content()).expect("content/cursors exists") {
            let set = set.unwrap().path();
            for file in std::fs::read_dir(&set).unwrap() {
                let file = file.unwrap().path();
                let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
                if ext != "cur" && ext != "ani" {
                    continue;
                }
                for size in [32, 64] {
                    let w = loaded_width(&file, size);
                    assert_eq!(w, Some(size), "{} at {size}px", file.display());
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 6 * 17);
    }

    #[test]
    fn registry_roundtrip_in_scratch_key() {
        let key = r"Software\EclipseCustom\Test";
        let s = RegValue::ExpandString {
            data: r"%LOCALAPPDATA%\x.cur".into(),
        };
        write_value(key, "S", &s).unwrap();
        assert_eq!(read_value(key, "S").unwrap(), Some(s));
        write_value(key, "D", &RegValue::Dword { data: 48 }).unwrap();
        assert_eq!(
            read_value(key, "D").unwrap(),
            Some(RegValue::Dword { data: 48 })
        );
        delete_value(key, "S").unwrap();
        delete_value(key, "S").unwrap();
        assert_eq!(read_value(key, "S").unwrap(), None);
        delete_value(key, "D").unwrap();
        // Remove the scratch key itself.
        unsafe {
            let _ = windows::Win32::System::Registry::RegDeleteTreeW(
                HKEY_CURRENT_USER,
                &HSTRING::from(r"Software\EclipseCustom"),
            );
        }
    }
}
