<script lang="ts">
  import { ArrowRight, Dock, Image, MousePointer2, PartyPopper } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import Card from '../lib/components/Card.svelte';
  import GovernorCard from '../lib/components/GovernorCard.svelte';
  import LoadBadge from '../lib/components/LoadBadge.svelte';
  import Logo from '../lib/components/Logo.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import StartupBanner from '../lib/components/StartupBanner.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { i18n, t } from '../lib/i18n/i18n.svelte';
  import type { PageId } from '../lib/navigation';
  import { settings } from '../lib/settings/settings.svelte';
  import type { CursorSetInfo } from '../lib/settings/types';

  let { onnavigate }: { onnavigate: (id: PageId) => void } = $props();

  const upcoming = [
    { key: 'wallpapers', icon: Image },
    { key: 'dock', icon: Dock },
    { key: 'newYear', icon: PartyPopper },
  ];

  let sets = $state<CursorSetInfo[]>([]);
  onMount(async () => {
    sets = await settings.listCursorSets();
  });

  let s = $derived(settings.value);
  let cursorName = $derived(
    sets.find((set) => set.id === s.cursorSet)?.name[i18n.locale] ?? t('status.cursorsSystem'),
  );
</script>

<div class="page">
  <StartupBanner />

  <section class="hero">
    <Logo size={64} />
    <div class="hero-text">
      <h1>{t('home.welcome')}</h1>
      <p>{t('home.subtitle')}</p>
    </div>
    <LoadBadge />
  </section>

  <div class="grid">
    <GovernorCard onopen={() => onnavigate('effects')} />

    <Card title={t('status.cursorsTitle')}>
      <div class="status">
        <MousePointer2 size={20} strokeWidth={1.75} aria-hidden="true" />
        <div>
          <div class="state">{cursorName}</div>
          <div class="detail">
            {t('status.trail', { trail: t(`cursors.trails.${s.cursorTrail}`).toLowerCase() })}
          </div>
        </div>
      </div>
      <button type="button" class="link" onclick={() => onnavigate('cursors')}>
        {t('status.open')}
        <ArrowRight size={14} strokeWidth={2} aria-hidden="true" />
      </button>
    </Card>

    <Card title={t('home.quickTitle')}>
      <SettingRow
        id="home-autostart"
        title={t('settings.autostart')}
        hint={t('settings.autostartHint')}
      >
        <Toggle
          labelledby="home-autostart"
          checked={s.autostart}
          onchange={(v) => settings.setAutostart(v)}
        />
      </SettingRow>
      <SettingRow
        id="home-tray"
        title={t('settings.closeToTray')}
        hint={t('settings.closeToTrayHint')}
      >
        <Toggle
          labelledby="home-tray"
          checked={s.closeToTray}
          onchange={(v) => settings.update({ closeToTray: v })}
        />
      </SettingRow>
    </Card>

    <Card title={t('home.nextTitle')}>
      <ul>
        {#each upcoming as entry (entry.key)}
          <li>
            <entry.icon size={18} strokeWidth={1.75} aria-hidden="true" />
            <span>{t(`home.next.${entry.key}`)}</span>
          </li>
        {/each}
      </ul>
    </Card>
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 26px 28px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }
  .hero-text {
    flex: 1;
    min-width: 0;
  }
  h1 {
    font-size: 22px;
    font-weight: 600;
  }
  .hero p {
    margin-top: 4px;
    color: var(--muted);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 20px;
    align-items: start;
  }
  .status {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin-top: 14px;
  }
  .status :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--corona);
  }
  .state {
    font-weight: 500;
  }
  .detail {
    color: var(--muted);
    font-size: 13px;
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 16px;
    padding: 6px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .link:hover {
    border-color: var(--muted);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 14px;
    margin: 14px 0 6px;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }
  li :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--corona);
  }
</style>
