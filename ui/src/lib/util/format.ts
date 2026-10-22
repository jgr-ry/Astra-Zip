// Pure formatting helpers (no Svelte, no globals) — unit tested.

export type Locale = 'es' | 'en' | 'ca' | 'fr' | 'de' | 'it' | 'pt';

const INTL: Record<Locale, string> = { es: 'es-ES', en: 'en-US', ca: 'ca-ES', fr: 'fr-FR', de: 'de-DE', it: 'it-IT', pt: 'pt-PT' };
export const intlLocale = (l: Locale) => INTL[l] ?? 'en-US';
/** Locales that write decimals with a comma (CSV then uses ';'). */
export const decimalComma = (l: Locale) => l !== 'en';

const nfCache = new Map<string, Intl.NumberFormat>();
function nf(locale: Locale, opts: Intl.NumberFormatOptions): Intl.NumberFormat {
  const k = locale + JSON.stringify(opts);
  let f = nfCache.get(k);
  if (!f) {
    f = new Intl.NumberFormat(intlLocale(locale), opts);
    nfCache.set(k, f);
  }
  return f;
}

export function formatNumber(n: number, locale: Locale, maxDecimals = 0): string {
  // es-ES does not group 4-digit numbers by default ("1234"); force grouping like Finder does.
  return nf(locale, { maximumFractionDigits: maxDecimals, useGrouping: 'always' } as unknown as Intl.NumberFormatOptions).format(n);
}

const UNITS = ['KB', 'MB', 'GB', 'TB', 'PB'];

/** Finder-style sizes: decimal units (1 KB = 1000 bytes), "3,2 GB" in Spanish. */
export function formatSize(bytes: number | null | undefined, locale: Locale): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return '—';
  if (bytes < 1000) return `${formatNumber(bytes, locale)} bytes`;
  let v = bytes / 1000;
  let u = 0;
  while (v >= 999.95 && u < UNITS.length - 1) {
    v /= 1000;
    u++;
  }
  const decimals = u === 0 ? 0 : 1;
  return `${formatNumber(v, locale, decimals)} ${UNITS[u]}`;
}

export function formatSpeed(bytesPerSec: number, locale: Locale): string {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return '—';
  return `${formatSize(bytesPerSec, locale)}/s`;
}

/** Fraction of space saved: 1 - packed/size, clamped to [0, 1]. null when unknown. */
export function savings(size: number, packed: number | null | undefined): number | null {
  if (packed === null || packed === undefined || size <= 0) return null;
  const s = 1 - packed / size;
  return Math.min(1, Math.max(0, s));
}

/** packed/size as a fraction (the classic "ratio" column), null when unknown. */
export function ratio(size: number, packed: number | null | undefined): number | null {
  if (packed === null || packed === undefined) return null;
  if (size <= 0) return packed > 0 ? 1 : 0;
  return packed / size;
}

/** "41 %" (es) / "41%" (en). */
export function formatPercent(fraction: number | null, locale: Locale, decimals = 0): string {
  if (fraction === null || !Number.isFinite(fraction)) return '—';
  return nf(locale, { style: 'percent', maximumFractionDigits: decimals }).format(fraction);
}

/** "0,4 s", "12 s", "2 min 5 s", "1 h 3 min". */
export function formatDuration(ms: number, locale: Locale): string {
  if (!Number.isFinite(ms) || ms < 0) return '—';
  const s = ms / 1000;
  if (s < 10) return `${formatNumber(Math.max(0.1, Math.round(s * 10) / 10), locale, 1)} s`;
  if (s < 60) return `${Math.round(s)} s`;
  const totalSec = Math.round(s);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const sec = totalSec % 60;
  if (h > 0) return `${h} h ${m} min`;
  return sec ? `${m} min ${sec} s` : `${m} min`;
}

/** Remaining time in ms from progress, or null if it cannot be estimated yet. */
export function eta(bytesDone: number, bytesTotal: number, speed: number): number | null {
  if (speed <= 0 || bytesTotal <= 0 || bytesDone >= bytesTotal) return null;
  return ((bytesTotal - bytesDone) / speed) * 1000;
}

export interface DateLabels {
  today: string;
  yesterday: string;
}

function sameDay(a: Date, b: Date) {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/** Finder-like dates: "Hoy, 14:32", "Ayer, 9:05", "12 oct 2026, 14:32". `unixSec` in seconds. */
export function formatDate(
  unixSec: number | null | undefined,
  locale: Locale,
  labels: DateLabels,
  now: Date = new Date(),
): string {
  if (unixSec === null || unixSec === undefined || !Number.isFinite(unixSec)) return '—';
  const d = new Date(unixSec * 1000);
  const time = new Intl.DateTimeFormat(intlLocale(locale), { hour: 'numeric', minute: '2-digit' }).format(d);
  if (sameDay(d, now)) return `${labels.today}, ${time}`;
  const y = new Date(now);
  y.setDate(now.getDate() - 1);
  if (sameDay(d, y)) return `${labels.yesterday}, ${time}`;
  return `${shortDate(d, locale)}, ${time}`;
}

/** Compact "13 oct 2026" (Romance languages), "13. Okt. 2026" (de), "Oct 13, 2026" (en). */
export function shortDate(d: Date, locale: Locale): string {
  if (locale === 'en' || locale === 'de')
    return new Intl.DateTimeFormat(intlLocale(locale), { day: 'numeric', month: 'short', year: 'numeric' }).format(d);
  const month = new Intl.DateTimeFormat(intlLocale(locale), { month: 'short' })
    .format(d)
    .replace(/^(de |d[’'])/i, '')
    .replace(/\./g, '')
    .toLowerCase();
  return `${d.getDate()} ${month} ${d.getFullYear()}`;
}

export function formatDateLong(unixSec: number | null | undefined, locale: Locale): string {
  if (unixSec === null || unixSec === undefined) return '—';
  return new Intl.DateTimeFormat(intlLocale(locale), { dateStyle: 'long', timeStyle: 'short' }).format(
    new Date(unixSec * 1000),
  );
}

export function formatCrc(crc: number | null | undefined): string {
  if (crc === null || crc === undefined) return '—';
  return (crc >>> 0).toString(16).toUpperCase().padStart(8, '0');
}
