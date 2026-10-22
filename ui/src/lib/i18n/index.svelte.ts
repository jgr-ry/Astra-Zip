import es from './es';
import en from './en';
import { translate, type MessageKey, type Params } from './translate';
import * as F from '../util/format';
import type { Language } from '../api/types';

export type { MessageKey, Params };
export type Locale = F.Locale;

const packs = { es, en } as const;

function systemLocale(): Locale {
  const langs = typeof navigator !== 'undefined' ? navigator.languages ?? [navigator.language] : [];
  for (const l of langs) {
    const base = l.toLowerCase().slice(0, 2);
    if (base === 'es' || base === 'ca' || base === 'gl' || base === 'eu') return 'es';
    if (base === 'en') return 'en';
  }
  return 'es';
}

class I18n {
  locale = $state<Locale>('es');

  setLanguage(lang: Language) {
    this.locale = lang === 'system' ? systemLocale() : lang;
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
