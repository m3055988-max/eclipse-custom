<script lang="ts">
  import { ArrowRight, Pause, Play } from '@lucide/svelte';
  import { t } from '../i18n/i18n.svelte';
  import { settings } from '../settings/settings.svelte';
  import { pauseReasonText, resolveSeason } from '../settings/types';
  import Card from './Card.svelte';
  import SettingRow from './SettingRow.svelte';
  import Toggle from './Toggle.svelte';

  let { onopen }: { onopen: () => void } = $props();

  const month = new Date().getMonth() + 1;
  let s = $derived(settings.value);
  let status = $derived(settings.status);
  let running = $derived(status.run.state === 'running');
  let reason = $derived(status.run.state === 'paused' ? pauseReasonText(status.run.reason) : null);
  let season = $derived(t(`effects.seasons.${resolveSeason(s.seasonChoice, month)}`).toLowerCase());
</script>

<Card title={t('status.effectsTitle')}>
  <div class="status" role="status">
    <span class="dot" class:running={running && s.effectsEnabled} aria-hidden="true"></span>
    <div>
      <div class="state">
        {#if !s.effectsEnabled}
          {t('status.effectsOff')}
        {:else}
          {running ? t('governor.running') : t('governor.paused')}
        {/if}
      </div>
      <div class="detail">
        {#if reason && s.effectsEnabled}
          {t(reason.key, reason.params)}
        {:else}
          {t('status.season', { season })} · {t('governor.limits', {
            fps: status.fps,
            density: status.densityPercent,
          })}
        {/if}
      </div>
    </div>
  </div>

  <SettingRow id="home-effects" title={t('effects.enabled')}>
    <Toggle
      labelledby="home-effects"
      checked={s.effectsEnabled}
      onchange={(v) => settings.update({ effectsEnabled: v })}
    />
  </SettingRow>

  <div class="buttons">
    <button
      type="button"
      class="action"
      onclick={() => settings.setEffectsPaused(!s.effectsPaused)}
    >
      {#if s.effectsPaused}
        <Play size={16} strokeWidth={2} aria-hidden="true" />{t('governor.resume')}
      {:else}
        <Pause size={16} strokeWidth={2} aria-hidden="true" />{t('governor.pause')}
      {/if}
    </button>
    <button type="button" class="link" onclick={onopen}>
      {t('status.open')}
      <ArrowRight size={14} strokeWidth={2} aria-hidden="true" />
    </button>
  </div>
  {#if status.hotkeyActive}
    <p class="hint">{t('governor.hotkeyHint')}</p>
  {/if}
</Card>

<style>
  .status {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 14px 0 4px;
  }
  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    margin-top: 6px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.running {
    background: var(--success);
  }
  .state {
    font-weight: 500;
  }
  .detail {
    color: var(--muted);
    font-size: 13px;
  }
  .buttons {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .action,
  .link {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .action {
    border: 0;
    background: var(--corona);
    color: var(--on-corona);
    font-weight: 500;
  }
  .action:hover {
    background: var(--halo);
  }
  .link {
    border: 1px solid var(--line);
    background: var(--surface-3);
  }
  .link:hover {
    border-color: var(--muted);
  }
  .hint {
    margin-top: 10px;
    color: var(--muted);
    font-size: 12px;
  }
</style>
