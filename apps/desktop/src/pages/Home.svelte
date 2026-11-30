<script lang="ts">
  import { Dock, Image, PartyPopper } from '@lucide/svelte';
  import Card from '../lib/components/Card.svelte';
  import GovernorCard from '../lib/components/GovernorCard.svelte';
  import Logo from '../lib/components/Logo.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import { settings } from '../lib/settings/settings.svelte';

  const upcoming = [
    { key: 'wallpapers', icon: Image },
    { key: 'dock', icon: Dock },
    { key: 'newYear', icon: PartyPopper },
  ];
</script>

<div class="page">
  <section class="hero">
    <Logo size={64} />
    <div>
      <h1>{t('home.welcome')}</h1>
      <p>{t('home.subtitle')}</p>
    </div>
  </section>

  <div class="grid">
    <GovernorCard />
    <Card title={t('home.quickTitle')}>
      <SettingRow
        id="home-autostart"
        title={t('settings.autostart')}
        hint={t('settings.autostartHint')}
      >
        <Toggle
          labelledby="home-autostart"
          checked={settings.value.autostart}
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
          checked={settings.value.closeToTray}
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
