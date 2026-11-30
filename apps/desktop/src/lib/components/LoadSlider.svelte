<script lang="ts">
  import { t } from '../i18n/i18n.svelte';
  import { LOAD_LEVELS, LOAD_LEVEL_INFO, type LoadLevel } from '../settings/types';

  let {
    value,
    onchange,
    labelledby,
  }: { value: LoadLevel; onchange: (value: LoadLevel) => void; labelledby: string } = $props();

  let index = $derived(LOAD_LEVELS.indexOf(value));
  let info = $derived(LOAD_LEVEL_INFO[value]);
  let valueText = $derived(
    `${t(`performance.levels.${value}`)}, ${t('governor.limits', { fps: info.fps, density: info.density })}`,
  );

  function oninput(event: Event) {
    const i = Number((event.currentTarget as HTMLInputElement).value);
    const level = LOAD_LEVELS[i];
    if (level && level !== value) onchange(level);
  }
</script>

<div class="slider">
  <input
    type="range"
    min="0"
    max={LOAD_LEVELS.length - 1}
    step="1"
    value={index}
    aria-labelledby={labelledby}
    aria-valuetext={valueText}
    style:--fill="{(index / (LOAD_LEVELS.length - 1)) * 100}%"
    {oninput}
  />
  <div class="ticks" aria-hidden="true">
    {#each LOAD_LEVELS as level (level)}
      <span class:active={level === value}>{t(`performance.levels.${level}`)}</span>
    {/each}
  </div>
  <div class="readout">{t('governor.limits', { fps: info.fps, density: info.density })}</div>
</div>

<style>
  .slider {
    width: 100%;
    margin-top: 12px;
  }
  input {
    width: 100%;
    height: 22px;
    margin: 0;
    background: transparent;
    appearance: none;
    cursor: pointer;
  }
  input::-webkit-slider-runnable-track {
    height: 6px;
    border-radius: 3px;
    background: linear-gradient(
      to right,
      var(--corona) 0 var(--fill),
      var(--surface-3) var(--fill) 100%
    );
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 18px;
    height: 18px;
    margin-top: -6px;
    border: 3px solid var(--corona);
    border-radius: 50%;
    background: var(--void);
  }
  .ticks {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    color: var(--muted);
    font-size: 12px;
  }
  .ticks span {
    width: 20%;
    text-align: center;
  }
  .ticks span:first-child {
    text-align: left;
  }
  .ticks span:last-child {
    text-align: right;
  }
  .ticks .active {
    color: var(--text);
    font-weight: 500;
  }
  .readout {
    margin-top: 8px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
