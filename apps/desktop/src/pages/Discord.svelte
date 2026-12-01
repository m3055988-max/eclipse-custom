<script lang="ts">
  import { Copy, Plus, ShieldCheck, Star, Trash2, X } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import Card from '../lib/components/Card.svelte';
  import DiscordPreview from '../lib/components/DiscordPreview.svelte';
  import RangeSlider from '../lib/components/RangeSlider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import SettingRow from '../lib/components/SettingRow.svelte';
  import Toggle from '../lib/components/Toggle.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
  import { settings } from '../lib/settings/settings.svelte';
  import {
    ACTIVITY_KINDS,
    DISCORD_ASSETS,
    STATUS_DISPLAYS,
    WIDGET_CORNERS,
    type WidgetCorner,
    isValidAppId,
    minutesToTime,
    newPresetId,
    timeToMinutes,
    type FieldError,
    type Preset,
    type ScheduleRule,
  } from '../lib/settings/types';

  let d = $derived(settings.value.discord);
  let status = $derived(settings.discordStatus);

  // Editor works on a copy; "Save" writes it back into the settings.
  let editingId = $state(settings.value.discord.selected);
  let draft = $state<Preset>(structuredClone($state.snapshot(settings.value.discord.presets[0]!)));
  let errors = $state<FieldError[]>([]);
  let preview = $state<Record<string, unknown> | null>(null);
  let notice = $state<string | null>(null);
  let appIdInput = $state(settings.value.discord.customAppId);

  function edit(id: string) {
    const p = d.presets.find((x) => x.id === id) ?? d.presets[0];
    if (!p) return;
    editingId = p.id;
    draft = structuredClone($state.snapshot(p));
    notice = null;
  }

  onMount(() => {
    edit(d.selected);
    settings.loadDiscordStatus();
  });

  // Validation and preview follow the draft (debounced).
  $effect(() => {
    const snapshot = $state.snapshot(draft) as Preset;
    const timer = setTimeout(async () => {
      errors = await settings.validatePreset(snapshot);
      preview = await settings.previewActivity(snapshot);
    }, 250);
    return () => clearTimeout(timer);
  });

  function problem(field: string): string | null {
    const e = errors.find((x) => x.field === field);
    return e ? t(`discord.presets.problems.${e.problem}`) : null;
  }

  async function save() {
    const presets = d.presets.map((p) => (p.id === editingId ? $state.snapshot(draft) : p));
    await settings.updateDiscord({ presets: presets as Preset[] });
    notice = t('discord.presets.saved');
  }

  async function add(copyOf?: Preset) {
    const id = newPresetId(d.presets.map((p) => p.id));
    const base = copyOf ?? d.presets[0]!;
    const preset: Preset = {
      ...structuredClone($state.snapshot(base)),
      id,
      name: copyOf
        ? t('discord.presets.copyName', { name: copyOf.name })
        : t('discord.presets.newName'),
    };
    await settings.updateDiscord({ presets: [...d.presets, preset] });
    edit(id);
  }

  async function remove(id: string) {
    if (d.presets.length <= 1) return;
    await settings.updateDiscord({ presets: d.presets.filter((p) => p.id !== id) });
    edit(settings.value.discord.selected);
  }

  function saveAppId() {
    const v = appIdInput.trim();
    if (v === '' || isValidAppId(v)) settings.updateDiscord({ customAppId: v });
  }

  function setRule(i: number, patch: Partial<ScheduleRule>) {
    const schedule = d.schedule.map((r, j) => (j === i ? { ...r, ...patch } : r));
    settings.updateDiscord({ schedule });
  }

  let statusText = $derived.by(() => {
    switch (status.state) {
      case 'connected':
        return status.user
          ? t('discord.status.connectedAs', { user: status.user })
          : t('discord.status.connected');
      case 'error':
        return t('discord.status.error', { message: status.message });
      default:
        return t(`discord.status.${status.state}`);
    }
  });
  let appIdBad = $derived(appIdInput.trim() !== '' && !isValidAppId(appIdInput));
</script>

