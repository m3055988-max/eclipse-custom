<script lang="ts">
  import { FileDown, RotateCcw } from '@lucide/svelte';
  import AppList from '../lib/components/AppList.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import Card from '../lib/components/Card.svelte';
  import LoadSlider from '../lib/components/LoadSlider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import type { Locale } from '../lib/i18n/translate';
  import { settings } from '../lib/settings/settings.svelte';
  import type { PlatformInfo, ReducedMotion } from '../lib/settings/types';
  import { onMount } from 'svelte';

  // Language names are always shown in their own language.
  const languages: { value: Locale; label: string }[] = [
    { value: 'ru', label: 'Русский' },
    { value: 'en', label: 'English' },
  ];
  let platform = $state<PlatformInfo | null>(null);
  onMount(async () => {
    platform = await settings.platformInfo();
  });

  let confirming = $state(false);
  let notice = $state<string | null>(null);

  async function resetAll() {
    confirming = false;
    notice = null;
    if (await settings.resetAll()) notice = t('maintenance.done');
  }

  async function exportDiagnostics() {
    notice = null;
    if (await settings.exportDiagnostics()) notice = t('maintenance.exported');
  }

  // Running apps with windows, refreshed whenever an exception field gets focus.
  let suggestions = $state<string[]>([]);
  async function loadSuggestions() {
    suggestions = await settings.listWindowProcesses();
  }

  let motionOptions = $derived<{ value: ReducedMotion; label: string }[]>([
    { value: 'system', label: t('settings.motion.system') },
    { value: 'on', label: t('settings.motion.on') },
    { value: 'off', label: t('settings.motion.off') },
  ]);
</script>

