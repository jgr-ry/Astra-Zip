import { describe, expect, it } from 'vitest';
import es from './es';
import en from './en';
import ca from './ca';
import fr from './fr';
import de from './de';
import itPack from './it';
import pt from './pt';
import { leafKeys, lookup, placeholders, translate } from './translate';

const others = { en, ca, fr, de, it: itPack, pt };

describe('all seven packs', () => {
  for (const [code, pack] of Object.entries(others)) {
    it(`${code} has exactly the keys of es`, () => {
      const a = leafKeys(es);
      const b = leafKeys(pack);
      expect(b.filter((k) => !a.includes(k))).toEqual([]);
      expect(a.filter((k) => !b.includes(k))).toEqual([]);
    });
    it(`${code} uses the same placeholders as es`, () => {
      const bad = leafKeys(es).filter((k) => placeholders(lookup(es, k)!).join() !== placeholders(lookup(pack, k)!).join());
      expect(bad).toEqual([]);
    });
    it(`${code} has no empty strings and plural shapes match`, () => {
      const bad = leafKeys(es).filter((k) => {
        const v = lookup(pack, k)!;
        const ref = lookup(es, k)!;
        if (typeof ref === 'string') return typeof v !== 'string' || (v === '' && ref !== '');
        return typeof v === 'string' || !v.one || !v.other;
      });
      expect(bad).toEqual([]);
    });
  }
  it('translations are actually translated (most strings differ from Spanish)', () => {
    for (const [code, pack] of Object.entries({ ca, fr, de, it: itPack, pt })) {
      const keys = leafKeys(es);
      const same = keys.filter((k) => JSON.stringify(lookup(es, k)) === JSON.stringify(lookup(pack, k)));
      expect(same.length / keys.length, code).toBeLessThan(0.3);
    }
  });
});

describe('i18n packs', () => {
  it('es and en have exactly the same keys', () => {
    const a = leafKeys(es);
    const b = leafKeys(en);
    expect(b.filter((k) => !a.includes(k))).toEqual([]);
    expect(a.filter((k) => !b.includes(k))).toEqual([]);
    expect(a.length).toBeGreaterThan(300);
  });

  it('use the same placeholders in both languages', () => {
    const mismatched = leafKeys(es).filter((k) => {
      const pa = placeholders(lookup(es, k)!);
      const pb = placeholders(lookup(en, k)!);
      return pa.join() !== pb.join();
    });
    expect(mismatched).toEqual([]);
  });

  it('has no empty strings except deliberate ones', () => {
    const empty = leafKeys(es).filter((k) => lookup(es, k) === '' || lookup(en, k) === '');
    expect(empty).toEqual(['compress.strength.empty']);
  });
});

describe('translate', () => {
  it('interpolates and pluralises', () => {
    expect(translate(es, es, 'common.items', { count: 1 })).toBe('1 elemento');
    expect(translate(es, es, 'common.items', { count: 12 })).toBe('12 elementos');
    expect(translate(en, es, 'common.items', { count: 0 })).toBe('0 items');
    expect(translate(es, es, 'extract.title', { name: 'a.zip' })).toBe('Extraer «a.zip»');
  });
  it('formats the count when a formatter is given', () => {
    expect(translate(es, es, 'common.files', { count: 1234 }, (n) => (n === 1234 ? '1.234' : String(n)))).toBe('1.234 archivos');
  });
  it('falls back to Spanish, then to the key', () => {
    expect(translate({}, es, 'common.cancel')).toBe('Cancelar');
    expect(translate({}, {}, 'nope.missing')).toBe('nope.missing');
  });
  it('leaves unknown placeholders untouched', () => {
    expect(translate(es, es, 'progress.filesOf', { done: 1 })).toBe('1 de {total}');
  });
});

import { resolveLocale } from './index.svelte';
describe('resolveLocale', () => {
  it('maps system tags to supported locales', () => {
    expect(resolveLocale('ca-ES')).toBe('ca');
    expect(resolveLocale('es-MX')).toBe('es');
    expect(resolveLocale('gl-ES')).toBe('es');
    expect(resolveLocale('eu')).toBe('es');
    expect(resolveLocale('de-AT')).toBe('de');
    expect(resolveLocale('pt-BR')).toBe('pt');
    expect(resolveLocale('ja-JP')).toBe('en');
    expect(resolveLocale('')).toBe('en');
  });
});
