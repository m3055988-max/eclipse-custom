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
}

export interface AppInfo {
  version: string;
  dataDir: string;
}

/** Mirrors `ec_core::governor::PauseReason`. */
export type PauseReason =
  | { kind: 'manual' }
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
};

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
