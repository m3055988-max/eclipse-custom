import { describe, expect, it } from 'vitest';
import { dictionaries, flattenKeys, format, lookup, translate, type Dict } from './translate';

describe('dictionaries', () => {
  it('ru and en have exactly the same keys', () => {
    expect(flattenKeys(dictionaries.en)).toEqual(flattenKeys(dictionaries.ru));
  });

  it('have no empty strings', () => {
    for (const dict of Object.values(dictionaries)) {
      for (const key of flattenKeys(dict)) {
        expect(lookup(dict, key)?.trim(), key).not.toBe('');
      }
    }
  });

  it('use the same placeholders in every locale', () => {
    const placeholders = (s: string | undefined) => (s?.match(/\{\w+\}/g) ?? []).sort();
    for (const key of flattenKeys(dictionaries.ru)) {
      expect(placeholders(lookup(dictionaries.en, key)), key).toEqual(
        placeholders(lookup(dictionaries.ru, key)),
      );
    }
  });
});

describe('lookup', () => {
  const dict: Dict = { a: { b: 'deep' }, top: 'value' };

  it('resolves nested and top-level keys', () => {
    expect(lookup(dict, 'a.b')).toBe('deep');
    expect(lookup(dict, 'top')).toBe('value');
  });

  it('returns undefined for groups, missing keys and paths through strings', () => {
    expect(lookup(dict, 'a')).toBeUndefined();
    expect(lookup(dict, 'missing')).toBeUndefined();
    expect(lookup(dict, 'top.x')).toBeUndefined();
  });
});

describe('format', () => {
  it('replaces known placeholders and keeps unknown ones', () => {
    expect(format('v{version} {other}', { version: '1.0' })).toBe('v1.0 {other}');
  });

  it('accepts numbers', () => {
    expect(format('{n} fps', { n: 30 })).toBe('30 fps');
  });
});

describe('translate', () => {
  it('translates into the requested locale', () => {
    expect(translate('ru', 'nav.home')).toBe('Главная');
    expect(translate('en', 'nav.home')).toBe('Home');
  });

  it('falls back to the key when it exists nowhere', () => {
    expect(translate('en', 'no.such.key')).toBe('no.such.key');
  });

  it('interpolates parameters', () => {
    expect(translate('en', 'modules.plannedIn', { version: '1.0' })).toBe(
      'Planned for version 1.0',
    );
  });
});
