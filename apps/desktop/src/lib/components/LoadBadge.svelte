<script lang="ts">
  import { Activity } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { i18n, t } from '../i18n/i18n.svelte';
  import { settings } from '../settings/settings.svelte';
  import { formatCpu, type Usage } from '../settings/types';

  let usage = $state<Usage | null>(null);

  // Polls only while this badge (Home) is on screen.
  onMount(() => {
    let alive = true;
    const tick = async () => {
      const u = await settings.usage();
      if (alive && u) usage = u;
    };
    tick();
    const id = setInterval(tick, 2000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  });

  let text = $derived(
    usage && usage.cpuPercent !== null
      ? t('status.loadValue', {
          cpu: formatCpu(usage.cpuPercent, i18n.locale),
          memory: Math.round(usage.memoryMb),
        })
      : t('status.measuring'),
  );
</script>

<div class="badge" title={t('status.load')} role="status" aria-label="{t('status.load')}: {text}">
  <Activity size={14} strokeWidth={2} aria-hidden="true" />
  <span>{text}</span>
</div>

<style>
  .badge {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .badge :global(svg) {
    color: var(--success);
  }
</style>
