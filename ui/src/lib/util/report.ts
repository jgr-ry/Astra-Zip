// Builds the "Exportar lista" report (TXT / CSV / HTML) from archive entries. Pure, unit tested.
import type { ArchiveInfo, Entry } from '../api/types';
import { decimalComma, formatCrc, formatDateLong, formatPercent, formatSize, ratio, savings, type Locale } from './format';
import { FORMAT_LABEL } from './filetypes';

export type ReportFormat = 'txt' | 'csv' | 'html';

export interface ReportLabels {
  title: string;
  generated: string;
  name: string;
  path: string;
  size: string;
  packed: string;
  ratio: string;
  modified: string;
  method: string;
  crc: string;
  encrypted: string;
  yes: string;
  no: string;
  files: string;
  totals: string;
  savings: string;
  format: string;
}

export interface ReportInput {
  info: ArchiveInfo;
  archiveName: string;
  entries: Entry[];
  locale: Locale;
  labels: ReportLabels;
  /** generation time (unix seconds) */
  now: number;
}

export function reportFormatFromPath(path: string): ReportFormat {
  const l = path.toLowerCase();
  if (l.endsWith('.csv')) return 'csv';
  if (l.endsWith('.html') || l.endsWith('.htm')) return 'html';
  return 'txt';
}

function files(entries: Entry[]): Entry[] {
  return entries
    .filter((e) => !e.isDir)
    .slice()
    .sort((a, b) => a.path.localeCompare(b.path, undefined, { numeric: true, sensitivity: 'base' }));
}

function baseName(p: string) {
  const i = p.lastIndexOf('/');
  return i < 0 ? p : p.slice(i + 1);
}

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}

