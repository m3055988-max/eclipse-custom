<script lang="ts">
  import { ArrowDown, ArrowUp, X } from '@lucide/svelte';
  import Card from '../lib/components/Card.svelte';
  import RangeSlider from '../lib/components/RangeSlider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import { settings } from '../lib/settings/settings.svelte';
  import {
    DOCK_MONITORS,
    DOCK_POSITIONS,
    type DockMonitor,
    type DockPosition,
  } from '../lib/settings/types';

  let d = $derived(settings.value.dock);

  function move(i: number, by: number) {
    const pinned = [...d.pinned];
    const j = i + by;
    if (j < 0 || j >= pinned.length) return;
    [pinned[i], pinned[j]] = [pinned[j]!, pinned[i]!];
    settings.updateDock({ pinned });
  }
</script>

<div class="page">
  <header>
    <h1>{t('dock.title')}</h1>
    <p>{t('dock.subtitle')}</p>
  </header>

  <Card title={t('dock.title')}>
    <SettingRow id="dock-enabled" title={t('dock.enabled')} hint={t('dock.enabledHint')}>
      <Toggle
        labelledby="dock-enabled"
        checked={d.enabled}
        onchange={(v) => settings.updateDock({ enabled: v })}
      />
    </SettingRow>
    <SettingRow id="dock-position" title={t('dock.position')}>
      <Segmented
        labelledby="dock-position"
        value={d.position}
        options={DOCK_POSITIONS.map((v) => ({ value: v, label: t(`dock.positions.${v}`) }))}
        onchange={(v: DockPosition) => settings.updateDock({ position: v })}
      />
    </SettingRow>
    <SettingRow id="dock-monitor" title={t('dock.monitor')} hint={t('dock.monitorHint')}>
      <Segmented
        labelledby="dock-monitor"
        value={d.monitor}
        options={DOCK_MONITORS.map((v) => ({ value: v, label: t(`dock.monitors.${v}`) }))}
        onchange={(v: DockMonitor) => settings.updateDock({ monitor: v })}
      />
    </SettingRow>
    <RangeSlider
      id="dock-size"
      title={t('dock.iconSize')}
      value={d.iconSize}
      min={32}
      max={96}
      step={4}
      format={(v) => `${v} px`}
      onchange={(v) => settings.updateDock({ iconSize: v })}
    />
    <RangeSlider
      id="dock-mag"
      title={t('dock.magnification')}
      value={d.magnification}
      min={100}
      max={250}
      step={10}
      format={(v) => (v === 100 ? t('dock.magnificationOff') : `${v} %`)}
      onchange={(v) => settings.updateDock({ magnification: v })}
    />
    <SettingRow id="dock-autohide" title={t('dock.autohide')} hint={t('dock.autohideHint')}>
      <Toggle
        labelledby="dock-autohide"
        checked={d.autohideTaskbar}
        onchange={(v) => settings.updateDock({ autohideTaskbar: v })}
      />
    </SettingRow>
    <SettingRow id="dock-hide" title={t('dock.hideTaskbar')} hint={t('dock.hideTaskbarHint')}>
      <Toggle
        labelledby="dock-hide"
        checked={d.hideTaskbar}
        onchange={(v) => settings.updateDock({ hideTaskbar: v })}
      />
    </SettingRow>
    <SettingRow id="dock-launcher" title={t('dock.launcher')} hint={t('dock.launcherHint')}>
      <Toggle
        labelledby="dock-launcher"
        checked={d.launcher}
        onchange={(v) => settings.updateDock({ launcher: v })}
      />
    </SettingRow>
    <SettingRow id="dock-winkey" title={t('dock.winKey')} hint={t('dock.winKeyHint')}>
      <Toggle
        labelledby="dock-winkey"
        checked={d.winKey}
        onchange={(v) => settings.updateDock({ winKey: v })}
      />
    </SettingRow>
    <SettingRow id="dock-reserve" title={t('dock.reserve')} hint={t('dock.reserveHint')}>
      <Toggle
        labelledby="dock-reserve"
        checked={d.reserveSpace}
        onchange={(v) => settings.updateDock({ reserveSpace: v })}
      />
    </SettingRow>
    <SettingRow id="dock-running" title={t('dock.showRunning')}>
      <Toggle
        labelledby="dock-running"
        checked={d.showRunning}
        onchange={(v) => settings.updateDock({ showRunning: v })}
      />
    </SettingRow>
    <SettingRow id="dock-start" title={t('dock.showStart')}>
      <Toggle
        labelledby="dock-start"
        checked={d.showStart}
        onchange={(v) => settings.updateDock({ showStart: v })}
      />
    </SettingRow>
    {#each [['dock-folders', 'showFolders'], ['dock-clock', 'showClock'], ['dock-previews', 'previews']] as const as [id, field] (id)}
      <SettingRow {id} title={t(`dock.${field}`)}>
        <Toggle
          labelledby={id}
          checked={d[field]}
          onchange={(v) => settings.updateDock({ [field]: v })}
        />
      </SettingRow>
    {/each}
    <SettingRow id="dock-bounce" title={t('dock.bounce')}>
      <Toggle
        labelledby="dock-bounce"
        checked={d.bounce}
        onchange={(v) => settings.updateDock({ bounce: v })}
      />
    </SettingRow>
    <p class="hint">{t('dock.tips')} {t('dock.dragTip')}</p>
  </Card>

  <Card title={t('dock.pinned')}>
    {#if d.pinned.length === 0}
      <p class="hint">{t('dock.pinnedEmpty')}</p>
    {:else}
      <ul>
        {#each d.pinned as item, i (item.path)}
          <li>
            <span class="name" title={item.path}>{item.name}</span>
            <button
              type="button"
              class="icon"
              aria-label={t('dock.up')}
              disabled={i === 0}
              onclick={() => move(i, -1)}
            >
              <ArrowUp size={14} strokeWidth={2} aria-hidden="true" />
            </button>
            <button
              type="button"
              class="icon"
              aria-label={t('dock.down')}
              disabled={i === d.pinned.length - 1}
              onclick={() => move(i, 1)}
            >
              <ArrowDown size={14} strokeWidth={2} aria-hidden="true" />
            </button>
            <button
              type="button"
              class="icon"
              aria-label={t('dock.unpin', { name: item.name })}
              onclick={() => settings.updateDock({ pinned: d.pinned.filter((_, j) => j !== i) })}
            >
              <X size={14} strokeWidth={2} aria-hidden="true" />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </Card>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 820px;
  }
  h1 {
    font-size: 22px;
    font-weight: 600;
  }
  header p {
    margin-top: 4px;
    color: var(--muted);
  }
  .hint {
    margin-top: 8px;
    color: var(--muted);
    font-size: 13px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 4px;
    border-bottom: 1px solid var(--line);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .icon:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
