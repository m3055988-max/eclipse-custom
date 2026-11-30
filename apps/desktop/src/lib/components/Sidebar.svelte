<script lang="ts">
  import { t } from '../i18n/i18n.svelte';
  import { FOOTER_NAV, MAIN_NAV, type NavItem, type PageId } from '../navigation';
  import Logo from './Logo.svelte';

  let { current, onnavigate }: { current: PageId; onnavigate: (id: PageId) => void } = $props();

  let nav: HTMLElement;

  // Up/Down arrows move focus between sidebar items; Tab still works as usual.
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    const items = Array.from(nav.querySelectorAll<HTMLButtonElement>('button'));
    const index = items.indexOf(document.activeElement as HTMLButtonElement);
    if (index < 0) return;
    event.preventDefault();
    const step = event.key === 'ArrowDown' ? 1 : -1;
    items[(index + step + items.length) % items.length]?.focus();
  }
</script>

{#snippet item(entry: NavItem)}
  <button
    type="button"
    class="item"
    aria-current={entry.id === current ? 'page' : undefined}
    onclick={() => onnavigate(entry.id)}
  >
    <entry.icon size={18} strokeWidth={1.75} aria-hidden="true" />
    <span>{t(`nav.${entry.id}`)}</span>
  </button>
{/snippet}

<aside>
  <div class="brand">
    <Logo size={30} />
    <span>{t('app.name')}</span>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav bind:this={nav} aria-label={t('nav.label')} {onkeydown}>
    <div class="group">
      {#each MAIN_NAV as entry (entry.id)}{@render item(entry)}{/each}
    </div>
    <div class="group">
      {#each FOOTER_NAV as entry (entry.id)}{@render item(entry)}{/each}
    </div>
  </nav>
</aside>

<style>
  aside {
    display: flex;
    flex-direction: column;
    width: 232px;
    flex: none;
    padding: 18px 12px;
    background: var(--surface);
    border-right: 1px solid var(--line);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px 22px;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: 0.01em;
  }
  nav {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: space-between;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 9px 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    cursor: pointer;
    transition:
      background var(--dur) var(--ease),
      color var(--dur) var(--ease);
  }
  .item:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .item[aria-current='page'] {
    background: var(--surface-3);
    color: var(--text);
  }
  .item[aria-current='page']::before {
    content: '';
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 3px;
    border-radius: 2px;
    background: var(--corona);
  }
  .item[aria-current='page'] :global(svg) {
    color: var(--corona);
  }
</style>