<div class="page">
  <h1>{t('settings.title')}</h1>

  <Card title={t('settings.general')}>
    <SettingRow id="set-language" title={t('settings.language')}>
      <Segmented
        labelledby="set-language"
        value={settings.value.language}
        options={languages}
        onchange={(v) => settings.update({ language: v })}
      />
    </SettingRow>
    <SettingRow
      id="set-autostart"
      title={t('settings.autostart')}
      hint={t('settings.autostartHint')}
    >
      <Toggle
        labelledby="set-autostart"
        checked={settings.value.autostart}
        onchange={(v) => settings.setAutostart(v)}
      />
    </SettingRow>
    <SettingRow
      id="set-tray"
      title={t('settings.closeToTray')}
      hint={t('settings.closeToTrayHint')}
    >
      <Toggle
        labelledby="set-tray"
        checked={settings.value.closeToTray}
        onchange={(v) => settings.update({ closeToTray: v })}
      />
    </SettingRow>
  </Card>

  <Card title={t('performance.title')}>
    <div class="load">
      <div class="load-title" id="set-load">{t('performance.load')}</div>
      <div class="load-hint">{t('performance.loadHint')}</div>
      <LoadSlider
        labelledby="set-load"
        value={settings.value.loadLevel}
        onchange={(v) => settings.update({ loadLevel: v })}
      />
    </div>
    <SettingRow
      id="set-fullscreen"
      title={t('performance.pauseOnFullscreen')}
      hint={t('performance.pauseOnFullscreenHint')}
    >
      <Toggle
        labelledby="set-fullscreen"
        checked={settings.value.pauseOnFullscreen}
        onchange={(v) => settings.update({ pauseOnFullscreen: v })}
      />
    </SettingRow>
    <SettingRow id="set-battery" title={t('performance.pauseOnBatterySaver')}>
      <Toggle
        labelledby="set-battery"
        checked={settings.value.pauseOnBatterySaver}
        onchange={(v) => settings.update({ pauseOnBatterySaver: v })}
      />
    </SettingRow>
    <SettingRow
      id="set-hotkey"
      title={t('performance.hotkey')}
      hint={settings.value.pauseHotkeyEnabled && !settings.status.hotkeyActive
        ? t('performance.hotkeyBusy')
        : t('performance.hotkeyHint')}
    >
      <Toggle
        labelledby="set-hotkey"
        checked={settings.value.pauseHotkeyEnabled}
        onchange={(v) => settings.update({ pauseHotkeyEnabled: v })}
      />
    </SettingRow>
    <SettingRow
      id="set-renderer"
      title={t('performance.renderer')}
      hint={t('performance.rendererHint')}
    >
      <Segmented
        labelledby="set-renderer"
        value={settings.value.effectsSoftwareRendering ? 'cpu' : 'gpu'}
        options={[
          { value: 'gpu', label: t('performance.rendererGpu') },
          { value: 'cpu', label: t('performance.rendererCpu') },
        ]}
        onchange={(v) => settings.update({ effectsSoftwareRendering: v === 'cpu' })}
      />
    </SettingRow>
    <SettingRow
      id="set-ui-accel"
      title={t('performance.uiAcceleration')}
      hint={t('performance.uiAccelerationHint')}
    >
      <Toggle
        labelledby="set-ui-accel"
        checked={settings.value.uiHardwareAcceleration}
        onchange={(v) => settings.update({ uiHardwareAcceleration: v })}
      />
    </SettingRow>
    <AppList
      id="never-pause"
      title={t('performance.neverPause')}
      hint={t('performance.neverPauseHint')}
      apps={settings.value.neverPauseApps}
      {suggestions}
      onfocus={loadSuggestions}
      onchange={(apps) => settings.update({ neverPauseApps: apps })}
    />
    <AppList
      id="always-pause"
      title={t('performance.alwaysPause')}
      hint={t('performance.alwaysPauseHint')}
      apps={settings.value.alwaysPauseApps}
      {suggestions}
      onfocus={loadSuggestions}
      onchange={(apps) => settings.update({ alwaysPauseApps: apps })}
    />
  </Card>

  <Card title={t('settings.accessibility')}>
    <SettingRow
      id="set-motion"
      title={t('settings.reducedMotion')}
      hint={t('settings.reducedMotionHint')}
    >
      <Segmented
        labelledby="set-motion"
        value={settings.value.reducedMotion}
        options={motionOptions}
        onchange={(v) => settings.update({ reducedMotion: v })}
      />
    </SettingRow>
  </Card>

  <Card title={t('maintenance.title')}>
    <div class="maint">
      <div>
        <div class="maint-title">{t('maintenance.exportTitle')}</div>
        <p class="maint-hint">{t('maintenance.exportHint')}</p>
      </div>
      <button type="button" class="btn" onclick={exportDiagnostics}>
        <FileDown size={16} strokeWidth={2} aria-hidden="true" />{t('maintenance.exportButton')}
      </button>
    </div>
    <div class="maint">
      <div>
        <div class="maint-title">{t('maintenance.resetTitle')}</div>
        <p class="maint-hint">{t('maintenance.resetHint')}</p>
      </div>
      <button type="button" class="btn danger" onclick={() => (confirming = true)}>
        <RotateCcw size={16} strokeWidth={2} aria-hidden="true" />{t('maintenance.resetButton')}
      </button>
    </div>
    {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  </Card>

  {#if confirming}
    <ConfirmDialog
      title={t('maintenance.confirmTitle')}
      body={t('maintenance.confirmBody')}
      confirmLabel={t('maintenance.confirm')}
      cancelLabel={t('maintenance.cancel')}
      oncancel={() => (confirming = false)}
      onconfirm={resetAll}
    />
  {/if}

  <Card title={t('settings.about')}>
    <dl>
      <dt>{t('settings.version')}</dt>
      <dd>{settings.info.version}</dd>
      {#if platform}
        <dt>{t('settings.windows')}</dt>
        <dd>{platform.version}</dd>
      {/if}
      {#if settings.info.dataDir}
        <dt>{t('settings.dataDir')}</dt>
        <dd class="path">{settings.info.dataDir}</dd>
      {/if}
      <dt>{t('settings.license')}</dt>
      <dd>GPL-3.0-or-later</dd>
    </dl>
    <p class="privacy">{t('settings.privacy')}</p>
  </Card>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 760px;
  }
  h1 {
    font-size: 22px;
    font-weight: 600;
  }
  .maint {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 14px 0;
  }
  .maint + .maint {
    border-top: 1px solid var(--line);
  }
  .maint-title {
    font-weight: 500;
  }
  .maint-hint {
    margin-top: 2px;
    color: var(--muted);
    font-size: 13px;
  }
  .btn {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .btn:hover {
    border-color: var(--muted);
  }
  .btn.danger {
    border-color: color-mix(in srgb, var(--danger) 60%, var(--line));
    color: var(--danger);
  }
  .notice {
    color: var(--success);
    font-size: 13px;
  }
  .load {
    padding: 14px 0;
  }
  .load-title {
    font-weight: 500;
  }
  .load-hint {
    margin-top: 2px;
    color: var(--muted);
    font-size: 13px;
  }
  .load + :global(.row) {
    border-top: 1px solid var(--line);
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 24px;
    margin: 14px 0 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
  .path {
    user-select: text;
    word-break: break-all;
  }
  .privacy {
    margin-top: 16px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
