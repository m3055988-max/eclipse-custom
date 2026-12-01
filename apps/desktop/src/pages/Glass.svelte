<script lang="ts">
  import { Plus, X } from '@lucide/svelte';
  import Card from '../lib/components/Card.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import { settings } from '../lib/settings/settings.svelte';
  import { GLASS_KINDS, type GlassKind } from '../lib/settings/types';

  let g = $derived(settings.value.glass);
  let newApp = $state('');
  let valid = $derived(/^[^\\/:*?"<>|]+\.exe$/i.test(newApp.trim()));

  function add() {
    const name = newApp.trim().toLowerCase();
    if (!valid || g.apps.includes(name)) return;
    settings.updateGlass({ apps: [...g.apps, name] });
    newApp = '';
  }
</script>

<div class="page">
  <header>
    <h1>{t('glass.title')}</h1>
    <p>{t('glass.subtitle')}</p>
  </header>

  <Card title={t('glass.title')}>
    <SettingRow id="glass-on" title={t('glass.enabled')} hint={t('glass.enabledHint')}>
      <Toggle
        labelledby="glass-on"
        checked={g.enabled}
        onchange={(v) => settings.updateGlass({ enabled: v })}
      />
    </SettingRow>
    <SettingRow id="glass-kind" title={t('glass.kind')}>
      <Segmented
        labelledby="glass-kind"
        value={g.kind}
        options={GLASS_KINDS.map((v) => ({ value: v, label: t(`glass.kinds.${v}`) }))}
        onchange={(v: GlassKind) => settings.updateGlass({ kind: v })}
      />
    </SettingRow>
    <SettingRow id="glass-dark" title={t('glass.dark')}>
      <Toggle
        labelledby="glass-dark"
        checked={g.dark}
        onchange={(v) => settings.updateGlass({ dark: v })}
      />
    </SettingRow>
    <SettingRow id="glass-extend" title={t('glass.extend')} hint={t('glass.extendHint')}>
      <Toggle
        labelledby="glass-extend"
        checked={g.extendFrame}
        onchange={(v) => settings.updateGlass({ extendFrame: v })}
      />
    </SettingRow>
  </Card>

  <Card title={t('glass.apps')}>
    <p class="hint">{t('glass.appsHint')}</p>
    <ul>
      {#each g.apps as app (app)}
        <li>
          <span>{app}</span>
          <button
            type="button"
            class="icon"
            aria-label={t('glass.remove', { app })}
            onclick={() => settings.updateGlass({ apps: g.apps.filter((a) => a !== app) })}
          >
            <X size={14} strokeWidth={2} aria-hidden="true" />
          </button>
        </li>
      {/each}
    </ul>
    <div class="add">
      <input
        placeholder="notepad.exe"
        bind:value={newApp}
        aria-label={t('glass.addLabel')}
        onkeydown={(e) => e.key === 'Enter' && add()}
      />
      <button type="button" class="secondary" disabled={!valid} onclick={add}>
        <Plus size={14} strokeWidth={2} aria-hidden="true" />{t('glass.add')}
      </button>
    </div>
  </Card>

  <Card title={t('glass.fullTitle')}>
    <p class="hint">{t('glass.full')}</p>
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
    color: var(--muted);
    font-size: 13px;
  }
  ul {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 4px;
    border-bottom: 1px solid var(--line);
  }
  .add {
    display: flex;
    gap: 8px;
    margin-top: 10px;
  }
  input {
    flex: 1;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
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
  .secondary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .secondary:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
