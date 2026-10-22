import { describe, expect, it } from 'vitest';
import { archiveIconId, archiveIconIdFromExt, archiveIconUrl } from './archiveIcons';

describe('archive icons', () => {
  it('maps names to icon ids', () => {
    expect(archiveIconId('a.ZIP')).toBe('zip');
    expect(archiveIconId('a.tar.gz')).toBe('gz');
    expect(archiveIconId('a.tgz')).toBe('gz');
    expect(archiveIconId('a.tar.zst')).toBe('zst');
    expect(archiveIconId('a.tar')).toBe('tar');
    expect(archiveIconId('backup.7z.001')).toBe('001');
    expect(archiveIconId('x.part2.rar')).toBe('001');
    expect(archiveIconId('setup.exe')).toBeNull();
    expect(archiveIconId('setup.exe', { sfx: true })).toBe('exe');
    expect(archiveIconId('notes.txt')).toBeNull();
    expect(archiveIconIdFromExt('tar.xz')).toBe('xz');
    expect(archiveIconIdFromExt('')).toBeNull();
  });
  it('resolves an asset for every id and size', () => {
    for (const id of ['zip', 'rar', '7z', 'tar', 'gz', 'xz', 'bz2', 'zst', '001', 'exe'] as const) {
      expect(archiveIconUrl(id, 16)).toBeTruthy();
      expect(archiveIconUrl(id, 64)).toBeTruthy();
      expect(archiveIconUrl(id, 16)).not.toBe(archiveIconUrl(id, 64));
    }
  });
});
