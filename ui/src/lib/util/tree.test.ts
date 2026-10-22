import { describe, expect, it } from 'vitest';
import type { Entry } from '../api/types';
import {
  basename,
  buildTree,
  compareNodes,
  dirname,
  extension,
  hostBasename,
  hostDirname,
  hostJoin,
  isValidName,
  minimalSelection,
  normalizePath,
  searchNodes,
  segments,
  stripArchiveExt,
  uniqueName,
} from './tree';

let idx = 0;
function f(path: string, size = 100, packed: number | null = 50, modified: number | null = 1000): Entry {
  return { index: idx++, path, isDir: false, size, packed, modified, crc32: 1, method: 'Deflate', encrypted: false, isSymlink: false };
}
function d(path: string, modified: number | null = 500): Entry {
  return { index: idx++, path, isDir: true, size: 0, packed: 0, modified, crc32: null, method: null, encrypted: false, isSymlink: false };
}

describe('path helpers', () => {
  it('normalises separators and slashes', () => {
    expect(normalizePath('/a//b\\c/')).toBe('a/b/c');
    expect(normalizePath('./a/./b')).toBe('a/b');
  });
  it('splits names', () => {
    expect(basename('a/b/c.txt')).toBe('c.txt');
    expect(dirname('a/b/c.txt')).toBe('a/b');
    expect(dirname('c.txt')).toBe('');
    expect(segments('a/b')).toEqual([
      { name: 'a', path: 'a' },
      { name: 'b', path: 'a/b' },
    ]);
    expect(segments('')).toEqual([]);
  });
  it('detects double extensions', () => {
    expect(extension('x.tar.gz')).toBe('tar.gz');
    expect(extension('Foto.JPG')).toBe('jpg');
    expect(extension('.env')).toBe('');
    expect(extension('Makefile')).toBe('');
  });
  it('handles host paths on Windows and Unix', () => {
    expect(hostDirname('C:\\Users\\Jose\\a.zip')).toBe('C:\\Users\\Jose');
    expect(hostDirname('C:\\a.zip')).toBe('C:\\');
    expect(hostDirname('/home/jose/a.zip')).toBe('/home/jose');
    expect(hostDirname('/a.zip')).toBe('/');
    expect(hostBasename('C:\\Users\\Jose\\Fotos\\')).toBe('Fotos');
    expect(hostJoin('C:\\Users', 'x.zip')).toBe('C:\\Users\\x.zip');
    expect(hostJoin('/home/jose/', 'x.zip')).toBe('/home/jose/x.zip');
  });
  it('strips archive extensions', () => {
    expect(stripArchiveExt('Fotos 2024.tar.gz')).toBe('Fotos 2024');
    expect(stripArchiveExt('a.7z')).toBe('a');
    expect(stripArchiveExt('notas.txt')).toBe('notas.txt');
  });
});

