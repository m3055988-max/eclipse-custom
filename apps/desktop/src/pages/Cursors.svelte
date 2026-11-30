<script lang="ts">
  import { Check, FolderInput, MousePointer2, RotateCcw } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import Card from '../lib/components/Card.svelte';
  import RangeSlider from '../lib/components/RangeSlider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { i18n, t } from '../lib/i18n/i18n.svelte';
  import { settings } from '../lib/settings/settings.svelte';
  import {
    CURSOR_CATEGORIES,
    cursorPixels,
    SEASONS,
    TRAIL_STYLES,
    type CursorCategory,
    type CursorSetInfo,
    type Season,
    type TrailStyle,
  } from '../lib/settings/types';

  type Tab = 'curated' | 'mine' | 'community';

  let sets = $state<CursorSetInfo[]>([]);
  let tab = $state<Tab>('curated');
  let category = $state<CursorCategory | 'all'>('all');
  let busy = $state<string | null>(null);
  let notice = $state<string | null>(null);

  let s = $derived(settings.value);
  let tabSets = $derived(sets.filter((set) => (tab === 'curated' ? set.builtin : !set.builtin)));
  let categories = $derived(
    CURSOR_CATEGORIES.filter((c) => tabSets.some((set) => set.categories.includes(c))),
  );
  let shown = $derived(
    category === 'all'
      ? tabSets
      : tabSets.filter((set) => set.categories.includes(category as CursorCategory)),
  );
  let currentName = $derived(sets.find((set) => set.id === s.cursorSet)?.name[i18n.locale]);

  const name = (set: CursorSetInfo) => set.name[i18n.locale];

  onMount(async () => {
    sets = await settings.listCursorSets();
  });

  async function apply(id: string) {
    busy = id;
    notice = null;
    await settings.applyCursorSet(id);
    busy = null;
  }

  async function restore() {
    busy = 'restore';
    if (await settings.restoreCursors()) notice = t('cursors.restored');
    busy = null;
  }

  async function importSet() {
    const set = await settings.importCursorSet();
    if (!set) return;
    sets = await settings.listCursorSets();
    tab = 'mine';
    notice = t('cursors.imported', { name: name(set) });
  }

  function setSeasonCursor(season: Season, id: string) {
    settings.update({ seasonCursorSets: { ...s.seasonCursorSets, [season]: id } });
  }
</script>

