//! Cursor sets: listing, applying, size, restoring, importing and seasonal
//! switching. Every registry change is journaled first (ADR-0035).

use crate::state::AppState;
use ec_core::cursors::{
    is_valid_set_id, parse_install_inf, CursorCategory, CursorRole, CursorSetManifest,
    LocalizedName,
};
use ec_core::journal::{Area, Journal, RegValue};
use ec_core::settings::{cursor_base_size, cursor_size_step, Settings};
use ec_win::cursors::{self as reg, ACCESSIBILITY_KEY, CURSORS_KEY};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

const SCHEME_SOURCE: &str = "Scheme Source";
const BASE_SIZE: &str = "CursorBaseSize";
const ACCESSIBILITY_SIZE: &str = "CursorSize";
const USER_PREFIX: &str = "user-";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorSetInfo {
    pub id: String,
    pub name: LocalizedName,
    pub categories: Vec<CursorCategory>,
    pub builtin: bool,
}

fn builtin_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("cursors"))
}

/// Where applied and imported sets live; registry paths point here, so they
/// stay valid across app updates.
fn installed_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .local_data_dir()
        .map_err(|e| e.to_string())?
        .join("EclipseCustom")
        .join("cursors"))
}

fn read_manifest(dir: &Path) -> Option<CursorSetManifest> {
    let text = fs::read_to_string(dir.join("manifest.json")).ok()?;
    let manifest: CursorSetManifest =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    manifest.validate().ok()?;
    (dir.file_name()?.to_str()? == manifest.id).then_some(manifest)
}

fn manifests_in(dir: &Path) -> Vec<CursorSetManifest> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<CursorSetManifest> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| read_manifest(&e.path()))
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

fn info(m: &CursorSetManifest, builtin: bool) -> CursorSetInfo {
    CursorSetInfo {
        id: m.id.clone(),
        name: m.name.clone(),
        categories: m.categories.clone(),
        builtin,
    }
}

/// Built-in sets in a fixed order, then the user's imported sets.
pub fn list<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<CursorSetInfo>, String> {
    const ORDER: [&str; 6] = ["eclipse", "snow", "minimal", "glass", "neon", "pixel"];
    let mut builtin = manifests_in(&builtin_dir(app)?);
    builtin.sort_by_key(|m| {
        ORDER
            .iter()
            .position(|id| *id == m.id)
            .unwrap_or(ORDER.len())
    });
    let user = manifests_in(&installed_dir(app)?)
        .into_iter()
        .filter(|m| m.id.starts_with(USER_PREFIX));
    Ok(builtin
        .iter()
        .map(|m| info(m, true))
        .chain(user.map(|m| info(&m, false)))
        .collect())
}

fn find<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<(PathBuf, CursorSetManifest), String> {
    if !is_valid_set_id(id) {
        return Err(format!("invalid cursor set id: {id}"));
    }
    for dir in [builtin_dir(app)?.join(id), installed_dir(app)?.join(id)] {
        if let Some(m) = read_manifest(&dir) {
            return Ok((dir, m));
        }
    }
    Err(format!("cursor set not found: {id}"))
}

