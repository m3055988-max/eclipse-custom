import type { Locale } from '../i18n/translate';

export type ReducedMotion = 'system' | 'on' | 'off';
export type LoadLevel = 'minimum' | 'low' | 'medium' | 'high' | 'maximum';
export const LOAD_LEVELS: readonly LoadLevel[] = ['minimum', 'low', 'medium', 'high', 'maximum'];

/** Mirrors `ec_core::settings::Settings` (serde camelCase). */
export interface Settings {
  schemaVersion: number;
  language: Locale;
  closeToTray: boolean;
  autostart: boolean;
  reducedMotion: ReducedMotion;
  trayHintShown: boolean;
  loadLevel: LoadLevel;
  effectsPaused: boolean;
  pauseOnFullscreen: boolean;
  pauseOnBatterySaver: boolean;
  neverPauseApps: string[];
  alwaysPauseApps: string[];
  pauseHotkeyEnabled: boolean;
  uiHardwareAcceleration: boolean;
  checkUpdates: boolean;
  effectsEnabled: boolean;
  seasonChoice: SeasonChoice;
  effectDensity: number;
  effectSpeed: number;
  effectWind: number;
  effectSize: number;
  snowAccumulation: boolean;
  effectsSoftwareRendering: boolean;
  cursorSet: string | null;
  cursorSize: number;
  cursorTrail: TrailStyle;
  seasonalCursors: boolean;
  seasonCursorSets: Record<Season, string>;
  discord: DiscordSettings;
  dock: DockSettings;
  glass: GlassSettings;
}

export type ActivityKind = 'playing' | 'listening' | 'watching' | 'competing';
export const ACTIVITY_KINDS: readonly ActivityKind[] = [
  'playing',
  'listening',
  'watching',
  'competing',
];

export type PresenceTimer =
  { mode: 'none' } | { mode: 'elapsed' } | { mode: 'countdown'; minutes: number };

export interface PresetButton {
  label: string;
  url: string;
}

/** Mirrors `ec_core::presence::Preset`. */
export type GlassKind = 'mica' | 'acrylic' | 'tabbed';
export const GLASS_KINDS: readonly GlassKind[] = ['acrylic', 'mica', 'tabbed'];

/** Mirrors `ec_core::glass::GlassSettings`. */
export interface GlassSettings {
  enabled: boolean;
  kind: GlassKind;
  dark: boolean;
  extendFrame: boolean;
  apps: string[];
}

/** Mirrors `ec_core::settings::WidgetCorner`. */
export type WidgetCorner = 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight';
export const WIDGET_CORNERS: readonly WidgetCorner[] = [
  'topLeft',
  'topRight',
  'bottomLeft',
  'bottomRight',
];

/** Mirrors `ec_core::dock::DockMonitor`. */
export type DockMonitor = 'primary' | 'follow';
export const DOCK_MONITORS: readonly DockMonitor[] = ['follow', 'primary'];

export type DockPosition = 'bottom' | 'left' | 'right';
export const DOCK_POSITIONS: readonly DockPosition[] = ['bottom', 'left', 'right'];

/** Mirrors `ec_core::dock::DockItem`. */
export interface DockItem {
  path: string;
  name: string;
  target: string;
}

/** Mirrors `ec_core::dock::DockSettings`. */
export interface DockSettings {
  enabled: boolean;
  position: DockPosition;
  iconSize: number;
  magnification: number;
  autohideTaskbar: boolean;
  hideTaskbar: boolean;
  launcher: boolean;
  winKey: boolean;
  monitor: DockMonitor;
  reserveSpace: boolean;
  showRunning: boolean;
  bounce: boolean;
  showStart: boolean;
  showFolders: boolean;
  showClock: boolean;
  previews: boolean;
  pinned: DockItem[];
  pinsImported: boolean;
}

export type StatusDisplay = 'name' | 'state' | 'details';
export const STATUS_DISPLAYS: readonly StatusDisplay[] = ['name', 'state', 'details'];

