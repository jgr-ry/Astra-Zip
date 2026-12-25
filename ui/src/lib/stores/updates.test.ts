import { describe, expect, it, vi } from 'vitest';

vi.mock('../api', () => ({ api: {} }));
vi.mock('./toasts.svelte', () => ({ toasts: {} }));
vi.mock('./ui.svelte', () => ({ ui: {} }));
vi.mock('../i18n/index.svelte', () => ({ t: (k: string) => k }));

const { holds, notesToItems, updateErrorCode } = await import('./updates.svelte');

describe('update helpers', () => {
  it('holds the restart while something would be lost', () => {
    const calm = { view: 'home' as const, modal: false, running: 0 };
    expect(holds(calm)).toBe(false);
    expect(holds({ ...calm, view: 'settings' })).toBe(false);
    expect(holds({ ...calm, modal: true })).toBe(true);
    expect(holds({ ...calm, running: 1 })).toBe(true);
    expect(holds({ ...calm, view: 'archive' as never })).toBe(true);
  });
  it('maps engine error strings and falls back to unknown', () => {
    expect(updateErrorCode('network')).toBe('network');
    expect(updateErrorCode('corrupt')).toBe('corrupt');
    expect(updateErrorCode({ kind: 'busy', message: '' })).toBe('busy');
    expect(updateErrorCode('weird')).toBe('unknown');
    expect(updateErrorCode(new Error('x'))).toBe('unknown');
  });
  it('turns release notes into a short list', () => {
    expect(notesToItems('- Uno\n- Dos\n\n* Tres\n1. Cuatro\n## Título')).toEqual(['Uno', 'Dos', 'Tres', 'Cuatro', 'Título']);
    expect(notesToItems(null)).toEqual([]);
    expect(notesToItems('a\nb\nc\nd\ne\nf\ng\nh')).toHaveLength(6);
  });
});
