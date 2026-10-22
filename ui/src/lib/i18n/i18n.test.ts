import { describe, expect, it } from 'vitest';
import es from './es';
import en from './en';
import { leafKeys, lookup, placeholders, translate } from './translate';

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
