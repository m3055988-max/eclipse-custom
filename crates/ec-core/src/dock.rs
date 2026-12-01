//! The dock: settings model, item list and geometry (no Windows calls).
//!
//! Geometry works in "dock space": `along` runs parallel to the screen edge
//! the dock sits on (0 = left/top of the monitor), `cross` is the distance
//! from that edge. The window code maps it to pixels for each position.

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const ICON_SIZE_RANGE: (u32, u32) = (32, 96);
pub const MAGNIFICATION_RANGE: (u32, u32) = (100, 250);
pub const MAX_PINNED: usize = 48;
/// Prefix of a packaged (Store) app's launch path.
pub const APPS_FOLDER: &str = r"shell:AppsFolder\";

/// Monitor choice for the dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockMonitor {
    /// Always the primary monitor.
    Primary,
    /// Like macOS: rest the cursor on another monitor's dock edge and the dock
    /// moves there.
    #[default]
    Follow,
}

/// How long the cursor must rest on another monitor's edge before the dock moves.
pub const EDGE_DWELL_MS: u64 = 350;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockPosition {
    #[default]
    Bottom,
    Left,
    Right,
}

/// A pinned app.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DockItem {
    /// What is launched: an .exe, a shortcut (.lnk) or `shell:AppsFolder\<AUMID>`.
    pub path: String,
    /// Shown on hover.
    pub name: String,
    /// The executable a shortcut points to, used to match running windows
    /// (empty for executables and Store apps: `path` itself is the key).
    pub target: String,
}

impl DockItem {
    /// The identity running windows are matched against.
    pub fn key(&self) -> String {
        normalize_key(if self.target.is_empty() {
            &self.path
        } else {
            &self.target
        })
    }
}

/// Do a pinned item's key and a running app's key mean the same app? Full
/// paths must be equal; a bare file name (from "Update.exe --processStart
/// App.exe" shortcuts, whose real path changes with every update) matches
/// any path ending in it.
pub fn same_app(pinned: &str, running: &str) -> bool {
    if pinned == running {
        return true;
    }
    let bare = |k: &str| !k.is_empty() && !k.contains('\\');
    let file = |k: &str| k.rsplit('\\').next().unwrap_or(k).to_string();
    (bare(pinned) || bare(running)) && file(pinned) == file(running)
}

/// Case-insensitive, slash-agnostic key for paths and AUMIDs.
pub fn normalize_key(path: &str) -> String {
    path.trim().replace('/', "\\").to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DockSettings {
    pub enabled: bool,
    pub position: DockPosition,
    /// Icon size in pixels at 100 % scaling.
    pub icon_size: u32,
    /// Percent size of the icon under the pointer; 100 = no magnification.
    pub magnification: u32,
    /// Auto-hide the Windows taskbar while the dock is on.
    pub autohide_taskbar: bool,
    /// Maximized windows stop at the dock (AppBar).
    pub reserve_space: bool,
    /// Hide the system taskbar completely while the dock is shown (on top of
    /// auto-hide, so it no longer slides up over the dock).
    pub hide_taskbar: bool,
    /// The Start button opens Eclipse's own launcher instead of Windows Start.
    pub launcher: bool,
    /// A lone Win key press opens the launcher too (Win+<key> unchanged).
    pub win_key: bool,
    /// Which monitor the dock lives on.
    pub monitor: DockMonitor,
    /// Running apps that are not pinned get their own icons.
    pub show_running: bool,
    pub bounce: bool,
    /// A Start button as the first icon.
    pub show_start: bool,
    /// "Downloads" and "Recycle Bin" at the end.
    pub show_folders: bool,
    /// Time and date as the last icon.
    pub show_clock: bool,
    /// Live window previews when hovering a running app.
    pub previews: bool,
    pub pinned: Vec<DockItem>,
    /// Taskbar pins were copied once (only on the first start of the dock).
    pub pins_imported: bool,
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            position: DockPosition::Bottom,
            icon_size: 48,
            magnification: 160,
            autohide_taskbar: true,
            // Floats over apps; reserving the edge leaves a wallpaper band.
            reserve_space: false,
            hide_taskbar: true,
            launcher: true,
            win_key: true,
            monitor: DockMonitor::Follow,
            show_running: true,
            bounce: true,
            show_start: true,
            show_folders: true,
            show_clock: true,
            previews: true,
            pinned: Vec::new(),
            pins_imported: false,
        }
    }
}

