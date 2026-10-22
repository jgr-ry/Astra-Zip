import { describe, expect, it } from 'vitest';
import { eta, formatCrc, formatDate, formatDuration, formatPercent, formatSize, formatSpeed, ratio, savings } from './format';

const labels = { today: 'Hoy', yesterday: 'Ayer' };

describe('formatSize', () => {
  it('uses bytes below 1 KB', () => {
    expect(formatSize(0, 'es')).toBe('0 bytes');
    expect(formatSize(999, 'en')).toBe('999 bytes');
  });
  it('uses decimal units like Finder, with locale decimals', () => {
    expect(formatSize(1000, 'en')).toBe('1 KB');
    expect(formatSize(1500, 'en')).toBe('2 KB'); // Finder: whole KB
    expect(formatSize(1_500_000, 'en')).toBe('1.5 MB');
    expect(formatSize(3_200_000_000, 'es')).toBe('3,2 GB');
    expect(formatSize(712_440_118, 'es')).toBe('712,4 MB');
  });
  it('rolls over instead of showing 1000 KB', () => {
    expect(formatSize(999_960, 'en')).toBe('1 MB');
  });
  it('groups thousands in Spanish too', () => {
    expect(formatSize(1_234_000_000_000_000_000, 'es')).toBe('1.234 PB');
  });
  it('handles unknown sizes', () => {
    expect(formatSize(null, 'es')).toBe('—');
    expect(formatSize(undefined, 'en')).toBe('—');
    expect(formatSize(Number.NaN, 'en')).toBe('—');
  });
});

describe('formatSpeed', () => {
  it('formats bytes per second', () => {
    expect(formatSpeed(254_000_000, 'es')).toBe('254 MB/s');
    expect(formatSpeed(0, 'es')).toBe('—');
  });
});

describe('ratio and savings', () => {
  it('computes packed/size', () => {
    expect(ratio(1000, 410)).toBeCloseTo(0.41);
    expect(ratio(1000, null)).toBeNull();
    expect(ratio(0, 0)).toBe(0);
    expect(ratio(0, 22)).toBe(1);
  });
  it('computes savings clamped to [0, 1]', () => {
    expect(savings(1000, 590)).toBeCloseTo(0.41);
    expect(savings(1000, 1200)).toBe(0);
    expect(savings(0, 10)).toBeNull();
    expect(savings(1000, null)).toBeNull();
  });
  it('formats percentages per locale', () => {
    expect(formatPercent(0.41, 'es').replace(/\u00a0/g, ' ')).toBe('41 %');
    expect(formatPercent(0.41, 'en')).toBe('41%');
    expect(formatPercent(null, 'en')).toBe('—');
  });
});

describe('formatDuration / eta', () => {
  it('formats short and long durations', () => {
    expect(formatDuration(1200, 'es')).toBe('1,2 s');
    expect(formatDuration(30, 'en')).toBe('0.1 s');
    expect(formatDuration(42_000, 'en')).toBe('42 s');
    expect(formatDuration(125_000, 'en')).toBe('2 min 5 s');
    expect(formatDuration(120_000, 'en')).toBe('2 min');
    expect(formatDuration(3_780_000, 'en')).toBe('1 h 3 min');
  });
  it('estimates remaining time', () => {
    expect(eta(50, 100, 10)).toBe(5000);
    expect(eta(100, 100, 10)).toBeNull();
    expect(eta(0, 100, 0)).toBeNull();
  });
});

describe('formatDate', () => {
  const now = new Date(2026, 9, 22, 12, 40);
  const at = (d: Date) => Math.floor(d.getTime() / 1000);
  it('says today / yesterday', () => {
    expect(formatDate(at(new Date(2026, 9, 22, 9, 5)), 'es', labels, now)).toMatch(/^Hoy, 9:05$/);
    expect(formatDate(at(new Date(2026, 9, 21, 23, 59)), 'es', labels, now)).toMatch(/^Ayer, 23:59$/);
  });
  it('uses a short date otherwise, without abbreviation dots', () => {
    const s = formatDate(at(new Date(2026, 9, 12, 14, 32)), 'es', labels, now);
    expect(s).toContain('12 oct 2026');
    expect(s).toContain('14:32');
    expect(s).not.toContain('.');
  });
  it('handles missing dates', () => {
    expect(formatDate(null, 'es', labels, now)).toBe('—');
  });
});

describe('formatCrc', () => {
  it('pads to 8 upper-case hex digits', () => {
    expect(formatCrc(0x1badb002)).toBe('1BADB002');
    expect(formatCrc(0xff)).toBe('000000FF');
    expect(formatCrc(-1)).toBe('FFFFFFFF');
    expect(formatCrc(null)).toBe('—');
  });
});

import { shortDate } from './format';
describe('shortDate in every locale', () => {
  const d = new Date(2026, 9, 13, 14, 32);
  it('is compact and keeps the year', () => {
    expect(shortDate(d, 'es')).toBe('13 oct 2026');
    expect(shortDate(d, 'ca')).toBe('13 oct 2026');
    expect(shortDate(d, 'fr')).toBe('13 oct 2026');
    expect(shortDate(d, 'it')).toBe('13 ott 2026');
    expect(shortDate(d, 'pt')).toBe('13 out 2026');
    expect(shortDate(d, 'de')).toBe('13. Okt. 2026');
    expect(shortDate(d, 'en')).toBe('Oct 13, 2026');
  });
});
