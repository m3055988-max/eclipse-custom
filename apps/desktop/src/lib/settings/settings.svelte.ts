import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { t } from '../i18n/i18n.svelte';
import {
  DEFAULT_SETTINGS,
  LOAD_LEVEL_INFO,
  PREVIEW_CURSOR_SETS,
  type AppInfo,
  type AppModule,
  type CursorSetInfo,
  type DiscordSettings,
  type DockSettings,
  type GlassSettings,
  type DiscordStatus,
  type FieldError,
  type Preset,
  type PlatformInfo,
  type StartupInfo,
  type Usage,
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
  startup = $state<StartupInfo>({
    crashedLastTime: false,
    consecutiveCrashes: 0,
    safeMode: false,
    newlyQuarantined: [],
    quarantined: [],
  });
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
        await this.loadStartup();
        await listen<DiscordStatus>('discord-status', (e) => (this.discordStatus = e.payload));
        await this.loadDiscordStatus();
        // The dock and tray change settings too (pins, toggles).
        await listen<Settings>('settings-changed', (e) => (this.value = e.payload));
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

  /** Runs a backend command that returns updated settings; reports errors. */
  private async settingsCommand(
    command: string,
    args: Record<string, unknown>,
    preview: Partial<Settings>,
    errorKey = 'errors.cursorFailed',
  ): Promise<boolean> {
    if (!isTauri()) {
      this.value = { ...this.value, ...preview };
      return true;
    }
    try {
      this.value = await invoke<Settings>(command, args);
      this.error = null;
      return true;
    } catch (e) {
      this.error = t(errorKey, { reason: String(e) });
      return false;
    }
  }

  async listCursorSets(): Promise<CursorSetInfo[]> {
    if (!isTauri()) return PREVIEW_CURSOR_SETS;
    try {
      return await invoke<CursorSetInfo[]>('list_cursor_sets');
    } catch (e) {
      this.error = t('errors.cursorFailed', { reason: String(e) });
      return [];
    }
  }

  applyCursorSet(id: string): Promise<boolean> {
    return this.settingsCommand('apply_cursor_set', { id }, { cursorSet: id });
  }

  setCursorSize(step: number): Promise<boolean> {
    return this.settingsCommand('set_cursor_size', { step }, { cursorSize: step });
  }

  restoreCursors(): Promise<boolean> {
    return this.settingsCommand('restore_cursors', {}, { cursorSet: null, cursorSize: 1 });
  }

  /** Asks for a folder and imports it; returns the new set or null. */
  async importCursorSet(): Promise<CursorSetInfo | null> {
    if (!isTauri()) return null;
    const { open } = await import('@tauri-apps/plugin-dialog');
    const folder = await open({ directory: true, title: t('cursors.importTitle') });
    if (typeof folder !== 'string') return null;
    try {
      const set = await invoke<CursorSetInfo>('import_cursor_set', { folder });
      this.error = null;
      return set;
    } catch (e) {
      this.error = t('errors.importFailed', { reason: String(e) });
      return null;
    }
  }

  async loadStartup(): Promise<void> {
    if (!isTauri()) return;
    try {
      this.startup = await invoke<StartupInfo>('get_startup_info');
    } catch {
      // Not critical: the banners just stay hidden.
    }
  }

  async leaveSafeMode(): Promise<void> {
    if (!isTauri()) {
      this.startup = { ...this.startup, safeMode: false };
      return;
    }
    const status = await invoke<GovernorStatus | null>('leave_safe_mode');
    if (status) this.status = status;
    this.startup = { ...this.startup, safeMode: false };
  }

  /** Turns a quarantined module back on. */
  async releaseModule(module: AppModule): Promise<void> {
    if (!isTauri()) {
      this.startup = {
        ...this.startup,
        quarantined: this.startup.quarantined.filter((m) => m !== module),
      };
      return;
    }
    this.startup = await invoke<StartupInfo>('release_module', { module });
  }

  async platformInfo(): Promise<PlatformInfo | null> {
    if (!isTauri()) return null;
    try {
      return await invoke<PlatformInfo>('get_platform_info');
    } catch {
      return null;
    }
  }

  discordStatus = $state<DiscordStatus>({ state: 'off' });

  async loadDiscordStatus(): Promise<void> {
    if (!isTauri()) return;
    try {
      this.discordStatus = await invoke<DiscordStatus>('get_discord_status');
    } catch {
      // Keeps the previous status.
    }
  }

  async validatePreset(preset: Preset): Promise<FieldError[]> {
    if (!isTauri()) return [];
    return invoke<FieldError[]>('validate_preset', { preset });
  }

  /** The activity JSON a preset would send right now (for the live preview). */
  async previewActivity(preset: Preset): Promise<Record<string, unknown> | null> {
    if (!isTauri()) {
      const fill = (s: string) =>
        s
          .replace('{season}', 'Зима')
          .replace('{season_image}', 'season_winter')
          .replace('{effects}', 'работают')
          .replace('{cursors}', 'Снег');
      return {
        name: preset.gameName ? fill(preset.gameName) : undefined,
        details: fill(preset.details),
        state: fill(preset.state),
        assets: {
          large_image: fill(preset.largeImage),
          large_text: preset.largeText,
          small_image: fill(preset.smallImage),
          small_text: preset.smallText,
        },
        buttons: preset.buttons,
        timestamps: preset.timer.mode === 'none' ? undefined : { start: Date.now() / 1000 },
      };
    }
    try {
      return await invoke<Record<string, unknown>>('preview_activity', { preset });
    } catch {
      return null;
    }
  }

  updateGlass(patch: Partial<GlassSettings>): Promise<void> {
    return this.update({ glass: { ...this.value.glass, ...patch } });
  }

  updateDock(patch: Partial<DockSettings>): Promise<void> {
    return this.update({ dock: { ...this.value.dock, ...patch } });
  }

  updateDiscord(patch: Partial<DiscordSettings>): Promise<void> {
    return this.update({ discord: { ...this.value.discord, ...patch } });
  }

  async resetAll(): Promise<boolean> {
    if (!isTauri()) {
      this.value = { ...DEFAULT_SETTINGS, language: this.value.language };
      return true;
    }
    try {
      this.value = await invoke<Settings>('reset_all');
      this.error = null;
      return true;
    } catch (e) {
      this.error = t('errors.resetFailed', { reason: String(e) });
      return false;
    }
  }

  /** Asks where to save and writes the diagnostics report there. */
  async exportDiagnostics(): Promise<boolean> {
    if (!isTauri()) return false;
    const { save } = await import('@tauri-apps/plugin-dialog');
    const date = new Date().toISOString().slice(0, 10);
    const path = await save({
      defaultPath: `eclipse-custom-diagnostics-${date}.txt`,
      filters: [{ name: 'Text', extensions: ['txt'] }],
    });
    if (!path) return false;
    try {
      await invoke('export_diagnostics', { path });
      this.error = null;
      return true;
    } catch (e) {
      this.error = t('errors.exportFailed', { reason: String(e) });
      return false;
    }
  }

  async usage(): Promise<Usage | null> {
    if (!isTauri()) return { cpuPercent: 0.2, memoryMb: 104, processes: 7 };
    try {
      return await invoke<Usage>('get_resource_usage');
    } catch {
      return null;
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
