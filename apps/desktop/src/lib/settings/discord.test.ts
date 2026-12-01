import { describe, expect, it } from 'vitest';
import { dictionaries, lookup } from '../i18n/translate';
import {
  ACTIVITY_KINDS,
  DEFAULT_SETTINGS,
  isValidAppId,
  minutesToTime,
  newPresetId,
  timeToMinutes,
} from './types';

describe('discord helpers', () => {
  it('accepts only 17–20 digit application ids', () => {
    expect(isValidAppId('123456789012345678')).toBe(true);
    expect(isValidAppId(' 12345678901234567 ')).toBe(true);
    expect(isValidAppId('12345678901234567890')).toBe(true);
    expect(isValidAppId('1234567890123456')).toBe(false);
    expect(isValidAppId('123456789012345678901')).toBe(false);
    expect(isValidAppId('dddddddddddddddddd')).toBe(false);
    expect(isValidAppId('')).toBe(false);
  });

  it('converts times both ways', () => {
    expect(minutesToTime(0)).toBe('00:00');
    expect(minutesToTime(9 * 60 + 5)).toBe('09:05');
    expect(minutesToTime(23 * 60 + 59)).toBe('23:59');
    for (const m of [0, 1, 59, 60, 540, 1439]) expect(timeToMinutes(minutesToTime(m))).toBe(m);
    expect(timeToMinutes('')).toBe(0);
  });

  it('makes unique preset ids', () => {
    expect(newPresetId([])).toBe('preset-1');
    expect(newPresetId(['default', 'work'])).toBe('preset-3');
    expect(newPresetId(['preset-2', 'preset-3'])).toBe('preset-4');
  });

  it('ships three valid default presets', () => {
    const d = DEFAULT_SETTINGS.discord;
    expect(d.enabled).toBe(false);
    expect(d.presets.map((p) => p.id)).toEqual(['default', 'work', 'away']);
    expect(d.presets.some((p) => p.id === d.selected)).toBe(true);
    expect(d.presets.some((p) => p.id === d.idlePreset)).toBe(true);
  });
});

describe('discord translations', () => {
  const keys = [
    ...ACTIVITY_KINDS.map((k) => `discord.presets.kinds.${k}`),
    ...ACTIVITY_KINDS.map((k) => `discord.preview.${k}`),
    ...['none', 'elapsed', 'countdown'].map((m) => `discord.presets.timers.${m}`),
    ...['tooShort', 'tooLong', 'required', 'badUrl', 'tooMany', 'partyInvalid', 'badAppId'].map(
      (p) => `discord.presets.problems.${p}`,
    ),
    ...['off', 'noAppId', 'idle', 'waitingForDiscord', 'connected', 'error'].map(
      (s) => `discord.status.${s}`,
    ),
    ...[0, 1, 2, 3, 4, 5, 6].map((d) => `discord.schedule.days.${d}`),
    ...['name', 'state', 'details'].map((v) => `discord.presets.statusDisplays.${v}`),
    ...[0, 1, 2, 3].map((i) => `discord.presets.game.steps.${i}`),
  ];
  for (const [locale, dict] of Object.entries(dictionaries)) {
    it(`${locale} has every discord string`, () => {
      for (const key of keys) expect(lookup(dict, key), `${locale}: ${key}`).toBeTypeOf('string');
    });
  }
});
