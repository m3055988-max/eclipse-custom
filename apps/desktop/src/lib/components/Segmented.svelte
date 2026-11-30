<script lang="ts" generics="T extends string">
  let {
    value,
    options,
    onchange,
    labelledby,
  }: {
    value: T;
    options: { value: T; label: string }[];
    onchange: (value: T) => void;
    labelledby: string;
  } = $props();

  let buttons: HTMLButtonElement[] = $state([]);

  // Radio-group keyboard pattern: arrows move and select, Tab leaves the group.
  function onkeydown(event: KeyboardEvent, index: number) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    const next = (index + step + options.length) % options.length;
    const option = options[next];
    if (!option) return;
    onchange(option.value);
    buttons[next]?.focus();
  }
</script>

<div class="segmented" role="radiogroup" aria-labelledby={labelledby}>
  {#each options as option, i (option.value)}
    <button
      bind:this={buttons[i]}
      type="button"
      role="radio"
      aria-checked={option.value === value}
      tabindex={option.value === value ? 0 : -1}
      onclick={() => onchange(option.value)}
      onkeydown={(e) => onkeydown(e, i)}
    >
      {option.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    flex: none;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface);
  }
  button {
    padding: 5px 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    white-space: nowrap;
    transition:
      background var(--dur) var(--ease),
      color var(--dur) var(--ease);
  }
  button:hover {
    color: var(--text);
  }
  button[aria-checked='true'] {
    background: var(--surface-3);
    color: var(--text);
  }
</style>
