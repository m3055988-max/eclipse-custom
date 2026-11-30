<script lang="ts">
  let {
    checked,
    onchange,
    labelledby,
  }: { checked: boolean; onchange: (value: boolean) => void; labelledby: string } = $props();
</script>

<button
  type="button"
  role="switch"
  class="toggle"
  aria-checked={checked}
  aria-labelledby={labelledby}
  onclick={() => onchange(!checked)}
>
  <span class="thumb"></span>
</button>

<style>
  .toggle {
    position: relative;
    flex: none;
    width: 40px;
    height: 22px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--surface-3);
    cursor: pointer;
    transition:
      background var(--dur) var(--ease),
      border-color var(--dur) var(--ease);
  }
  .toggle[aria-checked='true'] {
    background: var(--corona);
    border-color: var(--corona);
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text);
    transition:
      transform var(--dur) var(--ease),
      background var(--dur) var(--ease);
  }
  .toggle[aria-checked='true'] .thumb {
    transform: translateX(18px);
    background: var(--on-corona);
  }
</style>
