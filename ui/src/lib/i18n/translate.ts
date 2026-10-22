// Pure translation helpers (unit tested). The reactive wrapper lives in index.svelte.ts.
import type { Messages } from './es';

export type Plural = { one: string; other: string };
type Leaf = string | Plural;

type Join<K, P> = K extends string ? (P extends string ? `${K}.${P}` : never) : never;

/** Every dotted key whose value is a string or a plural object. */
export type Keys<T> = {
  [K in keyof T & string]: T[K] extends Leaf ? K : Join<K, Keys<T[K]>>;
}[keyof T & string];

export type MessageKey = Keys<Messages>;
export type Params = Record<string, string | number>;

export function isPlural(v: unknown): v is Plural {
  return typeof v === 'object' && v !== null && 'one' in v && 'other' in v;
}

export function lookup(messages: unknown, key: string): Leaf | undefined {
  let cur: unknown = messages;
  for (const part of key.split('.')) {
    if (typeof cur !== 'object' || cur === null) return undefined;
    cur = (cur as Record<string, unknown>)[part];
  }
  return typeof cur === 'string' || isPlural(cur) ? cur : undefined;
}

export function interpolate(s: string, params?: Params): string {
  if (!params) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in params ? String(params[k]) : m));
}

export function translate(messages: unknown, fallback: unknown, key: string, params?: Params, formatCount?: (n: number) => string): string {
  const v = lookup(messages, key) ?? lookup(fallback, key);
  if (v === undefined) return key;
  if (isPlural(v)) {
    const n = Number(params?.count ?? 0);
    const tpl = n === 1 ? v.one : v.other;
    return interpolate(tpl, { ...params, count: formatCount ? formatCount(n) : n });
  }
  return interpolate(v, params);
}

/** Lists every leaf key ("a.b.c") of a messages object — used to check es/en parity. */
export function leafKeys(obj: unknown, prefix = ''): string[] {
  if (typeof obj !== 'object' || obj === null) return [];
  const out: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === 'string' || isPlural(v)) out.push(key);
    else out.push(...leafKeys(v, key));
  }
  return out.sort();
}

/** Placeholders used in a leaf, e.g. "{count} of {total}" → ["count", "total"]. */
export function placeholders(v: Leaf): string[] {
  const s = isPlural(v) ? v.one + ' ' + v.other : v;
  return [...new Set([...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]))].sort();
}
