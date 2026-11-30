import { translate, type Locale } from './translate';

let current = $state<Locale>('ru');

export const i18n = {
  get locale(): Locale {
    return current;
  },
  set locale(value: Locale) {
    current = value;
    document.documentElement.lang = value;
  },
};

/** Reactive translation: components re-render when the locale changes. */
export function t(key: string, params?: Record<string, string | number>): string {
  return translate(current, key, params);
}
