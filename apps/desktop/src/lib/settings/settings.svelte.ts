import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { t } from '../i18n/i18n.svelte';
import {
  DEFAULT_SETTINGS,
  LOAD_LEVEL_INFO,
  type AppInfo,
  type GovernorStatus,
  type Settings,
} from './types';

/** Status for the browser preview, derived from the in-memory settings. */
function previewStatus(s: Settings): GovernorStatus {
  return {
    run: s.effectsPaused ? { state: 'paused', reason: { kind: 'manual' } } : { state: 'running' },
    fps: LOAD_LEVEL_INFO[s.loadLevel].fps,
    densityPercent: LOAD_LEVEL_INFO[s.loadLevel].density,
    hotkeyActive: s.pauseHotkeyEnabled,
  };
}

/**
 * Settings and governor state shared by all pages. The Rust backend owns
 * persistence; outside Tauri (plain `vite` dev server in a browser) an
 * in-memory copy is used so the UI can still be developed and previewed.
 */
class SettingsState {
  value = $state<Settings>({ ...DEFAULT_SETTINGS });
  info = $state<AppInfo>({ version: '0.1.0', dataDir: '' });
  status = $state<GovernorStatus>(previewStatus(DEFAULT_SETTINGS));
  loaded = $state(false);
  error = $state<string | null>(null);

  async load(): Promise<void> {
    if (isTauri()) {
      try {
        await listen<GovernorStatus>('governor-status', (e) => (this.status = e.payload));
        this.value = await invoke<Settings>('get_settings');
        this.info = await invoke<AppInfo>('app_info');
        const status = await invoke<GovernorStatus | null>('get_governor_status');
        if (status) this.status = status;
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
    if (!isTauri()) {
      this.status = previewStatus(next);
      return;
    }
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

  async setEffectsPaused(paused: boolean): Promise<void> {
    if (!isTauri()) {
      this.value = { ...this.value, effectsPaused: paused };
      this.status = previewStatus(this.value);
      return;
    }
    try {
      this.value = await invoke<Settings>('set_effects_paused', { paused });
      this.error = null;
    } catch (e) {
      this.error = t('errors.saveFailed', { reason: String(e) });
    }
  }

  async listWindowProcesses(): Promise<string[]> {
    if (!isTauri()) return ['chrome.exe', 'game.exe', 'obs64.exe', 'vlc.exe'];
    try {
      return await invoke<string[]>('list_window_processes');
    } catch {
      return [];
    }
  }
}

export const settings = new SettingsState();