<div class="page">
  <header>
    <h1>{t('cursors.title')}</h1>
    <p>{t('cursors.subtitle')}</p>
  </header>

  <Card title={t('cursors.setsTitle')}>
    <div class="toolbar">
      <span class="current" role="status">
        {currentName ? t('cursors.current', { name: currentName }) : t('cursors.systemCursors')}
      </span>
      <Segmented
        labelledby="cursor-tabs"
        value={tab}
        options={(['curated', 'mine', 'community'] as Tab[]).map((v) => ({
          value: v,
          label: t(`cursors.tabs.${v}`),
        }))}
        onchange={(v) => {
          tab = v;
          category = 'all';
        }}
      />
    </div>
    <span id="cursor-tabs" class="visually-hidden">{t('cursors.setsTitle')}</span>

    {#if tab === 'community'}
      <p class="empty">{t('cursors.communitySoon')}</p>
    {:else}
      {#if categories.length > 1}
        <div class="chips" role="group" aria-label={t('cursors.setsTitle')}>
          {#each ['all', ...categories] as c (c)}
            <button
              type="button"
              class="chip"
              aria-pressed={category === c}
              onclick={() => (category = c as CursorCategory | 'all')}
            >
              {c === 'all' ? t('cursors.all') : t(`cursors.categories.${c}`)}
            </button>
          {/each}
        </div>
      {/if}

      {#if shown.length === 0}
        <p class="empty">{tab === 'mine' ? t('cursors.mineEmpty') : ''}</p>
      {:else}
        <ul class="grid">
          {#each shown as set (set.id)}
            {@const applied = s.cursorSet === set.id}
            <li class="set" class:applied>
              <div class="preview">
                {#if set.builtin}
                  <img src="/cursors/{set.id}.png" alt="" />
                {:else}
                  <MousePointer2 size={28} strokeWidth={1.5} aria-hidden="true" />
                  <span class="muted">{t('cursors.noPreview')}</span>
                {/if}
              </div>
              <div class="meta">
                <div>
                  <div class="name">{name(set)}</div>
                  <div class="tags">
                    {set.categories.map((c) => t(`cursors.categories.${c}`)).join(' · ')}
                  </div>
                </div>
                {#if applied}
                  <span class="badge">
                    <Check size={14} strokeWidth={2.5} aria-hidden="true" />{t('cursors.applied')}
                  </span>
                {:else}
                  <button
                    type="button"
                    class="apply"
                    disabled={busy !== null}
                    onclick={() => apply(set.id)}
                  >
                    {busy === set.id ? t('cursors.applying') : t('cursors.apply')}
                  </button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}

    <div class="actions">
      <div>
        <button type="button" class="secondary" onclick={importSet}>
          <FolderInput size={16} strokeWidth={2} aria-hidden="true" />{t('cursors.import')}
        </button>
        <p class="hint">{t('cursors.importHint')}</p>
      </div>
      <div class="restore">
        <button type="button" class="secondary" disabled={busy !== null} onclick={restore}>
          <RotateCcw size={16} strokeWidth={2} aria-hidden="true" />{t('cursors.restore')}
        </button>
        <p class="hint">{t('cursors.restoreHint')}</p>
      </div>
    </div>
    {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  </Card>

  <Card title={t('cursors.sizeTrailTitle')}>
    <RangeSlider
      id="cursor-size"
      title={t('cursors.size')}
      value={s.cursorSize}
      min={1}
      max={15}
      step={1}
      format={(v) => `${cursorPixels(v)} px`}
      onchange={(v) => settings.setCursorSize(v)}
    />
    <SettingRow id="cursor-trail" title={t('cursors.trail')} hint={t('cursors.trailHint')}>
      <Segmented
        labelledby="cursor-trail"
        value={s.cursorTrail}
        options={TRAIL_STYLES.map((v) => ({ value: v, label: t(`cursors.trails.${v}`) }))}
        onchange={(v: TrailStyle) => settings.update({ cursorTrail: v })}
      />
    </SettingRow>
  </Card>

  <Card title={t('cursors.seasonalTitle')}>
    <SettingRow id="cursor-seasonal" title={t('cursors.seasonal')} hint={t('cursors.seasonalHint')}>
      <Toggle
        labelledby="cursor-seasonal"
        checked={s.seasonalCursors}
        onchange={(v) => settings.update({ seasonalCursors: v })}
      />
    </SettingRow>
    <div class="seasons">
      {#each SEASONS as season (season)}
        <label>
          <span>{t(`effects.seasons.${season}`)}</span>
          <select
            value={s.seasonCursorSets[season]}
            disabled={!s.seasonalCursors}
            onchange={(e) => setSeasonCursor(season, e.currentTarget.value)}
          >
            {#each sets as set (set.id)}
              <option value={set.id}>{name(set)}</option>
            {/each}
          </select>
        </label>
      {/each}
    </div>
  </Card>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 860px;
  }
  h1 {
    font-size: 22px;
    font-weight: 600;
  }
  header p {
    margin-top: 4px;
    color: var(--muted);
  }
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin-top: 10px;
  }
  .current {
    color: var(--muted);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 14px;
  }
  .chip {
    padding: 4px 12px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .chip[aria-pressed='true'] {
    border-color: var(--corona);
    color: var(--text);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
    margin: 14px 0 0;
    padding: 0;
    list-style: none;
  }
  .set {
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .set.applied {
    border-color: var(--corona);
  }
  .preview {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 84px;
    background: linear-gradient(90deg, #1e2440 50%, #e8ebf3 50%);
  }
  .preview img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    padding: 10px;
  }
  .meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px;
  }
  .name {
    font-weight: 500;
  }
  .tags,
  .muted,
  .hint,
  .empty {
    color: var(--muted);
    font-size: 12px;
  }
  .empty {
    margin-top: 14px;
    font-size: 13px;
  }
  .apply {
    padding: 5px 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--corona);
    color: var(--on-corona);
    font-weight: 500;
    cursor: pointer;
  }
  .apply:disabled {
    opacity: 0.6;
    cursor: progress;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--corona);
    font-size: 13px;
    font-weight: 500;
  }
  .actions {
    display: flex;
    justify-content: space-between;
    gap: 24px;
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .restore {
    text-align: right;
  }
  .secondary {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .secondary:hover {
    border-color: var(--muted);
  }
  .hint {
    max-width: 320px;
    margin-top: 6px;
  }
  .restore .hint {
    margin-left: auto;
  }
  .notice {
    margin-top: 12px;
    color: var(--success);
    font-size: 13px;
  }
  .seasons {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    padding-bottom: 6px;
  }
  .seasons label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
  }
  select {
    height: 34px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }
  select:disabled {
    opacity: 0.5;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
</style>