/// Records the current value of each (key, name) before the first change.
fn journal_originals(
    state: &AppState,
    journal: &mut Journal,
    values: &[(&str, &str)],
) -> Result<(), String> {
    let mut changed = false;
    for &(key, name) in values {
        let current = reg::read_value(key, name).map_err(|e| e.to_string())?;
        changed |= journal.record(Area::Cursors, key, name, current);
    }
    if changed {
        // Persist before touching the system: a crash must not lose originals.
        state
            .journal_store
            .save(journal)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn scheme_values() -> Vec<(&'static str, &'static str)> {
    let mut v: Vec<(&str, &str)> = CursorRole::ALL
        .iter()
        .map(|r| (CURSORS_KEY, r.registry_name()))
        .collect();
    v.push((CURSORS_KEY, ""));
    v.push((CURSORS_KEY, SCHEME_SOURCE));
    v
}

pub fn apply<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<Settings, String> {
    let (src, manifest) = find(app, id)?;
    let dest = installed_dir(app)?.join(id);
    if src != dest {
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        for file in manifest.files.values() {
            fs::copy(src.join(file), dest.join(file)).map_err(|e| format!("{file}: {e}"))?;
        }
        fs::copy(src.join("manifest.json"), dest.join("manifest.json"))
            .map_err(|e| e.to_string())?;
    }

    let state = app.state::<AppState>();
    {
        let mut journal = state.journal();
        journal_originals(&state, &mut journal, &scheme_values())?;
        for role in CursorRole::ALL {
            // An empty value means "Windows default" for roles the set lacks.
            let path = manifest
                .file_for(role)
                .map(|f| dest.join(f).display().to_string())
                .unwrap_or_default();
            reg::write_value(
                CURSORS_KEY,
                role.registry_name(),
                &RegValue::ExpandString { data: path },
            )
            .map_err(|e| e.to_string())?;
        }
        reg::write_value(
            CURSORS_KEY,
            "",
            &RegValue::String {
                data: format!("Eclipse Custom — {}", manifest.name.en),
            },
        )
        .map_err(|e| e.to_string())?;
        // 1 = user scheme (as written by the Mouse control panel).
        reg::write_value(CURSORS_KEY, SCHEME_SOURCE, &RegValue::Dword { data: 1 })
            .map_err(|e| e.to_string())?;
    }
    let refresh = std::time::Instant::now();
    reg::refresh_cursors().map_err(|e| e.to_string())?;
    log::info!("cursor refresh took {} ms", refresh.elapsed().as_millis());
    state.update_settings(|s| s.cursor_set = Some(manifest.id.clone()))
}

/// Current pointer size step from the registry (1 when never changed).
pub fn current_size_step() -> u32 {
    match reg::read_value(CURSORS_KEY, BASE_SIZE) {
        Ok(Some(RegValue::Dword { data })) => cursor_size_step(data),
        _ => 1,
    }
}

pub fn set_size<R: Runtime>(app: &AppHandle<R>, step: u32) -> Result<Settings, String> {
    let base = cursor_base_size(step);
    let step = cursor_size_step(base);
    let state = app.state::<AppState>();
    {
        let mut journal = state.journal();
        journal_originals(
            &state,
            &mut journal,
            &[
                (CURSORS_KEY, BASE_SIZE),
                (ACCESSIBILITY_KEY, ACCESSIBILITY_SIZE),
            ],
        )?;
        reg::write_value(CURSORS_KEY, BASE_SIZE, &RegValue::Dword { data: base })
            .map_err(|e| e.to_string())?;
        reg::write_value(
            ACCESSIBILITY_KEY,
            ACCESSIBILITY_SIZE,
            &RegValue::Dword { data: step },
        )
        .map_err(|e| e.to_string())?;
    }
    let refresh = std::time::Instant::now();
    reg::refresh_cursors().map_err(|e| e.to_string())?;
    log::info!("cursor refresh took {} ms", refresh.elapsed().as_millis());
    state.update_settings(|s| s.cursor_size = step)
}

/// Writes back every journaled original (scheme and size) and forgets them.
pub fn restore<R: Runtime>(app: &AppHandle<R>) -> Result<Settings, String> {
    let state = app.state::<AppState>();
    {
        let mut journal = state.journal();
        for entry in journal.area(Area::Cursors) {
            reg::set_or_delete(&entry.key, &entry.name, entry.original.as_ref())
                .map_err(|e| format!("{}\\{}: {e}", entry.key, entry.name))?;
        }
        journal.forget(Area::Cursors);
        state
            .journal_store
            .save(&journal)
            .map_err(|e| e.to_string())?;
    }
    let refresh = std::time::Instant::now();
    reg::refresh_cursors().map_err(|e| e.to_string())?;
    log::info!("cursor refresh took {} ms", refresh.elapsed().as_millis());
    let step = current_size_step();
    state.update_settings(|s| {
        s.cursor_set = None;
        s.cursor_size = step;
    })
}

/// Short stable id for an imported folder (FNV-1a of its path).
fn user_id(folder: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in folder.display().to_string().to_lowercase().bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{USER_PREFIX}{:08x}", hash as u32)
}

/// Decodes .inf text: UTF-16LE with BOM or UTF-8/ANSI (lossy).
fn decode_inf(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let wide: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&wide);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Imports a classic cursor pack folder (with an `install.inf`).
pub fn import<R: Runtime>(app: &AppHandle<R>, folder: &Path) -> Result<CursorSetInfo, String> {
    let files: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    let find_file = |name: &str| {
        files
            .iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .cloned()
    };
    let inf = find_file("install.inf")
        .or_else(|| {
            files
                .iter()
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("inf")))
                .cloned()
        })
        .ok_or("no .inf file in the folder")?;
    let roles = parse_install_inf(&decode_inf(&fs::read(&inf).map_err(|e| e.to_string())?))
        .map_err(|e| e.to_string())?;

    let id = user_id(folder);
    let dest = installed_dir(app)?.join(&id);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let mut manifest_files = std::collections::BTreeMap::new();
    for (role, name) in roles {
        // Packs list files that are sometimes missing; skip those roles.
        let Some(src) = find_file(&name) else {
            continue;
        };
        let file_name = src
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&name)
            .to_string();
        fs::copy(&src, dest.join(&file_name)).map_err(|e| e.to_string())?;
        manifest_files.insert(role.registry_name().to_string(), file_name);
    }
    let title = folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Cursor pack")
        .to_string();
    let manifest = CursorSetManifest {
        id: id.clone(),
        version: 1,
        name: LocalizedName {
            ru: title.clone(),
            en: title,
        },
        categories: Vec::new(),
        author: String::new(),
        license: "unknown".into(),
        files: manifest_files,
    };
    manifest.validate().map_err(|e| e.to_string())?;
    fs::write(
        dest.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(info(&manifest, false))
}

