<script lang="ts">
  import { X } from '@lucide/svelte';
  import { t } from '../i18n/i18n.svelte';
  import { normalizeAppName } from '../settings/types';

  let {
    id,
    title,
    hint,
    apps,
    suggestions,
    onchange,
    onfocus,
  }: {
    id: string;
    title: string;
    hint: string;
    apps: string[];
    suggestions: string[];
    onchange: (apps: string[]) => void;
    onfocus?: () => void;
  } = $props();

  let input = $state('');
  let error = $state<string | null>(null);
  let available = $derived(suggestions.filter((s) => !apps.includes(s)));

  function add(event: SubmitEvent) {
    event.preventDefault();
    const name = normalizeAppName(input);
    if (!name) {
      error = t('performance.invalidName');
      return;
    }
    if (apps.includes(name)) {
      error = t('performance.duplicate');
      return;
    }
    onchange([...apps, name]);
    input = '';
  }
</script>

<div class="block">
  <div class="title" id="{id}-title">{title}</div>
  <div class="hint">{hint}</div>

  {#if apps.length}
    <ul aria-labelledby="{id}-title">
      {#each apps as app (app)}
        <li>
          <span>{app}</span>
          <button
            type="button"
            aria-label={t('performance.remove', { app })}
            onclick={() => onchange(apps.filter((a) => a !== app))}
          >
            <X size={14} strokeWidth={2} aria-hidden="true" />
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">{t('performance.empty')}</p>
  {/if}

  <form onsubmit={add}>
    <input
      type="text"
      list="{id}-suggestions"
      placeholder={t('performance.addPlaceholder')}
      aria-labelledby="{id}-title"
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={error ? `${id}-error` : undefined}
      spellcheck="false"
      autocomplete="off"
      bind:value={input}
      oninput={() => (error = null)}
      {onfocus}
    />
    <datalist id="{id}-suggestions">
      {#each available as app (app)}<option value={app}></option>{/each}
    </datalist>
    <button type="submit" class="add">{t('performance.add')}</button>
  </form>
  {#if error}<div class="error" id="{id}-error" role="alert">{error}</div>{/if}
</div>

<style>
  .block {
    padding: 14px 0;
    border-top: 1px solid var(--line);
  }
  .title {
    font-weight: 500;
  }
  .hint,
  .empty {
    margin-top: 2px;
    color: var(--muted);
    font-size: 13px;
  }
  .empty {
    margin-top: 10px;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 10px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 4px 3px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--surface);
    font-size: 13px;
  }
  li button {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  li button:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  form {
    display: flex;
    gap: 8px;
    margin-top: 10px;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    user-select: text;
  }
  input::placeholder {
    color: var(--muted);
  }
  input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  .add {
    height: 34px;
    padding: 0 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .add:hover {
    border-color: var(--muted);
  }
  .error {
    margin-top: 6px;
    color: var(--danger);
    font-size: 13px;
  }
</style>