export interface Preset {
  id: string;
  name: string;
  /** Discord Application ID of this preset's "game"; '' = the app-wide one. */
  appId: string;
  /** Game name shown where Discord allows it; '' = the application's name. */
  gameName: string;
  statusDisplay: StatusDisplay;
  kind: ActivityKind;
  details: string;
  state: string;
  largeImage: string;
  largeText: string;
  smallImage: string;
  smallText: string;
  timer: PresenceTimer;
  party: [number, number] | null;
  buttons: PresetButton[];
}

export interface ScheduleRule {
  presetId: string;
  /** Bit 0 = Monday … bit 6 = Sunday. */
  days: number;
  /** Minutes after midnight. */
  from: number;
  to: number;
}

/** Mirrors `ec_core::settings::DiscordSettings`. */
export interface DiscordSettings {
  enabled: boolean;
  customAppId: string;
  selected: string;
  presets: Preset[];
  scheduleEnabled: boolean;
  schedule: ScheduleRule[];
  idleMinutes: number;
  idlePreset: string | null;
  hideInGames: boolean;
  hotkeyEnabled: boolean;
  widget: boolean;
  widgetCorner: WidgetCorner;
}

/** Mirrors `discord::UiStatus`. */
export type DiscordStatus =
  | { state: 'off' }
  | { state: 'noAppId' }
  | { state: 'idle' }
  | { state: 'waitingForDiscord' }
  | { state: 'connected'; user: string | null }
  | { state: 'error'; message: string };

/** Mirrors `ec_core::presence::FieldError`. */
export interface FieldError {
  field: string;
  problem: 'tooShort' | 'tooLong' | 'required' | 'badUrl' | 'tooMany' | 'partyInvalid' | 'badAppId';
}

/** Asset keys uploaded to the Eclipse Custom Discord application. */
export const DISCORD_ASSETS = [
  '{season_image}',
  'eclipse_logo',
  'season_winter',
  'season_spring',
  'season_summer',
  'season_autumn',
] as const;

/** Snowflake id: 17–20 digits (same rule as Rust). */
export function isValidAppId(id: string): boolean {
  return /^\d{17,20}$/.test(id.trim());
}

