<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    id,
    title,
    hint,
    children,
  }: { id: string; title: string; hint?: string; children: Snippet } = $props();
</script>

<div class="row">
  <div class="text">
    <div class="title" {id}>{title}</div>
    {#if hint}<div class="hint">{hint}</div>{/if}
  </div>
  {@render children()}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 14px 0;
  }
  .row + :global(.row) {
    border-top: 1px solid var(--line);
  }
  .title {
    font-weight: 500;
  }
  .hint {
    margin-top: 2px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
