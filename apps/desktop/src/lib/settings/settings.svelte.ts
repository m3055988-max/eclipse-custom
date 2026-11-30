import { invoke, isTauri } from '@tauri-apps/api/core';
import { t } from '../i18n/i18n.svelte';
import { DEFAULT_SETTINGS, type AppInfo, type Settings } from './types';

/**
 * Settings state shared by all pages. The Rust backend owns persistence; outside
 * Tauri (plain `vite` dev server in a browser) an in-memory copy is used so the
 * UI can still be developed and previewed.
 */
class SettingsState {
  value = $state<Settings>({ ...DEFAULT_SETTINGS });
  info = $state<AppInfo>({ version: '0.1.0', dataDir: '' });
  loaded = $state(false);
  error = $state<string | null>(null);

  async load(): Promise<void> {
    if (isTauri()) {
      try {
        this.value = await invoke<Settings>('get_settings');
        this.info = await invoke<AppInfo>('app_info');
      } catch (e) {
        this.error = String(e);
      }
    }
    this.loaded = true;
  }

  async update(patch: Partial<Settings>): Promise<void> {
    const previous = this.value;
    const next = { ...previous, ...patch };
    this.value = next;
    if (!isTauri()) return;
    try {
      this.value = await invoke<Settings>('update_settings', { settings: next });
      this.error = null;
    } catch (e) {
      this.value = previous;
      this.error = t('errors.saveFailed', { reason: String(e) });
    }
  }

  async setAutostart(enabled: boolean): Promise<void> {
    if (!isTauri()) {
      this.value = { ...this.value, autostart: enabled };
      return;
    }
    try {
      this.value = await invoke<Settings>('set_autostart', { enabled });
      this.error = null;
    } catch (e) {
      this.error = t('errors.autostartFailed', { reason: String(e) });
    }
  }
}

export const settings = new SettingsState();