/** "HH:MM" ⇄ minutes after midnight. */
export function minutesToTime(m: number): string {
  const h = Math.floor(m / 60) % 24;
  return `${String(h).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
}

export function timeToMinutes(s: string): number {
  const [h, m] = s.split(':').map(Number);
  return ((h ?? 0) % 24) * 60 + ((m ?? 0) % 60);
}

/** A new unique preset id like "preset-3". */
export function newPresetId(existing: string[]): string {
  for (let i = existing.length + 1; ; i++) {
    const id = `preset-${i}`;
    if (!existing.includes(id)) return id;
  }
}

export type TrailStyle = 'none' | 'season' | 'sparks' | 'rainbow' | 'stars';
export const TRAIL_STYLES: readonly TrailStyle[] = ['none', 'season', 'sparks', 'rainbow', 'stars'];

export type CursorCategory =
  'simple' | 'macLike' | 'retro' | 'pixel' | 'neon' | 'glass' | 'cute' | 'animated';
export const CURSOR_CATEGORIES: readonly CursorCategory[] = [
  'simple',
  'macLike',
  'retro',
  'pixel',
  'neon',
  'glass',
  'cute',
  'animated',
];

/** Mirrors `cursors::CursorSetInfo` from the desktop app. */
export interface CursorSetInfo {
  id: string;
  name: { ru: string; en: string };
  categories: CursorCategory[];
  builtin: boolean;
}

/** Pointer size in pixels for a Windows size step 1–15 (same as Rust). */
export function cursorPixels(step: number): number {
  return 32 + (Math.min(15, Math.max(1, step)) - 1) * 16;
}

export const SEASONS: readonly Season[] = ['winter', 'spring', 'summer', 'autumn'];

export type Season = 'winter' | 'spring' | 'summer' | 'autumn';
export type SeasonChoice = 'auto' | Season;
export const SEASON_CHOICES: readonly SeasonChoice[] = [
  'auto',
  'winter',
  'spring',
  'summer',
  'autumn',
];

/** Same ranges as `EFFECT_*_RANGE` in `ec_core::settings`. */
export const EFFECT_RANGES = {
  effectDensity: { min: 10, max: 200, step: 10 },
  effectSpeed: { min: 25, max: 200, step: 5 },
  effectWind: { min: -100, max: 100, step: 10 },
  effectSize: { min: 50, max: 200, step: 10 },
} as const;

/** Meteorological season for a month 1–12 (same as `Season::for_month`). */
export function seasonForMonth(month: number): Season {
  if (month === 12 || month <= 2) return 'winter';
  if (month <= 5) return 'spring';
  if (month <= 8) return 'summer';
  return 'autumn';
}

export function resolveSeason(choice: SeasonChoice, month: number): Season {
  return choice === 'auto' ? seasonForMonth(month) : choice;
}

/** Mirrors `ec_core::session::StartupVerdict`. */
export type AppModule = 'overlay' | 'dock' | 'glass' | 'discord';

export interface StartupInfo {
  crashedLastTime: boolean;
  consecutiveCrashes: number;
  safeMode: boolean;
  newlyQuarantined: AppModule[];
  quarantined: AppModule[];
}

/** Mirrors `commands::PlatformInfo`. */
export interface PlatformInfo {
  build: number;
  version: string;
  features: { feature: string; support: { status: 'supported' | 'unverified' | 'tooOld' } }[];
}

/** Mirrors `maintenance::Usage`: the app's own process tree. */
export interface Usage {
  cpuPercent: number | null;
  memoryMb: number;
  processes: number;
}

/** "0,2 %" / "0.2%" with one decimal; tiny values show as "< 0,1 %". */
export function formatCpu(value: number, locale: 'ru' | 'en'): string {
  const sep = locale === 'ru' ? ' ' : '';
  if (value > 0 && value < 0.1) return `< ${(0.1).toLocaleString(locale)}${sep}%`;
  return `${value.toLocaleString(locale, { maximumFractionDigits: 1, minimumFractionDigits: 1 })}${sep}%`;
}

export interface AppInfo {
  version: string;
  dataDir: string;
}

/** Mirrors `ec_core::governor::PauseReason`. */
export type PauseReason =
  | { kind: 'manual' }
  | { kind: 'safeMode' }
  | { kind: 'sessionLocked' }
  | { kind: 'displayOff' }
  | { kind: 'fullscreen'; process: string | null }
  | { kind: 'app'; process: string }
  | { kind: 'batterySaver' };

/** Mirrors `governor::GovernorStatus` from the desktop app. */
export interface GovernorStatus {
  run: { state: 'running' } | { state: 'paused'; reason: PauseReason };
  fps: number;
  densityPercent: number;
  hotkeyActive: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  schemaVersion: 1,
  language: 'ru',
  closeToTray: true,
  autostart: false,
  reducedMotion: 'system',
  trayHintShown: false,
  loadLevel: 'medium',
  effectsPaused: false,
  pauseOnFullscreen: true,
  pauseOnBatterySaver: true,
  neverPauseApps: [],
  alwaysPauseApps: [],
  pauseHotkeyEnabled: true,
  uiHardwareAcceleration: false,
  checkUpdates: false,
  effectsEnabled: true,
  seasonChoice: 'auto',
  effectDensity: 100,
  effectSpeed: 100,
  effectWind: 0,
  effectSize: 100,
  snowAccumulation: true,
  effectsSoftwareRendering: false,
  cursorSet: null,
  cursorSize: 1,
  cursorTrail: 'none',
  seasonalCursors: false,
  seasonCursorSets: { winter: 'snow', spring: 'glass', summer: 'eclipse', autumn: 'eclipse' },
  glass: {
    enabled: false,
    kind: 'acrylic',
    dark: true,
    extendFrame: false,
    apps: ['explorer.exe'],
  },
  dock: {
    enabled: false,
    position: 'bottom',
    iconSize: 48,
    magnification: 160,
    autohideTaskbar: true,
    hideTaskbar: true,
    launcher: true,
    winKey: true,
    monitor: 'follow',
    reserveSpace: false,
    showRunning: true,
    bounce: true,
    showStart: true,
    showFolders: true,
    showClock: true,
    previews: true,
    pinned: [],
    pinsImported: false,
  },
  discord: {
    enabled: false,
    customAppId: '',
    selected: 'default',
    presets: [
      {
        id: 'default',
        name: 'Eclipse',
        appId: '',
        gameName: '',
        statusDisplay: 'name',
        kind: 'playing',
        details: '{season} на рабочем столе',
        state: 'Эффекты: {effects}',
        largeImage: '{season_image}',
        largeText: 'Eclipse Custom',
        smallImage: '',
        smallText: '',
        timer: { mode: 'elapsed' },
        party: null,
        buttons: [],
      },
      {
        id: 'work',
        name: 'Работа',
        appId: '',
        gameName: '',
        statusDisplay: 'name',
        kind: 'playing',
        details: 'Работаю',
        state: 'Не отвлекать',
        largeImage: 'eclipse_logo',
        largeText: 'Eclipse Custom',
        smallImage: '',
        smallText: '',
        timer: { mode: 'elapsed' },
        party: null,
        buttons: [],
      },
      {
        id: 'away',
        name: 'Отошёл',
        appId: '',
        gameName: '',
        statusDisplay: 'name',
        kind: 'playing',
        details: 'Отошёл от компьютера',
        state: 'Скоро вернусь',
        largeImage: 'eclipse_logo',
        largeText: 'Eclipse Custom',
        smallImage: '',
        smallText: '',
        timer: { mode: 'none' },
        party: null,
        buttons: [],
      },
    ],
    scheduleEnabled: false,
    schedule: [],
    idleMinutes: 10,
    idlePreset: 'away',
    hideInGames: true,
    hotkeyEnabled: true,
    widget: true,
    widgetCorner: 'bottomRight',
  },
};

/** Built-in sets for the browser preview (the app reads real manifests). */
export const PREVIEW_CURSOR_SETS: CursorSetInfo[] = [
  { id: 'eclipse', name: { ru: 'Затмение', en: 'Eclipse' }, categories: ['simple'], builtin: true },
  {
    id: 'snow',
    name: { ru: 'Снег', en: 'Snow' },
    categories: ['simple', 'macLike'],
    builtin: true,
  },
  { id: 'minimal', name: { ru: 'Минимал', en: 'Minimal' }, categories: ['simple'], builtin: true },
  { id: 'glass', name: { ru: 'Стекло', en: 'Glass' }, categories: ['glass'], builtin: true },
  { id: 'neon', name: { ru: 'Неон', en: 'Neon' }, categories: ['neon'], builtin: true },
  {
    id: 'pixel',
    name: { ru: 'Пиксель', en: 'Pixel' },
    categories: ['pixel', 'retro'],
    builtin: true,
  },
];

/** Effect tuning fields restored by "Reset" on the Effects page. */
export const EFFECT_DEFAULTS = {
  effectDensity: 100,
  effectSpeed: 100,
  effectWind: 0,
  effectSize: 100,
  snowAccumulation: true,
} as const;

/** Same table as `LoadLevel::fps` / `density_percent` in Rust (for the browser preview). */
export const LOAD_LEVEL_INFO: Record<LoadLevel, { fps: number; density: number }> = {
  minimum: { fps: 15, density: 25 },
  low: { fps: 24, density: 50 },
  medium: { fps: 30, density: 75 },
  high: { fps: 45, density: 100 },
  maximum: { fps: 60, density: 100 },
};

/** Whether UI animations should be reduced, given the setting and the OS preference. */
export function shouldReduceMotion(setting: ReducedMotion, systemPrefersReduced: boolean): boolean {
  if (setting === 'on') return true;
  if (setting === 'off') return false;
  return systemPrefersReduced;
}

/** i18n key and parameters describing why effects are paused. */
export function pauseReasonText(reason: PauseReason): {
  key: string;
  params?: Record<string, string>;
} {
  switch (reason.kind) {
    case 'fullscreen':
      return reason.process
        ? { key: 'governor.reason.fullscreenApp', params: { app: reason.process } }
        : { key: 'governor.reason.fullscreen' };
    case 'app':
      return { key: 'governor.reason.app', params: { app: reason.process } };
    default:
      return { key: `governor.reason.${reason.kind}` };
  }
}

/** Normalizes user input for the exception lists; returns null when invalid. */
export function normalizeAppName(input: string): string | null {
  const name = (input.trim().split(/[\\/]/).pop() ?? '').toLowerCase();
  if (name.length <= 4 || !name.endsWith('.exe') || /[:*?"<>|]/.test(name)) return null;
  return name;
}