impl DockSettings {
    pub fn sanitize(&mut self) {
        self.icon_size = self.icon_size.clamp(ICON_SIZE_RANGE.0, ICON_SIZE_RANGE.1);
        self.magnification = self
            .magnification
            .clamp(MAGNIFICATION_RANGE.0, MAGNIFICATION_RANGE.1);
        self.pinned.retain(|i| !i.path.trim().is_empty());
        let mut seen = Vec::new();
        self.pinned.retain(|i| {
            let key = normalize_key(&i.path);
            let fresh = !seen.contains(&key);
            seen.push(key);
            fresh
        });
        self.pinned.truncate(MAX_PINNED);
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        let key = normalize_key(key);
        self.pinned
            .iter()
            .any(|i| i.key() == key || normalize_key(&i.path) == key)
    }
}

/// A running app as seen by the window scanner (one per app, not per window).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningApp {
    /// Normalized executable path or `shell:AppsFolder\<AUMID>`.
    pub key: String,
    /// Launch path for a new window.
    pub path: String,
    pub name: String,
    /// Top-level windows, in z-order (front first).
    pub windows: Vec<isize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotKind {
    Start,
    Pinned,
    Running,
    /// A shell folder such as Downloads.
    Folder,
    Clock,
}

pub const DOWNLOADS: &str = "shell:Downloads";
pub const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

/// Localized names of the built-in icons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotNames {
    pub start: String,
    pub downloads: String,
    pub recycle_bin: String,
}

/// Where a dragged icon would land: the index (within `centers`) whose
/// center is nearest to the pointer.
pub fn drop_index(centers: &[f32], along: f32) -> usize {
    centers
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs()))
        .map_or(0, |(i, _)| i)
}

/// One icon in the dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub kind: SlotKind,
    pub key: String,
    pub path: String,
    pub name: String,
    pub windows: Vec<isize>,
}

/// Start (optional), pinned apps in their order, then running unpinned apps
/// in the order they were first seen.
pub fn slots(settings: &DockSettings, running: &[RunningApp], names: &SlotNames) -> Vec<Slot> {
    let mut out = Vec::new();
    if settings.show_start {
        out.push(Slot {
            kind: SlotKind::Start,
            key: "start".into(),
            path: String::new(),
            name: names.start.clone(),
            windows: Vec::new(),
        });
    }
    let mut used = vec![false; running.len()];
    for item in &settings.pinned {
        let key = item.key();
        let path_key = normalize_key(&item.path);
        let mut windows = Vec::new();
        for (i, app) in running.iter().enumerate() {
            if same_app(&key, &app.key) || app.key == path_key {
                windows.extend(&app.windows);
                used[i] = true;
            }
        }
        out.push(Slot {
            kind: SlotKind::Pinned,
            key,
            path: item.path.clone(),
            name: item.name.clone(),
            windows,
        });
    }
    if settings.show_running {
        for (app, _) in running.iter().zip(&used).filter(|(_, u)| !**u) {
            out.push(Slot {
                kind: SlotKind::Running,
                key: app.key.clone(),
                path: app.path.clone(),
                name: app.name.clone(),
                windows: app.windows.clone(),
            });
        }
    }
    if settings.show_folders {
        for (path, name) in [
            (DOWNLOADS, &names.downloads),
            (RECYCLE_BIN, &names.recycle_bin),
        ] {
            out.push(Slot {
                kind: SlotKind::Folder,
                key: normalize_key(path),
                path: path.into(),
                name: name.clone(),
                windows: Vec::new(),
            });
        }
    }
    if settings.show_clock {
        out.push(Slot {
            kind: SlotKind::Clock,
            key: "clock".into(),
            path: String::new(),
            name: String::new(),
            windows: Vec::new(),
        });
    }
    out
}

/// Pixel metrics of the dock at the monitor's scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub icon: f32,
    pub gap: f32,
    /// Plate padding around the icons.
    pub pad: f32,
    /// Space between the screen edge and the plate.
    pub margin: f32,
    /// Size of the icon under the pointer.
    pub max_scale: f32,
}