/// Applies the season's set when seasonal switching is on and it differs.
pub fn sync_seasonal<R: Runtime>(app: &AppHandle<R>) {
    let settings = app.state::<AppState>().snapshot();
    if !settings.seasonal_cursors {
        return;
    }
    let season = settings.season_choice.resolve(ec_win::local_month());
    let wanted = settings.season_cursor_sets.for_season(season).to_string();
    if settings.cursor_set.as_deref() != Some(wanted.as_str()) {
        if let Err(e) = apply(app, &wanted) {
            log::warn!("seasonal cursors: {e}");
        }
    }
}

/// Re-checks the season every 10 minutes (a month boundary may pass while running).
pub fn spawn_seasonal_watch<R: Runtime>(app: AppHandle<R>) {
    std::thread::Builder::new()
        .name("ec-seasonal-cursors".into())
        .spawn(move || loop {
            sync_seasonal(&app);
            std::thread::sleep(std::time::Duration::from_secs(600));
        })
        .expect("failed to spawn seasonal cursor thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_ids_are_valid_and_stable() {
        let a = user_id(Path::new(r"C:\Packs\Sweet"));
        assert!(is_valid_set_id(&a), "{a}");
        assert!(a.starts_with(USER_PREFIX));
        assert_eq!(a, user_id(Path::new(r"c:\packs\sweet")));
        assert_ne!(a, user_id(Path::new(r"C:\Packs\Other")));
    }

    #[test]
    fn inf_decoding_handles_utf16_and_utf8() {
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("[Strings]".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode_inf(&utf16), "[Strings]");
        assert_eq!(decode_inf(b"pointer=\"a.cur\""), "pointer=\"a.cur\"");
    }

    #[test]
    fn scheme_covers_all_roles_plus_name_and_source() {
        let v = scheme_values();
        assert_eq!(v.len(), 19);
        assert!(v.contains(&(CURSORS_KEY, "")));
        assert!(v.contains(&(CURSORS_KEY, SCHEME_SOURCE)));
    }
}
