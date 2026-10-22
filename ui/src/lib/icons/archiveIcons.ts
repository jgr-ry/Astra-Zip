// Archive document icons (same artwork as the Explorer file icons in assets/file-icons).
import { extension } from '../util/tree';

const big = import.meta.glob('./files/*.svg', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const small = import.meta.glob('./files/small/*.svg', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

export type ArchiveIconId = 'zip' | 'rar' | '7z' | 'tar' | 'gz' | 'xz' | 'bz2' | 'zst' | 'iso' | 'cab' | 'arj' | 'lzh' | 'z' | 'lz' | 'uue' | '001' | 'exe';

/** Which icon an archive file name gets; null when it is not an archive we draw. */
export function archiveIconId(name: string, opts: { sfx?: boolean } = {}): ArchiveIconId | null {
  const lower = name.toLowerCase();
  if (opts.sfx && lower.endsWith('.exe')) return 'exe';
  if (/\.(\d{3}|z\d{2}|part\d+\.rar)$/.test(lower)) return '001';
  const ext = extension(lower);
  switch (ext) {
    case 'zip':
    case 'zipx':
    case 'cbz':
      return 'zip';
    case 'rar':
    case 'cbr':
      return 'rar';
    case '7z':
    case 'cb7':
      return '7z';
    case 'iso':
    case 'udf':
      return 'iso';
    case 'cab':
      return 'cab';
    case 'arj':
      return 'arj';
    case 'lzh':
    case 'lha':
      return 'lzh';
    case 'z':
    case 'taz':
    case 'tar.z':
      return 'z';
    case 'lz':
    case 'tlz':
    case 'tar.lz':
      return 'lz';
    case 'uue':
    case 'uu':
    case 'xxe':
      return 'uue';
    case 'tar':
      return 'tar';
    case 'gz':
    case 'tgz':
    case 'tar.gz':
      return 'gz';
    case 'xz':
    case 'txz':
    case 'tar.xz':
      return 'xz';
    case 'bz2':
    case 'bz':
    case 'tbz':
    case 'tbz2':
    case 'tar.bz2':
      return 'bz2';
    case 'zst':
    case 'tzst':
    case 'tar.zst':
      return 'zst';
  }
  return null;
}

/** Same as archiveIconId but from a bare extension ("tar.gz", "zip", "exe"…). */
export function archiveIconIdFromExt(ext: string, opts: { sfx?: boolean } = {}): ArchiveIconId | null {
  return ext ? archiveIconId(`x.${ext}`, opts) : null;
}

export function archiveIconUrl(id: ArchiveIconId, size: number): string {
  const set = size < 28 ? small : big;
  const key = size < 28 ? `./files/small/${id}.svg` : `./files/${id}.svg`;
  return set[key] ?? big[`./files/${id}.svg`];
}