impl Metrics {
    pub fn new(settings: &DockSettings, dpi_scale: f32) -> Self {
        let icon = settings.icon_size as f32 * dpi_scale;
        Self {
            icon,
            gap: (icon * 0.18).round(),
            pad: (icon * 0.2).round(),
            margin: (6.0 * dpi_scale).round(),
            max_scale: settings.magnification as f32 / 100.0,
        }
    }

    /// Thickness of the plate (cross axis).
    pub fn plate_thickness(&self) -> f32 {
        self.icon + 2.0 * self.pad
    }

    /// Space reserved at the screen edge (AppBar), in pixels.
    pub fn reserved(&self) -> f32 {
        (self.margin + self.plate_thickness()).ceil()
    }

    /// Thickness of the dock window: room for magnified icons and a label.
    pub fn window_thickness(&self) -> f32 {
        let grown = self.icon * self.max_scale.max(1.0);
        (self.margin + self.pad + grown + self.icon * 0.9 + 8.0).ceil()
    }

    /// Distance over which magnification fades out, from the pointer.
    fn reach(&self) -> f32 {
        (self.icon + self.gap) * 2.5
    }
}

/// Magnification of each icon for a pointer at `pointer` (dock space);
/// `None` = pointer outside the dock (all 1.0). Uses the resting layout, so
/// icons do not chase the pointer.
pub fn target_scales(m: &Metrics, length: f32, count: usize, pointer: Option<f32>) -> Vec<f32> {
    let Some(p) = pointer.filter(|_| m.max_scale > 1.0) else {
        return vec![1.0; count];
    };
    let rest = place(m, length, &vec![1.0; count]);
    rest.icons
        .iter()
        .map(|icon| {
            let d = (icon.center - p).abs() / m.reach();
            if d >= 1.0 {
                1.0
            } else {
                1.0 + (m.max_scale - 1.0) * (0.5 + 0.5 * (PI * d).cos())
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconPlace {
    /// Center along the edge.
    pub center: f32,
    pub size: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub icons: Vec<IconPlace>,
    /// Plate extent along the edge.
    pub plate_start: f32,
    pub plate_end: f32,
}

/// Lays out icons of the given scales, centered on the edge.
pub fn place(m: &Metrics, length: f32, scales: &[f32]) -> Placement {
    let sizes: Vec<f32> = scales.iter().map(|s| m.icon * s).collect();
    let n = sizes.len();
    let icons_len: f32 = sizes.iter().sum::<f32>() + m.gap * n.saturating_sub(1) as f32;
    let total = icons_len + 2.0 * m.pad;
    let plate_start = ((length - total) / 2.0).round();
    let mut x = plate_start + m.pad;
    let icons = sizes
        .iter()
        .map(|&size| {
            let place = IconPlace {
                center: x + size / 2.0,
                size,
            };
            x += size + m.gap;
            place
        })
        .collect();
    Placement {
        icons,
        plate_start,
        plate_end: plate_start + total,
    }
}

/// Index of the icon under the pointer (`along`, `cross` in dock space).
pub fn hit(m: &Metrics, placement: &Placement, along: f32, cross: f32) -> Option<usize> {
    if cross < m.margin || cross > m.margin + m.pad + m.icon * m.max_scale.max(1.0) + m.pad {
        return None;
    }
    placement.icons.iter().position(|icon| {
        let half = icon.size / 2.0 + m.gap / 2.0;
        along >= icon.center - half && along < icon.center + half
    })
}

/// Pointer is over the plate or the icons (where clicks belong to the dock).
pub fn over_dock(m: &Metrics, placement: &Placement, along: f32, cross: f32) -> bool {
    let on_plate = along >= placement.plate_start
        && along <= placement.plate_end
        && cross >= m.margin
        && cross <= m.margin + m.plate_thickness();
    on_plate || hit(m, placement, along, cross).is_some()
}

/// Moves `current` scales toward `target` (exponential easing); returns true
/// while still moving.
pub fn ease(current: &mut Vec<f32>, target: &[f32], dt: f32) -> bool {
    if current.len() != target.len() {
        *current = target.to_vec();
        return false;
    }
    let k = 1.0 - (-dt * 18.0).exp();
    let mut moving = false;
    for (c, &t) in current.iter_mut().zip(target) {
        *c += (t - *c) * k;
        if (t - *c).abs() < 0.002 {
            *c = t;
        } else {
            moving = true;
        }
    }
    moving
}

/// Launch bounce: height above rest as a fraction of the icon size, for
/// `t` seconds after the click. Three hops, each lower, then 0.
pub const BOUNCE_SECONDS: f32 = 1.8;

pub fn bounce(t: f32) -> f32 {
    if !(0.0..BOUNCE_SECONDS).contains(&t) {
        return 0.0;
    }
    let hop = BOUNCE_SECONDS / 3.0;
    let i = (t / hop).floor();
    let phase = (t - i * hop) / hop;
    let height = 0.5 * 0.6f32.powf(i);
    height * (PI * phase).sin()
}

/// Screen rectangle `[left, top, right, bottom]` the dock reserves on a
/// monitor `[left, top, right, bottom]`.
pub fn appbar_rect(monitor: [i32; 4], position: DockPosition, reserved: i32) -> [i32; 4] {
    let [l, t, r, b] = monitor;
    match position {
        DockPosition::Bottom => [l, b - reserved, r, b],
        DockPosition::Left => [l, t, l + reserved, b],
        DockPosition::Right => [r - reserved, t, r, b],
    }
}

/// The dock window's rectangle on the monitor's work area edge.
pub fn window_rect(monitor: [i32; 4], position: DockPosition, thickness: i32) -> [i32; 4] {
    appbar_rect(monitor, position, thickness)
}

/// Launcher search over lower-cased app names: names starting with the query
/// first, then names with a word starting with it, then any other match.
/// Order within each group is kept (the list is alphabetical).
pub fn rank_apps(lower_names: &[&str], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..lower_names.len()).collect();
    }
    let mut starts = Vec::new();
    let mut words = Vec::new();
    let mut contains = Vec::new();
    for (i, name) in lower_names.iter().enumerate() {
        if name.starts_with(&q) {
            starts.push(i);
        } else if name
            .split([' ', '-', '.', '(', '_'])
            .any(|w| w.starts_with(&q))
        {
            words.push(i);
        } else if name.contains(&q) {
            contains.push(i);
        }
    }
    starts.extend(words);
    starts.extend(contains);
    starts
}

/// The monitor whose dock edge the cursor is touching (within 2 px), if any.
/// `monitors` are [left, top, right, bottom] screen rectangles.
pub fn edge_monitor(
    monitors: &[[i32; 4]],
    cursor: (i32, i32),
    position: DockPosition,
) -> Option<usize> {
    let (x, y) = cursor;
    monitors.iter().position(|&[l, t, r, b]| {
        let inside = x >= l && x < r && y >= t && y < b;
        inside
            && match position {
                DockPosition::Bottom => y >= b - 2,
                DockPosition::Left => x <= l + 1,
                DockPosition::Right => x >= r - 2,
            }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> SlotNames {
        SlotNames {
            start: "Start".into(),
            ..Default::default()
        }
    }

    #[test]
    fn extras_come_last_and_can_be_hidden() {
        let d = DockSettings::default();
        let s = slots(&d, &[], &names());
        let kinds: Vec<SlotKind> = s.iter().map(|x| x.kind.clone()).collect();
        assert_eq!(
            kinds,
            vec![
                SlotKind::Start,
                SlotKind::Folder,
                SlotKind::Folder,
                SlotKind::Clock
            ]
        );
        let bare = DockSettings {
            show_start: false,
            show_folders: false,
            show_clock: false,
            ..Default::default()
        };
        assert!(slots(&bare, &[], &names()).is_empty());
    }

    #[test]
    fn drop_index_picks_the_nearest_slot() {
        let c = [10.0, 70.0, 130.0];
        assert_eq!(drop_index(&c, 0.0), 0);
        assert_eq!(drop_index(&c, 95.0), 1);
        assert_eq!(drop_index(&c, 500.0), 2);
        assert_eq!(drop_index(&[], 5.0), 0);
    }

    fn metrics() -> Metrics {
        Metrics::new(&DockSettings::default(), 1.0)
    }

    fn app(key: &str, windows: &[isize]) -> RunningApp {
        RunningApp {
            key: normalize_key(key),
            path: key.into(),
            name: key.into(),
            windows: windows.to_vec(),
        }
    }

    #[test]
    fn defaults_are_sane() {
        let d = DockSettings::default();
        assert!(!d.enabled);
        assert_eq!(d.position, DockPosition::Bottom);
        assert!(d.autohide_taskbar && !d.reserve_space && d.hide_taskbar);
    }

    #[test]
    fn sanitize_clamps_and_dedupes() {
        let mut d = DockSettings {
            icon_size: 500,
            magnification: 10,
            pinned: vec![
                DockItem {
                    path: r"C:\A\app.exe".into(),
                    ..Default::default()
                },
                DockItem {
                    path: "c:/a/APP.exe".into(),
                    ..Default::default()
                },
                DockItem::default(),
            ],
            ..Default::default()
        };
        d.sanitize();
        assert_eq!(d.icon_size, 96);
        assert_eq!(d.magnification, 100);
        assert_eq!(d.pinned.len(), 1);
    }

    #[test]
    fn running_windows_join_their_pinned_icon() {
        let d = DockSettings {
            pinned: vec![DockItem {
                path: r"C:\Links\Edge.lnk".into(),
                name: "Edge".into(),
                target: r"C:\Program Files\Edge\msedge.exe".into(),
            }],
            show_folders: false,
            show_clock: false,
            ..Default::default()
        };
        let running = [
            app(r"C:\Program Files\Edge\msedge.exe", &[1, 2]),
            app(r"C:\Tools\notepad.exe", &[3]),
        ];
        let s = slots(&d, &running, &names());
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].kind, SlotKind::Start);
        assert_eq!(s[1].kind, SlotKind::Pinned);
        assert_eq!(s[1].windows, vec![1, 2]);
        assert_eq!(s[2].kind, SlotKind::Running);
        assert_eq!(s[2].windows, vec![3]);

        let hidden = DockSettings {
            show_running: false,
            show_start: false,
            ..d
        };
        assert_eq!(slots(&hidden, &running, &names()).len(), 1);
    }

    #[test]
    fn bare_file_names_match_versioned_paths() {
        let running = normalize_key(r"C:\Users\u\AppData\Local\Discord\app-1.0.9270\Discord.exe");
        assert!(same_app(&normalize_key("Discord.exe"), &running));
        assert!(!same_app(&normalize_key("Telegram.exe"), &running));
        assert!(
            !same_app(&normalize_key(r"C:\A\Discord.exe"), &running),
            "two full paths must be equal"
        );
    }

    #[test]
    fn icons_are_centered_and_evenly_spaced() {
        let m = metrics();
        let p = place(&m, 1000.0, &[1.0; 3]);
        let mid = (p.plate_start + p.plate_end) / 2.0;
        assert!((mid - 500.0).abs() <= 0.5);
        let step = p.icons[1].center - p.icons[0].center;
        assert!((step - (m.icon + m.gap)).abs() < 0.01);
        assert!((p.icons[2].center - p.icons[1].center - step).abs() < 0.01);
    }

    #[test]
    fn magnification_peaks_under_the_pointer_and_fades() {
        let m = metrics();
        let rest = place(&m, 1000.0, &[1.0; 7]);
        let s = target_scales(&m, 1000.0, 7, Some(rest.icons[3].center));
        assert!((s[3] - m.max_scale).abs() < 1e-4);
        assert!(s[2] < s[3] && s[1] < s[2] && s[0] <= s[1]);
        assert!((s[2] - s[4]).abs() < 1e-4, "symmetric");
        assert!(s.iter().all(|&x| x >= 1.0));
        assert_eq!(target_scales(&m, 1000.0, 7, None), vec![1.0; 7]);
    }

    #[test]
    fn no_magnification_at_100_percent() {
        let m = Metrics::new(
            &DockSettings {
                magnification: 100,
                ..Default::default()
            },
            1.0,
        );
        assert_eq!(target_scales(&m, 800.0, 3, Some(400.0)), vec![1.0; 3]);
    }

    #[test]
    fn hit_testing_finds_icons_and_ignores_the_edge_gap() {
        let m = metrics();
        let p = place(&m, 1000.0, &[1.0; 3]);
        let cross = m.margin + m.pad + m.icon / 2.0;
        assert_eq!(hit(&m, &p, p.icons[1].center, cross), Some(1));
        assert_eq!(hit(&m, &p, p.plate_start - 50.0, cross), None);
        assert_eq!(hit(&m, &p, p.icons[0].center, 1.0), None);
        assert!(over_dock(&m, &p, p.plate_start + 1.0, m.margin + 1.0));
        assert!(!over_dock(&m, &p, 5.0, m.margin + 1.0));
    }

    #[test]
    fn easing_converges() {
        let mut cur = vec![1.0, 1.0];
        let target = [1.6, 1.0];
        let mut steps = 0;
        while ease(&mut cur, &target, 1.0 / 60.0) {
            steps += 1;
            assert!(steps < 120, "settles within 2 s");
        }
        assert_eq!(cur, target);
    }

    #[test]
    fn bounce_hops_three_times_then_rests() {
        assert_eq!(bounce(0.0), 0.0);
        assert!(bounce(0.3) > 0.4);
        let hop = BOUNCE_SECONDS / 3.0;
        assert!(bounce(hop * 1.5) < bounce(hop * 0.5));
        assert!(bounce(hop * 2.5) < bounce(hop * 1.5));
        assert_eq!(bounce(BOUNCE_SECONDS), 0.0);
        assert_eq!(bounce(-1.0), 0.0);
    }

    #[test]
    fn appbar_rect_sits_on_the_chosen_edge() {
        let mon = [0, 0, 1920, 1080];
        assert_eq!(
            appbar_rect(mon, DockPosition::Bottom, 70),
            [0, 1010, 1920, 1080]
        );
        assert_eq!(appbar_rect(mon, DockPosition::Left, 70), [0, 0, 70, 1080]);
        assert_eq!(
            appbar_rect([1920, 0, 3840, 1080], DockPosition::Right, 70),
            [3770, 0, 3840, 1080]
        );
    }

    #[test]
    fn reserved_space_is_smaller_than_the_window() {
        let m = metrics();
        assert!(m.reserved() < m.window_thickness());
        assert_eq!(m.reserved(), (6.0f32 + 48.0 + 2.0 * 10.0).ceil());
    }

    #[test]
    fn launcher_search_ranks_prefix_then_word_then_substring() {
        let names = [
            "adobe express",
            "microsoft edge",
            "notepad",
            "steam",
            "team viewer",
        ];
        assert_eq!(rank_apps(&names, ""), vec![0, 1, 2, 3, 4]);
        assert_eq!(rank_apps(&names, "te"), vec![4, 2, 3]);
        assert_eq!(rank_apps(&names, "vie"), vec![4]);
        assert_eq!(rank_apps(&names, "  EDGE "), vec![1]);
        assert_eq!(rank_apps(&names, "ex"), vec![0]);
        assert!(rank_apps(&names, "zzz").is_empty());
    }

    #[test]
    fn launcher_and_win_key_on_by_default() {
        let d = DockSettings::default();
        assert!(d.launcher && d.win_key);
    }

    #[test]
    fn edge_monitor_finds_the_screen_under_the_cursor_edge() {
        // Two monitors side by side, the second one taller.
        let mons = [[0, 0, 1920, 1080], [1920, -200, 4480, 1240]];
        assert_eq!(
            edge_monitor(&mons, (500, 1079), DockPosition::Bottom),
            Some(0)
        );
        assert_eq!(
            edge_monitor(&mons, (3000, 1239), DockPosition::Bottom),
            Some(1)
        );
        assert_eq!(
            edge_monitor(&mons, (3000, 1000), DockPosition::Bottom),
            None
        );
        assert_eq!(
            edge_monitor(&mons, (1920, 500), DockPosition::Left),
            Some(1)
        );
        assert_eq!(edge_monitor(&mons, (4479, 0), DockPosition::Right), Some(1));
        assert_eq!(
            edge_monitor(&mons, (5000, 1239), DockPosition::Bottom),
            None
        );
    }

    #[test]
    fn dock_follows_the_cursor_by_default() {
        assert_eq!(DockSettings::default().monitor, DockMonitor::Follow);
    }
}
