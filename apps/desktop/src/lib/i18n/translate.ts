import ru from './ru.json';
import en from './en.json';

export type Locale = 'ru' | 'en';
export const LOCALES: readonly Locale[] = ['ru', 'en'];
export const FALLBACK_LOCALE: Locale = 'ru';

export interface Dict {
  [key: string]: string | Dict;
}

export const dictionaries: Record<Locale, Dict> = { ru, en };

/** Resolves a dotted key like `nav.home`; returns undefined for missing keys or groups. */
export function lookup(dict: Dict, key: string): string | undefined {
  let node: string | Dict | undefined = dict;
  for (const part of key.split('.')) {
    if (typeof node !== 'object' || node === null) return undefined;
    node = node[part];
  }
  return typeof node === 'string' ? node : undefined;
}

/** Replaces `{name}` placeholders; unknown placeholders are left as is. */
export function format(template: string, params?: Record<string, string | number>): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

/** Translation with fallback: requested locale → Russian → the key itself. */
export function translate(
  locale: Locale,
  key: string,
  params?: Record<string, string | number>,
): string {
  const text =
    lookup(dictionaries[locale], key) ?? lookup(dictionaries[FALLBACK_LOCALE], key) ?? key;
  return format(text, params);
}

/** Flattens a dictionary into a sorted list of dotted keys (used by tests). */
export function flattenKeys(dict: Dict, prefix = ''): string[] {
  return Object.entries(dict)
    .flatMap(([k, v]) => (typeof v === 'string' ? [prefix + k] : flattenKeys(v, `${prefix}${k}.`)))
    .sort();
}
