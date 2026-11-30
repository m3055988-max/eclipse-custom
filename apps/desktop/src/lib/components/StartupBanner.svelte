<script lang="ts">
  import { ShieldAlert, TriangleAlert } from '@lucide/svelte';
  import { t } from '../i18n/i18n.svelte';
  import { settings } from '../settings/settings.svelte';

  let dismissed = $state(false);
  let startup = $derived(settings.startup);
  let busy = $state(false);

  async function run(action: () => Promise<unknown>) {
    busy = true;
    await action();
    busy = false;
  }
</script>

{#each startup.quarantined as module (module)}
  <section class="banner warn" role="alert">
    <ShieldAlert size={22} strokeWidth={1.75} aria-hidden="true" />
    <div class="text">
      <h2>{t('startup.quarantineTitle')}: {t(`startup.modules.${module}`)}</h2>
      <p>{t('startup.quarantineBody')}</p>
      <div class="buttons">
        <button
          type="button"
          class="primary"
          disabled={busy}
          onclick={() => run(() => settings.releaseModule(module))}
        >
          {t('startup.enableAgain')}
        </button>
        <button
          type="button"
          disabled={busy}
          onclick={() => run(() => settings.exportDiagnostics())}
        >
          {t('startup.exportDiagnostics')}
        </button>
      </div>
    </div>
  </section>
{/each}

{#if startup.safeMode}
  <section class="banner warn" role="alert">
    <ShieldAlert size={22} strokeWidth={1.75} aria-hidden="true" />
    <div class="text">
      <h2>{t('startup.safeTitle')}</h2>
      <p>{t('startup.safeBody')}</p>
      <div class="buttons">
        <button
          type="button"
          class="primary"
          disabled={busy}
          onclick={() => run(() => settings.leaveSafeMode())}
        >
          {t('startup.enableEffects')}
        </button>
        <button type="button" disabled={busy} onclick={() => run(() => settings.restoreCursors())}>
          {t('startup.restoreCursors')}
        </button>
        <button
          type="button"
          disabled={busy}
          onclick={() => run(() => settings.exportDiagnostics())}
        >
          {t('startup.exportDiagnostics')}
        </button>
      </div>
    </div>
  </section>
{:else if startup.crashedLastTime && !dismissed && startup.quarantined.length === 0}
  <section class="banner" role="status">
    <TriangleAlert size={20} strokeWidth={1.75} aria-hidden="true" />
    <div class="text">
      <h2>{t('startup.crashedTitle')}</h2>
      <p>{t('startup.crashedBody')}</p>
      <div class="buttons">
        <button type="button" onclick={() => (dismissed = true)}>{t('startup.dismiss')}</button>
        <button type="button" onclick={() => settings.exportDiagnostics()}>
          {t('startup.exportDiagnostics')}
        </button>
      </div>
    </div>
  </section>
{/if}

<style>
  .banner {
    display: flex;
    gap: 14px;
    padding: 16px 18px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }
  .banner :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--corona);
  }
  .warn {
    border-color: var(--flare);
    background: color-mix(in srgb, var(--flare) 10%, var(--surface));
  }
  h2 {
    font-size: 15px;
    font-weight: 600;
  }
  p {
    margin-top: 4px;
    color: var(--muted);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  button {
    padding: 6px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  button.primary {
    border: 0;
    background: var(--corona);
    color: var(--on-corona);
    font-weight: 500;
  }
  button:disabled {
    opacity: 0.6;
    cursor: progress;
  }
</style>
