import es from './es';
import en from './en';
import ca from './ca';
import fr from './fr';
import de from './de';
import it from './it';
import pt from './pt';
import { translate, type MessageKey, type Params } from './translate';
import * as F from '../util/format';
import type { Language } from '../api/types';

export type { MessageKey, Params };
export type Locale = F.Locale;

export const packs = { es, en, ca, fr, de, it, pt } as const;
export const LOCALES = Object.keys(packs) as Locale[];

/** Native names, used when the engine's languages() isn't available yet. */
export const NATIVE_NAMES: Record<Locale, string> = {
  es: 'Español',
  en: 'English',
  ca: 'Català',
  fr: 'Français',
  de: 'Deutsch',
  it: 'Italiano',
  pt: 'Português',
};

export function isLocale(v: string): v is Locale {
  return (LOCALES as string[]).includes(v);
}

/** Maps a BCP-47 tag to one of our locales: ca-ES→ca, gl/eu→es, unknown→en. */
export function resolveLocale(tag: string | undefined | null): Locale {
  const base = (tag ?? '').toLowerCase().split(/[-_]/)[0];
  if (isLocale(base)) return base;
  if (base === 'gl' || base === 'eu' || base === 'an' || base === 'ast') return 'es';
  if (base === 'oc') return 'ca';
  if (base === 'gsw' || base === 'lb') return 'de';
  return 'en';
}

function browserLocale(): Locale {
  const langs = typeof navigator !== 'undefined' ? (navigator.languages ?? [navigator.language]) : [];
  for (const l of langs) {
    const r = resolveLocale(l);
    if (r !== 'en' || l.toLowerCase().startsWith('en')) return r;
  }
  return resolveLocale(langs[0]);
}

class I18n {
  locale = $state<Locale>('es');
  /** system language as resolved by the engine (languages().system) */
  system = $state<Locale>(browserLocale());

  setLanguage(lang: Language) {
    this.locale = lang === 'system' ? this.system : isLocale(lang) ? lang : this.system;
    if (typeof document !== 'undefined') document.documentElement.lang = this.locale;
  }

  t = (key: MessageKey, params?: Params): string =>
    translate(packs[this.locale], packs.es, key, params, (n) => F.formatNumber(n, this.locale));

  size = (b: number | null | undefined) => F.formatSize(b, this.locale);
  speed = (b: number) => F.formatSpeed(b, this.locale);
  percent = (f: number | null, d = 0) => F.formatPercent(f, this.locale, d);
  num = (n: number, d = 0) => F.formatNumber(n, this.locale, d);
  duration = (ms: number) => F.formatDuration(ms, this.locale);
  date = (s: number | null | undefined) =>
    F.formatDate(s, this.locale, { today: this.t('common.today'), yesterday: this.t('common.yesterday') });
  dateLong = (s: number | null | undefined) => F.formatDateLong(s, this.locale);
}

export const i18n = new I18n();
export const t = i18n.t;
