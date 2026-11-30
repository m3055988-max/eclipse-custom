<script lang="ts">
  import { Hourglass } from '@lucide/svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import { PLANNED_IN, type PageId } from '../lib/navigation';

  let { id }: { id: PageId } = $props();
  let version = $derived(PLANNED_IN[id]);
</script>

<div class="placeholder">
  <div class="badge">
    <Hourglass size={14} strokeWidth={2} aria-hidden="true" />
    {t('modules.soon')}
  </div>
  <h1>{t(`modules.${id}.title`)}</h1>
  <p>{t(`modules.${id}.description`)}</p>
  {#if version}
    <p class="planned">{t('modules.plannedIn', { version })}</p>
  {/if}
</div>

<style>
  .placeholder {
    max-width: 560px;
    padding: 32px;
    border: 1px dashed var(--line);
    border-radius: var(--radius-lg);
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--corona) 14%, transparent);
    color: var(--corona);
    font-size: 12px;
    font-weight: 500;
  }
  h1 {
    margin-top: 14px;
    font-size: 22px;
    font-weight: 600;
  }
  p {
    margin-top: 8px;
    color: var(--muted);
  }
  .planned {
    color: var(--text);
  }
</style>
