import type { Locale } from '../i18n/translate';

export type ReducedMotion = 'system' | 'on' | 'off';

/** Mirrors `ec_core::settings::Settings` (serde camelCase). */
export interface Settings {
  schemaVersion: number;
  language: Locale;
  closeToTray: boolean;
  autostart: boolean;
  reducedMotion: ReducedMotion;
  trayHintShown: boolean;
}

export interface AppInfo {
  version: string;
  dataDir: string;
}

export const DEFAULT_SETTINGS: Settings = {
  schemaVersion: 1,
  language: 'ru',
  closeToTray: true,
  autostart: false,
  reducedMotion: 'system',
  trayHintShown: false,
};

/** Whether UI animations should be reduced, given the setting and the OS preference. */
export function shouldReduceMotion(setting: ReducedMotion, systemPrefersReduced: boolean): boolean {
  if (setting === 'on') return true;
  if (setting === 'off') return false;
  return systemPrefersReduced;
}
