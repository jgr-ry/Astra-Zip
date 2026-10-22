import { describe, expect, it } from 'vitest';
import { passwordStrength } from './password';
import { formatFromName, isIncompressible, kindOfName } from './filetypes';
import { commandName } from '../api/tauri';

describe('passwordStrength', () => {
  it('rates passwords', () => {
    expect(passwordStrength('')).toBe(0);
    expect(passwordStrength('123456')).toBe(1);
    expect(passwordStrength('aaaaaaaaaaaa')).toBeLessThanOrEqual(2);
    expect(passwordStrength('Lisboa-2026!tranvia')).toBe(4);
  });
});

describe('file types', () => {
  it('classifies names', () => {
    expect(kindOfName('a.JPG')).toBe('image');
    expect(kindOfName('x.tar.gz')).toBe('archive');
    expect(kindOfName('backup.z01')).toBe('doc');
    expect(kindOfName('backup.7z.001')).toBe('archive');
    expect(kindOfName('main.rs')).toBe('code');
    expect(kindOfName('Fotos', true)).toBe('folder');
    expect(kindOfName('README')).toBe('text');
  });
  it('maps formats', () => {
    expect(formatFromName('a.tgz')).toBe('tarGz');
    expect(formatFromName('a.7z')).toBe('sevenZ');
    expect(formatFromName('a.txt')).toBeNull();
  });
  it('knows incompressible media', () => {
    expect(isIncompressible('IMG.HEIC')).toBe(true);
    expect(isIncompressible('notes.txt')).toBe(false);
  });
});

describe('tauri command names', () => {
  it('converts camelCase to snake_case', () => {
    expect(commandName('openArchive')).toBe('open_archive');
    expect(commandName('answerConflict')).toBe('answer_conflict');
    expect(commandName('benchmark')).toBe('benchmark');
  });
});