<div class="page">
  <header>
    <div>
      <h1>{t('discord.title')}</h1>
      <p>{t('discord.subtitle')}</p>
    </div>
    <span
      class="pill"
      class:ok={status.state === 'connected'}
      class:bad={status.state === 'error'}
      role="status"
    >
      <span class="dot" aria-hidden="true"></span>{statusText}
    </span>
  </header>

  <Card title={t('discord.general.title')}>
    <SettingRow id="dc-enabled" title={t('discord.general.enabled')}>
      <Toggle
        labelledby="dc-enabled"
        checked={d.enabled}
        onchange={(v) => settings.updateDiscord({ enabled: v })}
      />
    </SettingRow>
    <div class="field">
      <label for="dc-appid">{t('discord.general.appId')}</label>
      <input
        id="dc-appid"
        inputmode="numeric"
        placeholder="123456789012345678"
        bind:value={appIdInput}
        onchange={saveAppId}
        aria-invalid={appIdBad ? 'true' : undefined}
      />
      <p class="hint" class:error={appIdBad}>
        {appIdBad ? t('discord.general.appIdInvalid') : t('discord.general.appIdHint')}
      </p>
      {#if status.state === 'noAppId'}<p class="hint warn">{t('discord.general.noBuiltin')}</p>{/if}
    </div>
    <SettingRow
      id="dc-games"
      title={t('discord.general.hideInGames')}
      hint={t('discord.general.hideInGamesHint')}
    >
      <Toggle
        labelledby="dc-games"
        checked={d.hideInGames}
        onchange={(v) => settings.updateDiscord({ hideInGames: v })}
      />
    </SettingRow>
    <SettingRow id="dc-widget" title={t('discord.widget.title')} hint={t('discord.widget.hint')}>
      <Toggle
        labelledby="dc-widget"
        checked={d.widget}
        onchange={(v) => settings.updateDiscord({ widget: v })}
      />
    </SettingRow>
    {#if d.widget}
      <SettingRow id="dc-widget-corner" title={t('discord.widget.corner')}>
        <Segmented
          labelledby="dc-widget-corner"
          value={d.widgetCorner}
          options={WIDGET_CORNERS.map((v) => ({
            value: v,
            label: t(`discord.widget.corners.${v}`),
          }))}
          onchange={(v: WidgetCorner) => settings.updateDiscord({ widgetCorner: v })}
        />
      </SettingRow>
    {/if}
    <RangeSlider
      id="dc-idle"
      title={t('discord.general.idle')}
      value={d.idleMinutes}
      min={0}
      max={60}
      step={5}
      format={(v) =>
        v === 0 ? t('discord.general.idleOff') : t('discord.general.idleMinutes', { n: v })}
      onchange={(v) => settings.updateDiscord({ idleMinutes: v })}
    />
    <div class="field">
      <label for="dc-idle-preset">{t('discord.general.idlePreset')}</label>
      <select
        id="dc-idle-preset"
        value={d.idlePreset ?? ''}
        onchange={(e) => settings.updateDiscord({ idlePreset: e.currentTarget.value || null })}
      >
        <option value="">{t('discord.general.idleClear')}</option>
        {#each d.presets as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </div>
    <SettingRow
      id="dc-hotkey"
      title={t('discord.general.hotkey')}
      hint={t('discord.general.hotkeyHint')}
    >
      <Toggle
        labelledby="dc-hotkey"
        checked={d.hotkeyEnabled}
        onchange={(v) => settings.updateDiscord({ hotkeyEnabled: v })}
      />
    </SettingRow>
    <p class="privacy">
      <ShieldCheck size={16} strokeWidth={2} aria-hidden="true" />{t('discord.privacy')}
    </p>
  </Card>

  <Card title={t('discord.presets.title')}>
    <div class="presets">
      <ul class="list">
        {#each d.presets as p (p.id)}
          <li>
            <button
              type="button"
              class="item"
              aria-current={p.id === editingId ? 'true' : undefined}
              onclick={() => edit(p.id)}
            >
              <span>{p.name}</span>
              {#if p.id === d.selected}
                <Star size={14} strokeWidth={2} aria-label={t('discord.presets.active')} />
              {/if}
            </button>
          </li>
        {/each}
        <li>
          <button type="button" class="item add" onclick={() => add()}>
            <Plus size={14} strokeWidth={2} aria-hidden="true" />{t('discord.presets.add')}
          </button>
        </li>
      </ul>

      <div class="editor">
        <div class="field">
          <label for="pf-name">{t('discord.presets.fields.name')}</label>
          <input id="pf-name" bind:value={draft.name} />
          {#if problem('name')}<p class="hint error">{problem('name')}</p>{/if}
        </div>

        <fieldset class="game">
          <legend>{t('discord.presets.game.title')}</legend>
          <div class="field">
            <label for="pf-gameName">{t('discord.presets.game.gameName')}</label>
            <input
              id="pf-gameName"
              placeholder="Eclipse Custom"
              bind:value={draft.gameName}
              aria-invalid={problem('gameName') ? 'true' : undefined}
            />
            <p class="hint" class:error={!!problem('gameName')}>
              {problem('gameName') ?? t('discord.presets.game.gameNameHint')}
            </p>
          </div>
          <div class="field">
            <label for="pf-statusDisplay">{t('discord.presets.game.statusDisplay')}</label>
            <select id="pf-statusDisplay" bind:value={draft.statusDisplay}>
              {#each STATUS_DISPLAYS as v (v)}<option value={v}>
                  {t(`discord.presets.statusDisplays.${v}`)}
                </option>{/each}
            </select>
          </div>
          <details open={draft.appId !== ''}>
            <summary>{t('discord.presets.game.advanced')}</summary>
            <p class="hint">{t('discord.presets.game.hint')}</p>
            <div class="field">
              <label for="pf-appId">{t('discord.presets.game.appId')}</label>
              <input
                id="pf-appId"
                inputmode="numeric"
                placeholder={t('discord.presets.game.appIdPlaceholder')}
                bind:value={draft.appId}
                aria-invalid={problem('appId') ? 'true' : undefined}
              />
              {#if problem('appId')}<p class="hint error">{problem('appId')}</p>{/if}
            </div>
            <ol>
              {#each [0, 1, 2, 3] as i (i)}<li>{t(`discord.presets.game.steps.${i}`)}</li>{/each}
            </ol>
          </details>
        </fieldset>
        <div class="field">
          <label for="pf-kind">{t('discord.presets.fields.kind')}</label>
          <select id="pf-kind" bind:value={draft.kind}>
            {#each ACTIVITY_KINDS as k (k)}<option value={k}>
                {t(`discord.presets.kinds.${k}`)}
              </option>{/each}
          </select>
        </div>
        {#each [['details', 'details'], ['state', 'state']] as const as [field, key] (field)}
          <div class="field">
            <label for="pf-{field}">{t(`discord.presets.fields.${key}`)}</label>
            <input id="pf-{field}" bind:value={draft[field as 'details' | 'state']} />
            {#if problem(field)}<p class="hint error">{problem(field)}</p>{/if}
          </div>
        {/each}
        <p class="hint">{t('discord.presets.variables')}</p>

        <div class="two">
          {#each [['largeImage', 'largeText'], ['smallImage', 'smallText']] as const as [img, txt] (img)}
            <div class="field">
              <label for="pf-{img}">{t(`discord.presets.fields.${img}`)}</label>
              <input
                id="pf-{img}"
                list="dc-assets"
                bind:value={draft[img as 'largeImage' | 'smallImage']}
              />
              {#if problem(img)}<p class="hint error">{problem(img)}</p>{/if}
              <label for="pf-{txt}" class="sub">{t(`discord.presets.fields.${txt}`)}</label>
              <input id="pf-{txt}" bind:value={draft[txt as 'largeText' | 'smallText']} />
              {#if problem(txt)}<p class="hint error">{problem(txt)}</p>{/if}
            </div>
          {/each}
        </div>
        <p class="hint">{t('discord.presets.fields.imageHint')}</p>
        <datalist id="dc-assets">
          {#each DISCORD_ASSETS as a (a)}<option value={a}></option>{/each}
        </datalist>

        <div class="two">
          <div class="field">
            <label for="pf-timer">{t('discord.presets.fields.timer')}</label>
            <select
              id="pf-timer"
              value={draft.timer.mode}
              onchange={(e) => {
                const mode = e.currentTarget.value;
                draft.timer =
                  mode === 'countdown'
                    ? { mode, minutes: 30 }
                    : { mode: mode as 'none' | 'elapsed' };
              }}
            >
              {#each ['none', 'elapsed', 'countdown'] as m (m)}<option value={m}>
                  {t(`discord.presets.timers.${m}`)}
                </option>{/each}
            </select>
            {#if draft.timer.mode === 'countdown'}
              <div class="inline">
                <input type="number" min="1" max="1440" bind:value={draft.timer.minutes} />
                <span>{t('discord.presets.fields.minutes')}</span>
              </div>
            {/if}
          </div>
          <div class="field">
            <label for="pf-party">{t('discord.presets.fields.party')}</label>
            <div class="inline">
              <input
                id="pf-party"
                type="checkbox"
                checked={draft.party !== null}
                onchange={(e) => (draft.party = e.currentTarget.checked ? [1, 4] : null)}
              />
              {#if draft.party}
                <input type="number" min="0" max="999" bind:value={draft.party[0]} />
                <span>{t('discord.presets.fields.partyOf')}</span>
                <input type="number" min="1" max="999" bind:value={draft.party[1]} />
              {/if}
            </div>
            {#if problem('party')}<p class="hint error">{problem('party')}</p>{/if}
          </div>
        </div>

        <div class="field">
          <span class="label">{t('discord.presets.fields.buttons')}</span>
          {#each draft.buttons as b, i (i)}
            <div class="inline button-row">
              <input
                placeholder={t('discord.presets.fields.buttonLabel')}
                bind:value={b.label}
                aria-label={t('discord.presets.fields.buttonLabel')}
              />
              <input
                placeholder={t('discord.presets.fields.buttonUrl')}
                bind:value={b.url}
                aria-label={t('discord.presets.fields.buttonUrl')}
              />
              <button
                type="button"
                class="icon"
                aria-label={t('discord.presets.fields.removeButton', { n: i + 1 })}
                onclick={() => (draft.buttons = draft.buttons.filter((_, j) => j !== i))}
              >
                <X size={14} strokeWidth={2} aria-hidden="true" />
              </button>
            </div>
            {#if problem(`buttons.${i}.label`) || problem(`buttons.${i}.url`)}
              <p class="hint error">
                {problem(`buttons.${i}.label`) ?? problem(`buttons.${i}.url`)}
              </p>
            {/if}
          {/each}
          {#if draft.buttons.length < 2}
            <button
              type="button"
              class="secondary small"
              onclick={() => (draft.buttons = [...draft.buttons, { label: '', url: 'https://' }])}
            >
              <Plus size={14} strokeWidth={2} aria-hidden="true" />{t(
                'discord.presets.fields.addButton',
              )}
            </button>
          {/if}
        </div>

        <div class="actions">
          <button type="button" class="primary" disabled={errors.length > 0} onclick={save}>
            {t('discord.presets.save')}
          </button>
          {#if editingId !== d.selected}
            <button
              type="button"
              class="secondary"
              onclick={() => settings.updateDiscord({ selected: editingId })}
            >
              <Star size={14} strokeWidth={2} aria-hidden="true" />{t('discord.presets.makeActive')}
            </button>
          {/if}
          <button type="button" class="secondary" onclick={() => add(draft)}>
            <Copy size={14} strokeWidth={2} aria-hidden="true" />{t('discord.presets.duplicate')}
          </button>
          {#if d.presets.length > 1}
            <button type="button" class="secondary danger" onclick={() => remove(editingId)}>
              <Trash2 size={14} strokeWidth={2} aria-hidden="true" />{t('discord.presets.delete')}
            </button>
          {/if}
        </div>
        {#if notice}<p class="notice" role="status">{notice}</p>{/if}
      </div>

      <div class="preview">
        <div class="label">{t('discord.preview.title')}</div>
        <DiscordPreview
          activity={preview}
          kind={draft.kind}
          appName={t('discord.preview.appName')}
        />
      </div>
    </div>
  </Card>

  <Card title={t('discord.schedule.title')}>
    <SettingRow
      id="dc-schedule"
      title={t('discord.schedule.enabled')}
      hint={t('discord.schedule.hint')}
    >
      <Toggle
        labelledby="dc-schedule"
        checked={d.scheduleEnabled}
        onchange={(v) => settings.updateDiscord({ scheduleEnabled: v })}
      />
    </SettingRow>
    {#if d.schedule.length === 0}<p class="hint">{t('discord.schedule.empty')}</p>{/if}
    {#each d.schedule as rule, i (i)}
      <div class="rule">
        <select
          value={rule.presetId}
          onchange={(e) => setRule(i, { presetId: e.currentTarget.value })}
          aria-label={t('discord.presets.title')}
        >
          {#each d.presets as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select>
        <div class="days" role="group">
          {#each [0, 1, 2, 3, 4, 5, 6] as day (day)}
            <button
              type="button"
              class="day"
              aria-pressed={(rule.days & (1 << day)) !== 0}
              onclick={() => setRule(i, { days: rule.days ^ (1 << day) })}
            >
              {t(`discord.schedule.days.${day}`)}
            </button>
          {/each}
        </div>
        <span>{t('discord.schedule.from')}</span>
        <input
          type="time"
          value={minutesToTime(rule.from)}
          onchange={(e) => setRule(i, { from: timeToMinutes(e.currentTarget.value) })}
        />
        <span>{t('discord.schedule.to')}</span>
        <input
          type="time"
          value={minutesToTime(rule.to)}
          onchange={(e) => setRule(i, { to: timeToMinutes(e.currentTarget.value) })}
        />
        <button
          type="button"
          class="icon"
          aria-label={t('discord.schedule.remove')}
          onclick={() => settings.updateDiscord({ schedule: d.schedule.filter((_, j) => j !== i) })}
        >
          <X size={14} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>
    {/each}
    <button
      type="button"
      class="secondary small"
      onclick={() =>
        settings.updateDiscord({
          schedule: [
            ...d.schedule,
            { presetId: d.selected, days: 0b0011111, from: 9 * 60, to: 18 * 60 },
          ],
        })}
    >
      <Plus size={14} strokeWidth={2} aria-hidden="true" />{t('discord.schedule.add')}
    </button>
  </Card>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 980px;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }
  h1 {
    font-size: 22px;
    font-weight: 600;
  }
  header p {
    margin-top: 4px;
    color: var(--muted);
  }
  .pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 8px;
    max-width: 340px;
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--muted);
    font-size: 12px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .pill.ok .dot {
    background: var(--success);
  }
  .pill.bad .dot {
    background: var(--danger);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 0;
  }
  label,
  .label {
    font-weight: 500;
  }
  .sub {
    margin-top: 8px;
    font-weight: 400;
    color: var(--muted);
    font-size: 13px;
  }
  input:not([type='checkbox']),
  select {
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    user-select: text;
  }
  input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  .hint {
    color: var(--muted);
    font-size: 12px;
  }
  .hint.error {
    color: var(--danger);
  }
  .hint.warn {
    color: var(--corona);
  }
  .privacy {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 10px;
    color: var(--muted);
    font-size: 13px;
  }
  .privacy :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--success);
  }
  .presets {
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr) 300px;
    gap: 20px;
    margin-top: 12px;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 100%;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    cursor: pointer;
  }
  .item[aria-current='true'] {
    border-color: var(--line);
    background: var(--surface-3);
    color: var(--text);
  }
  .item :global(svg) {
    color: var(--corona);
  }
  .item.add {
    justify-content: flex-start;
  }
  .game {
    margin: 8px 0;
    padding: 4px 14px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }
  .game legend {
    padding: 0 6px;
    font-weight: 600;
  }
  .game details {
    margin-top: 4px;
    font-size: 13px;
  }
  .game summary {
    color: var(--corona);
    cursor: pointer;
  }
  .game ol {
    margin: 6px 0 0;
    padding-left: 20px;
    color: var(--muted);
    line-height: 1.6;
    user-select: text;
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
  }
  .inline input[type='number'] {
    width: 80px;
  }
  .button-row input {
    flex: 1;
    min-width: 0;
  }
  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    cursor: pointer;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  .primary,
  .secondary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .primary {
    border: 0;
    background: var(--corona);
    color: var(--on-corona);
    font-weight: 500;
  }
  .primary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .secondary {
    border: 1px solid var(--line);
    background: var(--surface-3);
  }
  .secondary.small {
    align-self: flex-start;
    margin-top: 6px;
    padding: 5px 10px;
    font-size: 13px;
  }
  .secondary.danger {
    color: var(--danger);
  }
  .notice {
    margin-top: 8px;
    color: var(--success);
    font-size: 13px;
  }
  .preview .label {
    display: block;
    margin-bottom: 8px;
  }
  .rule {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  .days {
    display: flex;
    gap: 2px;
  }
  .day {
    width: 32px;
    height: 30px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }
  .day[aria-pressed='true'] {
    border-color: var(--corona);
    background: color-mix(in srgb, var(--corona) 18%, transparent);
    color: var(--text);
  }
  @media (max-width: 1100px) {
    .presets {
      grid-template-columns: 160px minmax(0, 1fr);
    }
    .preview {
      grid-column: 1 / -1;
    }
  }
</style>
