import type { Format } from '../api/types';
import { extension } from './tree';

export type FileKind =
  | 'folder'
  | 'doc'
  | 'image'
  | 'video'
  | 'audio'
  | 'code'
  | 'text'
  | 'pdf'
  | 'archive'
  | 'exe'
  | 'font'
  | 'sheet'
  | 'slides';

const MAP: Record<string, FileKind> = {};
const add = (k: FileKind, exts: string) => exts.split(' ').forEach((e) => (MAP[e] = k));
add('image', 'png jpg jpeg gif webp bmp tif tiff heic heif svg ico avif raw cr2 nef dng psd');
add('video', 'mp4 mov m4v mkv avi webm wmv flv mpg mpeg 3gp');
add('audio', 'mp3 wav flac aac m4a ogg opus aiff aif wma mid midi');
add(
  'code',
  'js mjs cjs ts tsx jsx svelte vue rs go py rb java kt swift c h cpp hpp cc cs php sh bash zsh ps1 bat cmd lua sql html htm css scss less json yaml yml toml xml gradle dart r pl scala ex exs zig',
);
add('text', 'txt md markdown log ini cfg conf env csv tsv rtf nfo diz gitignore editorconfig lock');
add('pdf', 'pdf');
add('archive', 'zip zipx 7z rar tar gz tgz xz txz bz2 bz tbz tbz2 zst tzst tar.gz tar.xz tar.bz2 tar.zst tar.z tar.lz taz tlz z lz cab iso udf arj lzh lha uue uu xxe cbz cbr cb7 lz4 lzma dmg z001 001');
add('exe', 'exe msi app dll so dylib bin apk deb rpm appimage com');
add('font', 'ttf otf woff woff2 eot');
add('sheet', 'xls xlsx ods numbers');
add('slides', 'ppt pptx odp key');
add('doc', 'doc docx odt pages epub');

export function kindOfName(name: string, isDir = false): FileKind {
  if (isDir) return 'folder';
  const ext = extension(name);
  if (MAP[ext]) return MAP[ext];
  const lower = name.toLowerCase();
  if (['makefile', 'dockerfile', 'license', 'readme', 'changelog'].includes(lower)) return lower === 'license' || lower === 'readme' || lower === 'changelog' ? 'text' : 'code';
  if (/\.\d{3}$/.test(lower) || /\.part\d+\.rar$/.test(lower)) return 'archive';
  return 'doc';
}

/** Extensions that Quick Look should render as code (line numbers). */
export function isCodeName(name: string): boolean {
  return kindOfName(name) === 'code';
}

export const FORMAT_LABEL: Record<Format, string> = {
  zip: 'ZIP',
  sevenZ: '7Z',
  rar: 'RAR',
  tar: 'TAR',
  tarGz: 'TAR.GZ',
  tarXz: 'TAR.XZ',
  tarBz2: 'TAR.BZ2',
  tarZst: 'TAR.ZST',
  gz: 'GZ',
  xz: 'XZ',
  bz2: 'BZ2',
  zst: 'ZST',
  iso: 'ISO',
  cab: 'CAB',
  arj: 'ARJ',
  lzh: 'LZH',
  z: 'Z',
  lz: 'LZ',
  tarZ: 'TAR.Z',
  tarLz: 'TAR.LZ',
  uue: 'UUE',
};

export const FORMAT_EXT: Record<Format, string> = {
  zip: '.zip',
  sevenZ: '.7z',
  rar: '.rar',
  tar: '.tar',
  tarGz: '.tar.gz',
  tarXz: '.tar.xz',
  tarBz2: '.tar.bz2',
  tarZst: '.tar.zst',
  gz: '.gz',
  xz: '.xz',
  bz2: '.bz2',
  zst: '.zst',
  iso: '.iso',
  cab: '.cab',
  arj: '.arj',
  lzh: '.lzh',
  z: '.Z',
  lz: '.lz',
  tarZ: '.tar.Z',
  tarLz: '.tar.lz',
  uue: '.uue',
};

/** Accent-ish colour per format, for badges. */
export const FORMAT_TINT: Record<Format, string> = {
  zip: '#3b82f6',
  sevenZ: '#7c4dff',
  rar: '#c2410c',
  tar: '#64748b',
  tarGz: '#0f9d76',
  tarXz: '#0e7490',
  tarBz2: '#9333ea',
  tarZst: '#db2777',
  gz: '#0f9d76',
  xz: '#0e7490',
  bz2: '#9333ea',
  zst: '#db2777',
  iso: '#0284c7',
  cab: '#65a30d',
  arj: '#ea580c',
  lzh: '#ca8a04',
  z: '#0891b2',
  lz: '#c026d3',
  tarZ: '#0891b2',
  tarLz: '#c026d3',
  uue: '#64748b',
};

export function formatFromName(name: string): Format | null {
  const e = extension(name);
  switch (e) {
    case 'zip':
      return 'zip';
    case '7z':
      return 'sevenZ';
    case 'rar':
      return 'rar';
    case 'tar':
      return 'tar';
    case 'tar.gz':
    case 'tgz':
      return 'tarGz';
    case 'tar.xz':
    case 'txz':
      return 'tarXz';
    case 'tar.bz2':
    case 'tbz2':
      return 'tarBz2';
    case 'tar.zst':
      return 'tarZst';
    case 'gz':
      return 'gz';
    case 'xz':
      return 'xz';
    case 'bz2':
      return 'bz2';
    case 'zst':
      return 'zst';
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
      return 'z';
    case 'lz':
      return 'lz';
    case 'tar.z':
    case 'taz':
      return 'tarZ';
    case 'tar.lz':
    case 'tlz':
      return 'tarLz';
    case 'uue':
    case 'uu':
    case 'xxe':
      return 'uue';
    case 'zipx':
    case 'jar':
    case 'apk':
    case 'cbz':
      return 'zip';
    case 'cbr':
      return 'rar';
    case 'cb7':
      return 'sevenZ';
  }
  return null;
}

export const ARCHIVE_EXTENSIONS = [
  'zip', 'zipx', '7z', 'rar', 'tar', 'gz', 'tgz', 'xz', 'txz', 'bz2', 'bz', 'tbz', 'tbz2', 'zst', 'tzst', 'iso', 'img', 'udf', 'cab', 'arj', 'lzh', 'lha',
  'z', 'taz', 'lz', 'tlz', 'uue', 'uu', 'xxe', 'jar', 'apk', 'cbz', 'cbr', 'cb7', 'epub', '001',
];

export const isSingleFileFormat = (f: Format) => f === 'gz' || f === 'xz' || f === 'bz2' || f === 'zst' || f === 'z' || f === 'lz';

/** Photos, videos and already-compressed files that smartStore leaves uncompressed. */
export function isIncompressible(name: string): boolean {
  const k = kindOfName(name);
  if (k === 'archive' || k === 'video' || k === 'audio') return true;
  const e = extension(name);
  return ['jpg', 'jpeg', 'png', 'webp', 'heic', 'heif', 'avif', 'gif', 'docx', 'xlsx', 'pptx', 'woff2'].includes(e);
}
