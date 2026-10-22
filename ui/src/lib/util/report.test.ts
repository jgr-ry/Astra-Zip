import { describe, expect, it } from 'vitest';
import type { ArchiveInfo, Entry } from '../api/types';
import { buildReport, csvField, escapeHtml, reportFormatFromPath, type ReportLabels } from './report';
import es from '../i18n/es';

const labels: ReportLabels = {
  title: 'Lista', generated: 'Generado el', name: 'Nombre', path: 'Ruta', size: 'Tamaño', packed: 'Comprimido',
  ratio: 'Ratio', modified: 'Modificado', method: 'Método', crc: 'CRC32', encrypted: 'Cifrado', yes: 'Sí', no: 'No',
  files: 'archivos', totals: 'Total', savings: 'de ahorro', format: 'Formato',
};
const info: ArchiveInfo = {
  format: 'zip', path: 'C:\\x\\a.zip', archiveSize: 900, files: 3, dirs: 1, unpacked: 3000, packed: 1200,
  encrypted: true, encryptedNames: false, solid: false, volumes: 1, comment: null, methods: ['Deflate'],
};
const e = (index: number, path: string, size: number, packed: number | null, extra: Partial<Entry> = {}): Entry => ({
  index, path, isDir: false, size, packed, modified: 1_760_000_000, crc32: 0xbeef, method: 'Deflate', encrypted: false, isSymlink: false, ...extra,
});
const entries: Entry[] = [
  { ...e(0, 'docs', 0, 0), isDir: true },
  e(1, 'docs/b; "quoted".txt', 1000, 400),
  e(2, 'a.txt', 1500, 600, { encrypted: true }),
  e(3, 'docs/<script>.html', 500, null, { method: null, crc32: null }),
];
const input = { info, archiveName: 'a.zip', entries, locale: 'es' as const, labels, now: 1_760_000_000 };

describe('report', () => {
  it('picks the format from the extension', () => {
    expect(reportFormatFromPath('x.CSV')).toBe('csv');
    expect(reportFormatFromPath('x.htm')).toBe('html');
    expect(reportFormatFromPath('x.txt')).toBe('txt');
    expect(reportFormatFromPath('x')).toBe('txt');
  });

  it('escapes CSV and HTML', () => {
    expect(csvField('a;b', ';')).toBe('"a;b"');
    expect(csvField('say "hi"', ',')).toBe('"say ""hi"""');
    expect(csvField('plain', ';')).toBe('plain');
    expect(escapeHtml('<a href="x">&</a>')).toBe('&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;');
  });

  it('builds a Spanish CSV with ; separator, BOM, sorted files only', () => {
    const csv = buildReport('csv', input);
    expect(csv.startsWith('\ufeff')).toBe(true);
    const lines = csv.slice(1).trim().split('\r\n');
    expect(lines).toHaveLength(4);
    expect(lines[0]).toBe('Nombre;Ruta;Tamaño;Comprimido;Ratio;Modificado;Método;CRC32;Cifrado');
    expect(lines[1].startsWith('a.txt;a.txt;1500;600;40;')).toBe(true);
    expect(lines[1].endsWith(';Sí')).toBe(true);
    expect(lines[2].startsWith('<script>.html;docs/<script>.html;500;;;')).toBe(true); // unknown packed / ratio
    expect(lines[3]).toContain('"b; ""quoted"".txt"');
  });

  it('uses , in English CSV', () => {
    const csv = buildReport('csv', { ...input, locale: 'en' });
    expect(csv.split('\r\n')[0]).toContain('Nombre,Ruta');
  });

  it('builds an aligned TXT with a header', () => {
    const txt = buildReport('txt', input);
    const lines = txt.split('\n');
    expect(lines[0]).toBe('Lista: a.zip');
    expect(lines[1]).toContain('ZIP · 3 archivos');
    expect(lines[1]).toContain('60');
    expect(txt).toContain('docs/b; "quoted".txt');
    const header = lines.findIndex((l) => l.startsWith('Ruta'));
    expect(lines[header + 1]).toMatch(/^─+/);
  });

  it('builds a self-contained, escaped HTML page', () => {
    const html = buildReport('html', input);
    expect(html.startsWith('<!doctype html>')).toBe(true);
    expect(html).toContain('<html lang="es">');
    expect(html).toContain('&lt;script&gt;.html');
    expect(html).not.toContain('<script>');
    expect(html).toContain('prefers-color-scheme:dark');
    expect((html.match(/<tr>/g) ?? []).length).toBe(1 + 3); // header row + 3 file rows
  });

  it('report labels exist in the i18n packs', () => {
    expect(es.export.title).toBeTruthy();
  });
});
