<script lang="ts">
  import { Flower2, Leaf, RotateCcw, Snowflake, Sparkles } from '@lucide/svelte';
  import Card from '../lib/components/Card.svelte';
  import RangeSlider from '../lib/components/RangeSlider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import { settings } from '../lib/settings/settings.svelte';
  import {
    EFFECT_DEFAULTS,
    EFFECT_RANGES,
    resolveSeason,
    SEASON_CHOICES,
    type SeasonChoice,
  } from '../lib/settings/types';

  const month = new Date().getMonth() + 1;
  const icons = { winter: Snowflake, spring: Flower2, summer: Sparkles, autumn: Leaf };

  let s = $derived(settings.value);
  let season = $derived(resolveSeason(s.seasonChoice, month));
  let SeasonIcon = $derived(icons[season]);
  let seasonOptions = $derived(
    SEASON_CHOICES.map((value) => ({ value, label: t(`effects.seasons.${value}`) })),
  );

  const pct = (v: number) => `${v} %`;
  function wind(v: number): string {
    if (v === 0) return t('effects.windNone');
    return t(v < 0 ? 'effects.windLeft' : 'effects.windRight', { value: Math.abs(v) });
  }
</script>

<div class="page">
  <header>
    <h1>{t('effects.title')}</h1>
    <p>{t('effects.subtitle')}</p>
  </header>

  <Card title={t('effects.seasonalTitle')}>
    <SettingRow id="fx-enabled" title={t('effects.enabled')}>
      <Toggle
        labelledby="fx-enabled"
        checked={s.effectsEnabled}
        onchange={(v) => settings.update({ effectsEnabled: v })}
      />
    </SettingRow>
    <SettingRow
      id="fx-season"
      title={t('effects.season')}
      hint={s.seasonChoice === 'auto'
        ? t('effects.autoNow', { season: t(`effects.seasons.${season}`).toLowerCase() })
        : undefined}
    >
      <Segmented
        labelledby="fx-season"
        value={s.seasonChoice}
        options={seasonOptions}
        onchange={(v: SeasonChoice) => settings.update({ seasonChoice: v })}
      />
    </SettingRow>
    <div class="current">
      <SeasonIcon size={20} strokeWidth={1.75} aria-hidden="true" />
      <span>{t(`effects.descriptions.${season}`)}</span>
    </div>
  </Card>

  <Card title={t('effects.tuneTitle')}>
    <RangeSlider
      id="fx-density"
      title={t('effects.density')}
      value={s.effectDensity}
      {...EFFECT_RANGES.effectDensity}
      format={pct}
      onchange={(v) => settings.update({ effectDensity: v })}
    />
    <RangeSlider
      id="fx-speed"
      title={t('effects.speed')}
      value={s.effectSpeed}
      {...EFFECT_RANGES.effectSpeed}
      format={pct}
      onchange={(v) => settings.update({ effectSpeed: v })}
    />
    <RangeSlider
      id="fx-wind"
      title={t('effects.wind')}
      value={s.effectWind}
      {...EFFECT_RANGES.effectWind}
      format={wind}
      onchange={(v) => settings.update({ effectWind: v })}
    />
    <RangeSlider
      id="fx-size"
      title={t('effects.size')}
      value={s.effectSize}
      {...EFFECT_RANGES.effectSize}
      format={pct}
      onchange={(v) => settings.update({ effectSize: v })}
    />
    <SettingRow
      id="fx-accumulation"
      title={t('effects.accumulation')}
      hint={t('effects.accumulationHint')}
    >
      <Toggle
        labelledby="fx-accumulation"
        checked={s.snowAccumulation}
        onchange={(v) => settings.update({ snowAccumulation: v })}
      />
    </SettingRow>
    <div class="footer">
      <p>
        {t('effects.loadNote', {
          fps: settings.status.fps,
          density: settings.status.densityPercent,
        })}
      </p>
      <button type="button" class="reset" onclick={() => settings.update({ ...EFFECT_DEFAULTS })}>
        <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />
        {t('effects.reset')}
      </button>
    </div>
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
  header p {
    margin-top: 4px;
    color: var(--muted);
  }
  .current {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 4px;
    padding: 12px 14px;
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
  }
  .current :global(svg) {
    color: var(--corona);
  }
  .footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .footer p {
    color: var(--muted);
    font-size: 13px;
  }
  .reset {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .reset:hover {
    border-color: var(--muted);
  }
</style>
