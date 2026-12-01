<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../i18n/i18n.svelte';
  import type { ActivityKind } from '../settings/types';

  let {
    activity,
    kind,
    appName,
  }: { activity: Record<string, unknown> | null; kind: ActivityKind; appName: string } = $props();

  // The preview renders the exact JSON that will be sent to Discord.
  type Assets = {
    large_image?: string;
    large_text?: string;
    small_image?: string;
    small_text?: string;
  };
  type Timestamps = { start?: number; end?: number };
  let assets = $derived((activity?.assets ?? {}) as Assets);
  let timestamps = $derived((activity?.timestamps ?? null) as Timestamps | null);
  let party = $derived((activity?.party as { size?: [number, number] } | undefined)?.size ?? null);
  let buttons = $derived((activity?.buttons ?? []) as { label: string; url: string }[]);

  let now = $state(Date.now() / 1000);
  onMount(() => {
    const id = setInterval(() => (now = Date.now() / 1000), 1000);
    return () => clearInterval(id);
  });

  function image(key: string | undefined): string | null {
    if (!key) return null;
    if (key.startsWith('https://')) return key;
    return /^[a-z0-9_]+$/.test(key) ? `/discord/${key}.png` : null;
  }

  function clock(seconds: number): string {
    const s = Math.max(0, Math.floor(seconds));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const pad = (n: number) => String(n).padStart(2, '0');
    return h > 0 ? `${h}:${pad(m)}:${pad(s % 60)}` : `${pad(m)}:${pad(s % 60)}`;
  }

  let timer = $derived(
    timestamps?.end
      ? t('discord.preview.left', { time: clock(timestamps.end - now) })
      : timestamps?.start
        ? t('discord.preview.elapsed', { time: clock(now - timestamps.start) })
        : null,
  );
</script>

<div class="card" aria-label={t('discord.preview.title')}>
  {#if !activity}
    <p class="empty">{t('discord.preview.empty')}</p>
  {:else}
    <div class="heading">{t(`discord.preview.${kind}`)}</div>
    <div class="row">
      <div class="images">
        {#if image(assets.large_image)}
          <img class="large" src={image(assets.large_image)} alt="" title={assets.large_text} />
        {:else}
          <div class="large placeholder"></div>
        {/if}
        {#if image(assets.small_image)}
          <img class="small" src={image(assets.small_image)} alt="" title={assets.small_text} />
        {/if}
      </div>
      <div class="text">
        <div class="name">{typeof activity.name === 'string' ? activity.name : appName}</div>
        {#if activity.details}<div>{activity.details}</div>{/if}
        {#if activity.state}
          <div>
            {activity.state}
            {#if party}{t('discord.preview.party', { cur: party[0], max: party[1] })}{/if}
          </div>
        {/if}
        {#if timer}<div class="timer">{timer}</div>{/if}
      </div>
    </div>
    {#each buttons as b (b.label + b.url)}
      <div class="button" title={b.url}>{b.label}</div>
    {/each}
  {/if}
</div>

<style>
  /* Discord's own dark palette, so the preview looks like the real card. */
  .card {
    padding: 14px;
    border-radius: 8px;
    background: #232428;
    color: #dbdee1;
    font-size: 13px;
    user-select: text;
  }
  .heading {
    margin-bottom: 10px;
    color: #f2f3f5;
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .row {
    display: flex;
    gap: 12px;
  }
  .images {
    position: relative;
    flex: none;
    width: 72px;
    height: 72px;
  }
  .large {
    width: 72px;
    height: 72px;
    border-radius: 8px;
    object-fit: cover;
  }
  .placeholder {
    background: #3f4147;
  }
  .small {
    position: absolute;
    right: -4px;
    bottom: -4px;
    width: 24px;
    height: 24px;
    border: 3px solid #232428;
    border-radius: 50%;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .text div {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    color: #f2f3f5;
    font-weight: 600;
  }
  .timer {
    font-variant-numeric: tabular-nums;
  }
  .button {
    margin-top: 8px;
    padding: 7px;
    border-radius: 4px;
    background: #4e5058;
    color: #fff;
    text-align: center;
    font-weight: 500;
  }
  .empty {
    color: #949ba4;
    text-align: center;
  }
</style>