describe('buildTree', () => {
  it('synthesises folders that have no entry of their own', () => {
    const t = buildTree([f('a/b/c.txt'), f('a/d.txt'), f('e.txt')]);
    expect([...t.byPath.keys()].sort()).toEqual(['', 'a', 'a/b', 'a/b/c.txt', 'a/d.txt', 'e.txt']);
    const a = t.byPath.get('a')!;
    expect(a.isDir).toBe(true);
    expect(a.entry).toBeNull();
    expect(a.children.map((c) => c.name)).toEqual(['b', 'd.txt']);
    expect(t.byPath.get('a/b')!.parent).toBe(a);
  });

  it('attaches explicit folder entries, wherever they appear in the list', () => {
    const t = buildTree([f('x/y.txt'), d('x', 777)]);
    const x = t.byPath.get('x')!;
    expect(x.entry?.isDir).toBe(true);
    expect(x.children).toHaveLength(1);
  });

  it('aggregates sizes, packed sizes, counts and newest dates', () => {
    const t = buildTree([f('a/1', 100, 40, 10), f('a/b/2', 300, 100, 99), f('c', 5, 5, 1)]);
    const a = t.byPath.get('a')!;
    expect(a.size).toBe(400);
    expect(a.packed).toBe(140);
    expect(a.fileCount).toBe(2);
    expect(a.modified).toBe(99);
    expect(t.root.size).toBe(405);
    expect(t.root.fileCount).toBe(3);
  });

  it('propagates unknown packed sizes (solid / tar)', () => {
    const t = buildTree([f('a/1', 100, null), f('a/2', 100, 10)]);
    expect(t.byPath.get('a')!.packed).toBeNull();
  });

  it('marks folders that contain encrypted files', () => {
    const e = f('p/secret.txt');
    e.encrypted = true;
    const t = buildTree([e, f('q/open.txt')]);
    expect(t.byPath.get('p')!.encrypted).toBe(true);
    expect(t.byPath.get('q')!.encrypted).toBe(false);
  });

  it('ignores empty paths, normalises odd ones, keeps the last duplicate', () => {
    const t = buildTree([f('/lead/x'), f(''), f('dup', 1), f('dup', 2)]);
    expect(t.byPath.has('lead/x')).toBe(true);
    expect(t.byPath.get('dup')!.size).toBe(2);
    expect(t.root.children.filter((c) => c.name === 'dup')).toHaveLength(1);
  });

  it('hides dot files and __MACOSX unless asked', () => {
    const entries = [f('.DS_Store'), f('__MACOSX/._a'), f('a'), f('dir/.hidden')];
    expect([...buildTree(entries, { showHidden: false }).byPath.keys()].sort()).toEqual(['', 'a']);
    expect(buildTree(entries, { showHidden: true }).byPath.has('.DS_Store')).toBe(true);
  });

  it('sorts folders first, then names naturally', () => {
    const t = buildTree([f('img10.png'), f('img2.png'), f('zeta/x'), f('Alpha.txt')]);
    expect(t.root.children.map((c) => c.name)).toEqual(['zeta', 'Alpha.txt', 'img2.png', 'img10.png']);
  });

  it('handles a file whose path is also used as a folder', () => {
    const t = buildTree([f('a'), f('a/b')]);
    expect(t.byPath.get('a')!.isDir).toBe(true);
    expect(t.byPath.get('a/b')).toBeDefined();
  });
});

describe('compare & search', () => {
  const t = buildTree([f('big', 900, 100), f('small', 10, 9), f('docs/Informe Año.pdf', 50, 40)]);
  it('sorts by size descending with folders first', () => {
    const sorted = [...t.root.children].sort((a, b) => compareNodes(a, b, 'size', false));
    expect(sorted.map((n) => n.name)).toEqual(['docs', 'big', 'small']);
  });
  it('sorts by ratio', () => {
    const sorted = [...t.root.children].filter((n) => !n.isDir).sort((a, b) => compareNodes(a, b, 'ratio', true));
    expect(sorted[0].name).toBe('big');
  });
  it('searches accent- and case-insensitively, in folder or recursively', () => {
    expect(searchNodes(t.root, 'ano', false)).toHaveLength(0);
    expect(searchNodes(t.root, 'ano', true).map((n) => n.name)).toEqual(['Informe Año.pdf']);
    expect(searchNodes(t.root, '  ', true)).toBe(t.root.children);
  });
});

describe('selection & names', () => {
  it('collapses selections inside selected folders', () => {
    expect(minimalSelection(['a/b', 'a', 'c/d', 'c/de', 'a/b/c'])).toEqual(['a', 'c/d', 'c/de']);
  });
  it('finds a unique name', () => {
    expect(uniqueName('Carpeta nueva', ['x'])).toBe('Carpeta nueva');
    expect(uniqueName('Carpeta nueva', ['carpeta nueva', 'Carpeta nueva 2'])).toBe('Carpeta nueva 3');
  });
  it('validates names', () => {
    expect(isValidName('ok.txt')).toBe(true);
    expect(isValidName('  ')).toBe(false);
    expect(isValidName('..')).toBe(false);
    expect(isValidName('a/b')).toBe(false);
    expect(isValidName('what?')).toBe(false);
  });
});
