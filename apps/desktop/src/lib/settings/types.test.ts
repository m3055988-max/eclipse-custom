import { describe, expect, it } from 'vitest';
import { dictionaries, lookup } from '../i18n/translate';
import {
  CURSOR_CATEGORIES,
  cursorPixels,
  formatCpu,
  TRAIL_STYLES,
  LOAD_LEVELS,
  LOAD_LEVEL_INFO,
  normalizeAppName,
  pauseReasonText,
  resolveSeason,
  SEASON_CHOICES,
  seasonForMonth,
  shouldReduceMotion,
  type PauseReason,
} from './types';

describe('shouldReduceMotion', () => {
  it('forces the value when set explicitly', () => {
    expect(shouldReduceMotion('on', false)).toBe(true);
    expect(shouldReduceMotion('off', true)).toBe(false);
  });

  it('follows the OS in system mode', () => {
    expect(shouldReduceMotion('system', true)).toBe(true);
    expect(shouldReduceMotion('system', false)).toBe(false);
  });
});

describe('pauseReasonText', () => {
  const reasons: PauseReason[] = [
    { kind: 'manual' },
    { kind: 'safeMode' },
    { kind: 'sessionLocked' },
    { kind: 'displayOff' },
    { kind: 'fullscreen', process: null },
    { kind: 'fullscreen', process: 'game.exe' },
    { kind: 'app', process: 'obs64.exe' },
    { kind: 'batterySaver' },
  ];

  it('maps every reason to an existing translation', () => {
    for (const reason of reasons) {
      const { key } = pauseReasonText(reason);
      expect(lookup(dictionaries.ru, key), key).toBeTypeOf('string');
      expect(lookup(dictionaries.en, key), key).toBeTypeOf('string');
    }
  });

  it('names the app when known', () => {
    expect(pauseReasonText({ kind: 'fullscreen', process: 'game.exe' })).toEqual({
      key: 'governor.reason.fullscreenApp',
      params: { app: 'game.exe' },
    });
  });
});

describe('normalizeAppName', () => {
  it('accepts executables and normalizes them', () => {
    expect(normalizeAppName('  Game.EXE ')).toBe('game.exe');
    expect(normalizeAppName('C:\\Games\\Game.exe')).toBe('game.exe');
  });

  it('rejects non-executables and junk', () => {
    expect(normalizeAppName('game')).toBeNull();
    expect(normalizeAppName('.exe')).toBeNull();
    expect(normalizeAppName('ga*me.exe')).toBeNull();
    expect(normalizeAppName('')).toBeNull();
  });
});

describe('seasons', () => {
  it('match the Rust calendar mapping', () => {
    const months = Array.from({ length: 12 }, (_, i) => seasonForMonth(i + 1));
    expect(months).toEqual([
      'winter',
      'winter',
      'spring',
      'spring',
      'spring',
      'summer',
      'summer',
      'summer',
      'autumn',
      'autumn',
      'autumn',
      'winter',
    ]);
  });

  it('auto follows the calendar, manual is pinned', () => {
    expect(resolveSeason('auto', 11)).toBe('autumn');
    expect(resolveSeason('summer', 1)).toBe('summer');
  });

  it('every season choice has a translation', () => {
    for (const choice of SEASON_CHOICES) {
      expect(lookup(dictionaries.ru, `effects.seasons.${choice}`), choice).toBeTypeOf('string');
    }
  });
});

describe('cursors', () => {
  it('pixel sizes match Windows steps', () => {
    expect(cursorPixels(1)).toBe(32);
    expect(cursorPixels(2)).toBe(48);
    expect(cursorPixels(15)).toBe(256);
    expect(cursorPixels(0)).toBe(32);
  });

  it('every category and trail style has a translation', () => {
    for (const c of CURSOR_CATEGORIES) {
      expect(lookup(dictionaries.en, `cursors.categories.${c}`), c).toBeTypeOf('string');
    }
    for (const s of TRAIL_STYLES) {
      expect(lookup(dictionaries.ru, `cursors.trails.${s}`), s).toBeTypeOf('string');
    }
  });
});

describe('modules', () => {
  it('every quarantinable module has a name in both languages', () => {
    for (const m of ['overlay', 'dock', 'glass', 'discord']) {
      expect(lookup(dictionaries.ru, `startup.modules.${m}`), m).toBeTypeOf('string');
      expect(lookup(dictionaries.en, `startup.modules.${m}`), m).toBeTypeOf('string');
    }
  });
});

describe('formatCpu', () => {
  it('formats per locale with one decimal', () => {
    expect(formatCpu(0.22, 'en')).toBe('0.2%');
    expect(formatCpu(0.22, 'ru')).toBe('0,2 %');
    expect(formatCpu(0, 'en')).toBe('0.0%');
    expect(formatCpu(0.01, 'en')).toBe('< 0.1%');
  });
});

describe('load levels', () => {
  it('match the Rust table', () => {
    expect(LOAD_LEVELS.map((l) => LOAD_LEVEL_INFO[l].fps)).toEqual([15, 24, 30, 45, 60]);
    expect(LOAD_LEVELS.map((l) => LOAD_LEVEL_INFO[l].density)).toEqual([25, 50, 75, 100, 100]);
  });
});
