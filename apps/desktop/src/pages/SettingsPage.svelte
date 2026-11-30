<script lang="ts">
  import Card from '../lib/components/Card.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import type { Locale } from '../lib/i18n/translate';
  import { settings } from '../lib/settings/settings.svelte';
  import type { ReducedMotion } from '../lib/settings/types';

  // Language names are always shown in their own language.
  const languages: { value: Locale; label: string }[] = [
    { value: 'ru', label: 'Русский' },
    { value: 'en', label: 'English' },
  ];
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

  <Card title={t('settings.about')}>
    <dl>
      <dt>{t('settings.version')}</dt>
      <dd>{settings.info.version}</dd>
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
