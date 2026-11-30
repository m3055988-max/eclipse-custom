<script lang="ts">
  let {
    id,
    title,
    value,
    min,
    max,
    step,
    format,
    onchange,
  }: {
    id: string;
    title: string;
    value: number;
    min: number;
    max: number;
    step: number;
    format: (value: number) => string;
    onchange: (value: number) => void;
  } = $props();

  // Live value while dragging; saved once on release (change event).
  let draft = $state<number | null>(null);
  let shown = $derived(draft ?? value);
</script>

<div class="slider">
  <div class="head">
    <span class="title" id="{id}-label">{title}</span>
    <span class="value">{format(shown)}</span>
  </div>
  <input
    type="range"
    {min}
    {max}
    {step}
    value={shown}
    aria-labelledby="{id}-label"
    aria-valuetext={format(shown)}
    style:--fill="{((shown - min) / (max - min)) * 100}%"
    oninput={(e) => (draft = Number(e.currentTarget.value))}
    onchange={(e) => {
      const v = Number(e.currentTarget.value);
      draft = null;
      if (v !== value) onchange(v);
    }}
  />
</div>

<style>
  .slider {
    padding: 12px 0;
  }
  .head {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 6px;
  }
  .title {
    font-weight: 500;
  }
  .value {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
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
</style>