/** CSV field: quoted when needed; separator depends on locale (Excel in Spanish expects ';'). */
export function csvField(v: string | number, sep: string): string {
  const s = String(v);
  return /["\r\n]/.test(s) || s.includes(sep) ? `"${s.replace(/"/g, '""')}"` : s;
}

function isoDate(sec: number | null): string {
  if (sec === null) return '';
  const d = new Date(sec * 1000);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

export function buildReport(fmt: ReportFormat, input: ReportInput): string {
  switch (fmt) {
    case 'csv':
      return buildCsv(input);
    case 'html':
      return buildHtml(input);
    default:
      return buildTxt(input);
  }
}

function buildCsv({ entries, locale, labels }: ReportInput): string {
  const sep = decimalComma(locale) ? ';' : ',';
  const head = [labels.name, labels.path, labels.size, labels.packed, labels.ratio, labels.modified, labels.method, labels.crc, labels.encrypted];
  const rows = files(entries).map((e) => {
    const r = ratio(e.size, e.packed);
    return [
      baseName(e.path),
      e.path,
      e.size,
      e.packed ?? '',
      r === null ? '' : (Math.round(r * 1000) / 10).toString().replace('.', decimalComma(locale) ? ',' : '.'),
      isoDate(e.modified),
      e.method ?? '',
      e.crc32 === null ? '' : formatCrc(e.crc32),
      e.encrypted ? labels.yes : labels.no,
    ];
  });
  // BOM so Excel opens UTF-8 (accents) correctly
  return '﻿' + [head, ...rows].map((r) => r.map((v) => csvField(v, sep)).join(sep)).join('\r\n') + '\r\n';
}

function buildTxt({ info, archiveName, entries, locale, labels, now }: ReportInput): string {
  const list = files(entries);
  const cols = [labels.path, labels.size, labels.packed, labels.ratio, labels.modified, labels.method, labels.crc, labels.encrypted];
  const rows = list.map((e) => [
    e.path,
    formatSize(e.size, locale),
    formatSize(e.packed, locale),
    formatPercent(ratio(e.size, e.packed), locale),
    isoDate(e.modified),
    e.method ?? '—',
    formatCrc(e.crc32),
    e.encrypted ? labels.yes : '',
  ]);
  const right = new Set([1, 2, 3]);
  const widths = cols.map((c, i) => Math.max(c.length, ...rows.map((r) => r[i].length)));
  const line = (r: string[]) =>
    r
      .map((v, i) => (right.has(i) ? v.padStart(widths[i]) : v.padEnd(widths[i])))
      .join('  ')
      .trimEnd();
  const sv = savings(info.unpacked, info.packed);
  const header = [
    `${labels.title}: ${archiveName}`,
    `${labels.format}: ${FORMAT_LABEL[info.format]} · ${list.length} ${labels.files} · ${formatSize(info.unpacked, locale)} → ${formatSize(info.packed, locale)}${sv !== null ? ` (${formatPercent(sv, locale)} ${labels.savings})` : ''}`,
    `${labels.generated}: ${formatDateLong(now, locale)}`,
    '',
  ];
  const sepLine = widths.map((w) => '─'.repeat(w)).join('  ');
  return [...header, line(cols), sepLine, ...rows.map(line), ''].join('\n');
}

function buildHtml({ info, archiveName, entries, locale, labels, now }: ReportInput): string {
  const list = files(entries);
  const sv = savings(info.unpacked, info.packed);
  const rows = list
    .map((e) => {
      const r = ratio(e.size, e.packed);
      const slash = e.path.lastIndexOf('/');
      const dir = slash < 0 ? '' : e.path.slice(0, slash + 1);
      return `<tr>
<td class="n"><span class="dir">${escapeHtml(dir)}</span>${escapeHtml(baseName(e.path))}${e.encrypted ? ' <span class="lock" title="' + escapeHtml(labels.encrypted) + '">🔒</span>' : ''}</td>
<td class="r">${escapeHtml(formatSize(e.size, locale))}</td>
<td class="r">${escapeHtml(formatSize(e.packed, locale))}</td>
<td class="ratio">${r === null ? '—' : `<span class="bar"><i style="width:${Math.max(3, Math.min(100, r * 100)).toFixed(0)}%"></i></span>${escapeHtml(formatPercent(r, locale))}`}</td>
<td>${escapeHtml(formatDateLong(e.modified, locale))}</td>
<td>${escapeHtml(e.method ?? '—')}</td>
<td class="mono">${escapeHtml(formatCrc(e.crc32))}</td>
</tr>`;
    })
    .join('\n');
  return `<!doctype html>
<html lang="${locale}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>${escapeHtml(archiveName)} · ${escapeHtml(labels.title)}</title>
<style>
:root{--bg:#f5f5f7;--card:#fff;--text:rgba(0,0,0,.86);--text2:rgba(0,0,0,.55);--sep:rgba(0,0,0,.09);--zebra:rgba(0,0,0,.025);--accent:#5b45e0;--fill:rgba(0,0,0,.07)}
@media (prefers-color-scheme:dark){:root{--bg:#1c1c1e;--card:#2a2a2c;--text:rgba(255,255,255,.88);--text2:rgba(255,255,255,.55);--sep:rgba(255,255,255,.09);--zebra:rgba(255,255,255,.03);--accent:#8f7bff;--fill:rgba(255,255,255,.1)}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font:13px/1.45 "SF Pro Text","Inter Variable","Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;-webkit-font-smoothing:antialiased}
main{max-width:1100px;margin:0 auto;padding:40px 24px}
header{display:flex;align-items:center;gap:18px;margin-bottom:24px}
.badge{flex:none;display:grid;place-items:center;width:64px;height:64px;border-radius:16px;color:#fff;font-weight:750;font-size:14px;background:linear-gradient(160deg,#8a74ff,#4b33d6 60%,#2a1677);box-shadow:0 4px 14px rgba(75,51,214,.3)}
h1{margin:0;font-size:26px;letter-spacing:-.02em;font-weight:700}
.sub{color:var(--text2);margin-top:2px}
.stats{display:flex;gap:10px;flex-wrap:wrap;margin:0 0 20px}
.stat{background:var(--card);border-radius:12px;padding:12px 16px;box-shadow:0 0 0 .5px var(--sep)}
.stat b{display:block;font-size:18px;letter-spacing:-.01em}
.stat span{color:var(--text2);font-size:12px}
.card{background:var(--card);border-radius:12px;box-shadow:0 0 0 .5px var(--sep),0 4px 16px rgba(0,0,0,.04);overflow:hidden}
table{width:100%;border-collapse:collapse}
th{position:sticky;top:0;background:var(--card);text-align:left;font-weight:500;color:var(--text2);font-size:12px;padding:9px 12px;border-bottom:.5px solid var(--sep)}
td{padding:6px 12px;white-space:nowrap;color:var(--text2)}
tr:nth-child(even) td{background:var(--zebra)}
td.n{color:var(--text);white-space:normal;word-break:break-word}
.dir{color:var(--text2)}
.r{text-align:right;font-variant-numeric:tabular-nums}
th.r{text-align:right}
.mono{font-family:"SF Mono",ui-monospace,"Cascadia Code",Consolas,monospace;font-size:12px}
.ratio{font-variant-numeric:tabular-nums}
.bar{display:inline-block;vertical-align:middle;width:34px;height:4px;border-radius:2px;background:var(--fill);margin-right:6px;overflow:hidden}
.bar i{display:block;height:100%;background:var(--accent);border-radius:2px}
.lock{font-size:11px}
footer{margin-top:16px;color:var(--text2);font-size:12px;text-align:center}
@media print{body{background:#fff}.card{box-shadow:none}th{position:static}}
</style>
</head>
<body>
<main>
<header>
<div class="badge">${escapeHtml(FORMAT_LABEL[info.format])}</div>
<div><h1>${escapeHtml(archiveName)}</h1><div class="sub">${escapeHtml(labels.title)} · ${escapeHtml(labels.generated)} ${escapeHtml(formatDateLong(now, locale))}</div></div>
</header>
<div class="stats">
<div class="stat"><b>${list.length}</b><span>${escapeHtml(labels.files)}</span></div>
<div class="stat"><b>${escapeHtml(formatSize(info.unpacked, locale))}</b><span>${escapeHtml(labels.size)}</span></div>
<div class="stat"><b>${escapeHtml(formatSize(info.packed, locale))}</b><span>${escapeHtml(labels.packed)}</span></div>
${sv !== null ? `<div class="stat"><b>${escapeHtml(formatPercent(sv, locale))}</b><span>${escapeHtml(labels.savings)}</span></div>` : ''}
</div>
<div class="card"><table>
<thead><tr><th>${escapeHtml(labels.name)}</th><th class="r">${escapeHtml(labels.size)}</th><th class="r">${escapeHtml(labels.packed)}</th><th>${escapeHtml(labels.ratio)}</th><th>${escapeHtml(labels.modified)}</th><th>${escapeHtml(labels.method)}</th><th>${escapeHtml(labels.crc)}</th></tr></thead>
<tbody>
${rows}
</tbody>
</table></div>
<footer>Astra Zip</footer>
</main>
</body>
</html>
`;
}
