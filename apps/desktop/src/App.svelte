<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount, tick } from 'svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import { i18n, t } from './lib/i18n/i18n.svelte';
  import type { PageId } from './lib/navigation';
  import { settings } from './lib/settings/settings.svelte';
  import { shouldReduceMotion } from './lib/settings/types';
  import Cursors from './pages/Cursors.svelte';
  import Discord from './pages/Discord.svelte';
  import Dock from './pages/Dock.svelte';
  import Glass from './pages/Glass.svelte';
  import Effects from './pages/Effects.svelte';
  import Home from './pages/Home.svelte';
  import ModulePlaceholder from './pages/ModulePlaceholder.svelte';
  import SettingsPage from './pages/SettingsPage.svelte';
  import Support from './pages/Support.svelte';

  let page = $state<PageId>('home');
  let main: HTMLElement;

  const motionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  let systemReducedMotion = $state(motionQuery.matches);

  $effect(() => {
    i18n.locale = settings.value.language;
  });

  $effect(() => {
    const reduce = shouldReduceMotion(settings.value.reducedMotion, systemReducedMotion);
    document.documentElement.dataset.motion = reduce ? 'reduce' : 'full';
  });

  function navigate(id: PageId) {
    page = id;
    main.scrollTop = 0;
  }

  onMount(() => {
    const onMotionChange = (e: MediaQueryListEvent) => (systemReducedMotion = e.matches);
    motionQuery.addEventListener('change', onMotionChange);

    if (isTauri()) {
      // The dock's context menu asks for its settings page.
      listen<PageId>('navigate', (e) => navigate(e.payload));
    }
    settings.load().then(async () => {
      await tick();
      // The window is created hidden; show it once the first real frame is ready.
      if (isTauri()) await getCurrentWindow().show();
    });

    return () => motionQuery.removeEventListener('change', onMotionChange);
  });
</script>

<div class="shell">
  <Sidebar current={page} onnavigate={navigate} />
  <main bind:this={main}>
    {#if settings.error}
      <div class="error" role="alert">{settings.error}</div>
    {/if}
    {#if !settings.loaded}
      <span class="visually-hidden">{t('app.name')}</span>
    {:else if page === 'home'}
      <Home onnavigate={navigate} />
    {:else if page === 'glass'}
      <Glass />
    {:else if page === 'dock'}
      <Dock />
    {:else if page === 'discord'}
      <Discord />
    {:else if page === 'cursors'}
      <Cursors />
    {:else if page === 'effects'}
      <Effects />
    {:else if page === 'settings'}
      <SettingsPage />
    {:else if page === 'support'}
      <Support />
    {:else}
      <ModulePlaceholder id={page} />
    {/if}
  </main>
</div>

<style>
  .shell {
    display: flex;
    height: 100%;
  }
  main {
    flex: 1;
    min-width: 0;
    padding: 28px 32px;
    overflow-y: auto;
  }
  .error {
    margin-bottom: 16px;
    padding: 10px 14px;
    border: 1px solid var(--danger);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--danger) 12%, transparent);
    user-select: text;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
</style>
