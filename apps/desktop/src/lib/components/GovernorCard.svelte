<script lang="ts">
  import { Pause, Play } from '@lucide/svelte';
  import { t } from '../i18n/i18n.svelte';
  import { settings } from '../settings/settings.svelte';
  import { pauseReasonText } from '../settings/types';
  import Card from './Card.svelte';

  let status = $derived(settings.status);
  let running = $derived(status.run.state === 'running');
  let reason = $derived(status.run.state === 'paused' ? pauseReasonText(status.run.reason) : null);
  let manual = $derived(settings.value.effectsPaused);
</script>

<Card title={t('governor.title')}>
  <div class="status" role="status">
    <span class="dot" class:running aria-hidden="true"></span>
    <div>
      <div class="state">{running ? t('governor.running') : t('governor.paused')}</div>
      <div class="detail">
        {reason
          ? t(reason.key, reason.params)
          : t('governor.limits', { fps: status.fps, density: status.densityPercent })}
      </div>
    </div>
  </div>
  <button type="button" class="action" onclick={() => settings.setEffectsPaused(!manual)}>
    {#if manual}
      <Play size={16} strokeWidth={2} aria-hidden="true" />{t('governor.resume')}
    {:else}
      <Pause size={16} strokeWidth={2} aria-hidden="true" />{t('governor.pause')}
    {/if}
  </button>
  {#if status.hotkeyActive}
    <p class="hint">{t('governor.hotkeyHint')}</p>
  {/if}
</Card>

<style>
  .status {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin-top: 14px;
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
  .action {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
    padding: 7px 14px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--corona);
    color: var(--on-corona);
    font-weight: 500;
    cursor: pointer;
  }
  .action:hover {
    background: var(--halo);
  }
  .hint {
    margin-top: 10px;
    color: var(--muted);
    font-size: 12px;
  }
</style>
