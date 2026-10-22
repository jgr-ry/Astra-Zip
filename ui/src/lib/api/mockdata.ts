// Fake content for the browser mock. Deterministic so screenshots are stable.
import type { Entry, Format, RecentArchive, BenchResult } from './types';

export const HOME = 'C:\\Users\\JoseGR';
export const DESKTOP = `${HOME}\\Desktop`;
export const DOWNLOADS = `${HOME}\\Downloads`;
export const DOCUMENTS = `${HOME}\\Documents`;

export const DEMO_ARCHIVE = `${DOWNLOADS}\\Proyecto Aurora.zip`;
export const DEMO_RAR = `${DOCUMENTS}\\Copia de seguridad 2023.rar`;
export const DEMO_LOCKED = `${DOCUMENTS}\\Contratos firmados.7z`;
export const DEMO_CORRUPT = `${DOWNLOADS}\\descarga-incompleta.zip`;
export const DEMO_TAR = `${HOME}\\Proyectos\\astra-web-1.4.0.tar.zst`;
export const MOCK_PASSWORD = 'astra';

const NOW = Math.floor(new Date('2026-10-22T12:40:00').getTime() / 1000);
const DAY = 86400;

// deterministic pseudo random
function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 0x100000000;
  };
}

type Spec = [path: string, size: number, ratio: number, method?: string, encrypted?: boolean];

// sizes in bytes, ratio = packed/size
const AURORA: Spec[] = [
  ['LÉEME.md', 4_812, 0.38],
  ['LICENSE', 1_071, 0.55],
  ['presupuesto-2026.xlsx', 48_220, 0.92],
  ['Fotos/Viaje Lisboa/IMG_4021.jpg', 4_218_330, 0.985, 'Store'],
  ['Fotos/Viaje Lisboa/IMG_4022.jpg', 3_904_112, 0.986, 'Store'],
  ['Fotos/Viaje Lisboa/IMG_4027.jpg', 5_120_884, 0.984, 'Store'],
  ['Fotos/Viaje Lisboa/IMG_4031.heic', 2_611_009, 0.99, 'Store'],
  ['Fotos/Viaje Lisboa/Alfama al atardecer.jpg', 6_402_100, 0.983, 'Store'],
  ['Fotos/Viaje Lisboa/tranvía 28.mov', 182_440_221, 0.995, 'Store'],
  ['Fotos/Retratos/abuela-1974.tif', 28_400_112, 0.61],
  ['Fotos/Retratos/boda-ana-y-luis.jpg', 7_310_442, 0.982, 'Store'],
  ['Fotos/Retratos/logo-transparente.png', 184_330, 0.91],
  ['Fotos/capturas/pantalla-2026-10-01.png', 912_204, 0.88],
  ['Fotos/capturas/pantalla-2026-10-03.png', 1_204_998, 0.87],
  ['Documentos/Contrato alquiler.pdf', 1_884_201, 0.81],
  ['Documentos/Memoria anual 2025.docx', 2_310_442, 0.93],
  ['Documentos/Presentación inversores.pptx', 14_220_871, 0.9],
  ['Documentos/Facturas/2026-01.pdf', 220_118, 0.79],
  ['Documentos/Facturas/2026-02.pdf', 231_440, 0.79],
  ['Documentos/Facturas/2026-03.pdf', 198_004, 0.8],
  ['Documentos/Facturas/2026-04.pdf', 240_512, 0.78],
  ['Documentos/Facturas/resumen.csv', 18_441, 0.21],
  ['Documentos/notas reunión.txt', 6_204, 0.42],
  ['Documentos/Tipografías/Satoshi-Variable.ttf', 412_880, 0.64],
  ['Documentos/Tipografías/Satoshi-Italic.woff2', 98_104, 0.99, 'Store'],
  ['Código/astra-web/package.json', 1_942, 0.41],
  ['Código/astra-web/README.md', 3_388, 0.44],
  ['Código/astra-web/tsconfig.json', 702, 0.52],
  ['Código/astra-web/src/main.ts', 2_204, 0.39],
  ['Código/astra-web/src/App.svelte', 9_884, 0.27],
  ['Código/astra-web/src/lib/api.ts', 6_412, 0.31],
  ['Código/astra-web/src/lib/format.ts', 2_970, 0.34],
  ['Código/astra-web/src/lib/stores/session.ts', 3_418, 0.33],
  ['Código/astra-web/src/styles/app.css', 14_207, 0.22],
  ['Código/astra-web/public/favicon.svg', 1_208, 0.48],
  ['Código/astra-web/public/hero.webp', 340_221, 0.99, 'Store'],
  ['Código/motor/Cargo.toml', 1_120, 0.46],
  ['Código/motor/src/lib.rs', 18_204, 0.24],
  ['Código/motor/src/zip.rs', 41_880, 0.21],
  ['Código/motor/src/progress.rs', 7_402, 0.26],
  ['Código/scripts/deploy.sh', 1_804, 0.47],
  ['Código/scripts/backup.ps1', 2_602, 0.43],
  ['Música/Maqueta/01 Intro.flac', 28_402_884, 0.97],
  ['Música/Maqueta/02 Mareas.flac', 41_220_004, 0.97],
  ['Música/Maqueta/03 Órbita.mp3', 8_804_112, 0.99, 'Store'],
  ['Música/Maqueta/portada.jpg', 1_402_998, 0.985, 'Store'],
  ['Vídeos/demo-producto.mp4', 248_220_118, 0.996, 'Store'],
  ['Vídeos/subtítulos.srt', 12_884, 0.31],
  ['Privado/claves-wifi.txt', 1_204, 0.66, 'Deflate', true],
  ['Privado/pasaporte-escaneado.pdf', 2_400_118, 0.83, 'Deflate', true],
  ['Privado/banco/extracto-septiembre.pdf', 512_440, 0.8, 'Deflate', true],
  ['Privado/banco/extracto-octubre.pdf', 498_002, 0.8, 'Deflate', true],
  ['Herramientas/AstraSetup-1.4.0.exe', 38_402_118, 0.94],
  ['Herramientas/drivers.zip', 12_004_880, 0.998, 'Store'],
  ['Fotos/Retratos/sesión estudio.7z', 41_204_998, 0.97, 'Store'],
  ['Herramientas/config/.env.example', 640, 0.58],
  ['Herramientas/config/ajustes.ini', 2_210, 0.37],
  ['.DS_Store', 6_148, 0.12],
  ['__MACOSX/._LÉEME.md', 212, 0.9],
];

// Some folders get explicit entries; the rest are implicit (synthesised by the UI).
const EXPLICIT_DIRS = ['Fotos', 'Fotos/Viaje Lisboa', 'Documentos', 'Código', 'Privado'];

export function auroraEntries(): Entry[] {
  const r = rng(42);
  const out: Entry[] = [];
  let index = 0;
  for (const d of EXPLICIT_DIRS) {
    out.push({
      index: index++,
      path: d,
      isDir: true,
      size: 0,
      packed: 0,
      modified: NOW - Math.floor(r() * 40) * DAY,
      crc32: null,
      method: null,
      encrypted: false,
      isSymlink: false,
    });
  }
  for (const [path, size, ratio, method, encrypted] of AURORA) {
    const age = path.startsWith('Código') ? r() * 3 * DAY : r() * 120 * DAY;
    out.push({
      index: index++,
      path,
      isDir: false,
      size,
      packed: Math.round(size * ratio),
      modified: Math.floor(NOW - age - r() * 3600),
      crc32: Math.floor(r() * 0xffffffff),
      method: method ?? (ratio > 0.97 ? 'Store' : r() > 0.75 ? 'Zstandard' : 'Deflate'),
      encrypted: encrypted ?? false,
      isSymlink: false,
    });
  }
  // the README is today, a couple of files yesterday
  out.find((e) => e.path === 'LÉEME.md')!.modified = NOW - 1800;
  out.find((e) => e.path === 'Código/astra-web/src/App.svelte')!.modified = NOW - DAY - 4000;
  return out;
}

export function rarEntries(): Entry[] {
  const r = rng(7);
  const specs: [string, number][] = [
    ['Escritorio/lista de la compra.txt', 802],
    ['Escritorio/captura.png', 840_220],
    ['Documentos/IRPF 2022.pdf', 1_220_440],
    ['Documentos/cv-jose.docx', 88_202],
    ['Fotos/2023/verano/playa-01.jpg', 4_402_118],
    ['Fotos/2023/verano/playa-02.jpg', 4_118_902],
    ['Fotos/2023/navidad/cena.jpg', 3_920_004],
    ['Proyectos/web-restaurante/index.html', 12_202],
    ['Proyectos/web-restaurante/carta.pdf', 2_402_008],
  ];
  return specs.map(([path, size], index) => ({
    index,
    path,
    isDir: false,
    size,
    packed: Math.round(size * (path.endsWith('.jpg') || path.endsWith('.png') ? 0.97 : 0.4)),
    modified: NOW - Math.floor(r() * 500) * DAY,
    crc32: Math.floor(r() * 0xffffffff),
    method: 'RAR5',
    encrypted: false,
    isSymlink: false,
  }));
}

export function lockedEntries(): Entry[] {
  const specs: [string, number][] = [
    ['Contrato de servicios.pdf', 820_112],
    ['Anexo I - Tarifas.pdf', 140_220],
    ['Firmas/firma-cliente.png', 64_002],
    ['Firmas/firma-proveedor.png', 61_880],
  ];
  return specs.map(([path, size], index) => ({
    index,
    path,
    isDir: false,
    size,
    packed: Math.round(size * 0.82),
    modified: NOW - (index + 3) * DAY,
    crc32: 0x1badb002 + index,
    method: 'LZMA2',
    encrypted: true,
    isSymlink: false,
  }));
}

export const TEMP = `${HOME}\\AppData\\Local\\Temp\\astra-zip`;
export const DEMO_BATCH = [
  `${DOWNLOADS}\\fotos-boda.zip`,
  `${DOWNLOADS}\\facturas 2025.7z`,
  `${DOWNLOADS}\\plantillas.tar.gz`,
  `${DOWNLOADS}\\descarga-incompleta.zip`,
];

/** Contents of the nested drivers.zip (Proyecto Aurora › Herramientas › drivers.zip). */
export function nestedEntries(): Entry[] {
  const r = rng(5);
  const specs: [string, number, number][] = [
    ['LÉEME.txt', 2_204, 0.4],
    ['audio/realtek-hd-6.0.9.exe', 4_402_118, 0.97],
    ['audio/notas de la versión.txt', 6_118, 0.38],
    ['red/intel-wifi-23.60.exe', 5_120_220, 0.96],
    ['red/bluetooth-23.60.exe', 1_884_002, 0.95],
    ['gráfica/amd-adrenalin-24.10.zip', 812_440, 0.99],
  ];
  return specs.map(([path, size, ratio], index) => ({
    index,
    path,
    isDir: false,
    size,
    packed: Math.round(size * ratio),
    modified: NOW - Math.floor(r() * 60) * DAY,
    crc32: Math.floor(r() * 0xffffffff),
    method: ratio > 0.97 ? 'Store' : 'Deflate',
    encrypted: false,
    isSymlink: false,
  }));
}

export function tarEntries(): Entry[] {
  const r = rng(99);
  const specs: [string, number][] = [
    ['astra-web-1.4.0/package.json', 1_942],
    ['astra-web-1.4.0/README.md', 3_388],
    ['astra-web-1.4.0/dist/index.html', 1_204],
    ['astra-web-1.4.0/dist/assets/index-4f2a.js', 184_220],
    ['astra-web-1.4.0/dist/assets/index-9c1e.css', 22_418],
    ['astra-web-1.4.0/src/main.ts', 2_204],
  ];
  return specs.map(([path, size], index) => ({
    index,
    path,
    isDir: false,
    size,
    packed: null,
    modified: NOW - Math.floor(r() * 9) * DAY,
    crc32: null,
    method: null,
    encrypted: false,
    isSymlink: false,
  }));
}

export const RECENTS: RecentArchive[] = [
  { path: DEMO_ARCHIVE, openedAt: NOW - 600, size: 712_440_118, format: 'zip' },
  { path: DEMO_LOCKED, openedAt: NOW - DAY - 7200, size: 890_220, format: 'sevenZ' },
  { path: DEMO_RAR, openedAt: NOW - 3 * DAY, size: 15_940_002, format: 'rar' },
  { path: DEMO_TAR, openedAt: NOW - 9 * DAY, size: 61_220, format: 'tarZst' },
  { path: DEMO_CORRUPT, openedAt: NOW - 30 * DAY, size: 4_402_118, format: 'zip' },
];

export function formatOf(path: string): Format {
  const l = path.toLowerCase();
  if (l.endsWith('.tar.zst')) return 'tarZst';
  if (l.endsWith('.tar.gz') || l.endsWith('.tgz')) return 'tarGz';
  if (l.endsWith('.tar.xz')) return 'tarXz';
  if (l.endsWith('.tar.bz2')) return 'tarBz2';
  if (l.endsWith('.7z')) return 'sevenZ';
  if (l.endsWith('.rar')) return 'rar';
  if (l.endsWith('.tar')) return 'tar';
  if (l.endsWith('.gz')) return 'gz';
  if (l.endsWith('.xz')) return 'xz';
  if (l.endsWith('.bz2')) return 'bz2';
  if (l.endsWith('.zst')) return 'zst';
  return 'zip';
}

export const README_TEXT = `# Proyecto Aurora

Material del proyecto Aurora: fotos del viaje, documentos y el código de la web.

## Contenido

- **Fotos/** — viaje a Lisboa, retratos y capturas.
- **Documentos/** — contrato, memoria anual y facturas.
- **Código/** — la web (\`astra-web\`) y el motor de compresión.
- **Privado/** — cifrado con AES-256. Pide la contraseña a José.

## Cómo compilar la web

\`\`\`sh
cd Código/astra-web
npm install
npm run build
\`\`\`

Última revisión: 22 de octubre de 2026.
`;

export const CODE_TEXT = `import { invoke } from '@tauri-apps/api/core';
import type { Session } from './stores/session';

/** Opens a session and keeps it alive while the tab is visible. */
export async function connect(url: string, token: string): Promise<Session> {
  const started = performance.now();
  const session = await invoke<Session>('connect', { url, token });

  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void session.ping();
  });

  console.info(\`connected in \${Math.round(performance.now() - started)} ms\`);
  return session;
}

export function formatBytes(n: number): string {
  const units = ['B', 'KB', 'MB', 'GB'];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) {
    n /= 1000;
    i++;
  }
  return \`\${n.toFixed(i ? 1 : 0)} \${units[i]}\`;
}
`;

export const RUST_TEXT = `use std::io::{self, Read, Write};

/// Copies \`src\` into \`dst\` reporting progress every 256 KiB.
pub fn copy_with_progress<R: Read, W: Write>(
    mut src: R,
    mut dst: W,
    mut on_progress: impl FnMut(u64),
) -> io::Result<u64> {
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            return Ok(total);
        }
        dst.write_all(&buf[..n])?;
        total += n as u64;
        on_progress(total);
    }
}
`;

export const NOTES_TEXT = `Reunión 14/10 — Aurora

Asistentes: Ana, Luis, José

1. Fechas de lanzamiento: beta el 3 de noviembre.
2. Revisar el contrato de alquiler antes del viernes.
3. Pasar las facturas de abril a la gestoría.
4. Probar la versión nueva de Astra Zip en los portátiles de la oficina.

Pendiente: decidir proveedor de hosting.
`;

export const CSV_TEXT = `mes,importe,iva,estado
2026-01,1240.00,260.40,pagada
2026-02,1310.50,275.21,pagada
2026-03,1198.00,251.58,pagada
2026-04,1402.75,294.58,pendiente
`;

export function hexDump(seed: number, header: number[], length = 512): string {
  const r = rng(seed);
  const bytes = new Uint8Array(length);
  for (let i = 0; i < length; i++) bytes[i] = i < header.length ? header[i] : Math.floor(r() * 256);
  const lines: string[] = [];
  for (let off = 0; off < length; off += 16) {
    const chunk = Array.from(bytes.slice(off, off + 16));
    const hex = chunk.map((b) => b.toString(16).padStart(2, '0')).join(' ');
    const ascii = chunk.map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : '.')).join('');
    lines.push(`${off.toString(16).padStart(8, '0')}  ${hex.slice(0, 23)}  ${hex.slice(24)}  |${ascii}|`);
  }
  return lines.join('\n');
}

const svgUrl = (svg: string) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

/** A landscape "photo" painted in SVG. */
export function photoDataUrl(seed: number): string {
  const palettes = [
    ['#ffb36b', '#ff6f61', '#6a4c93', '#1b3a5c'],
    ['#9be7ff', '#4fb3ff', '#2a6f97', '#0b2545'],
    ['#ffe29a', '#ffa585', '#c06c84', '#355c7d'],
  ];
  const [a, b, c, d] = palettes[seed % palettes.length];
  return svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 800">
<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${a}"/><stop offset=".55" stop-color="${b}"/><stop offset="1" stop-color="${c}"/></linearGradient></defs>
<rect width="1200" height="800" fill="url(#s)"/>
<circle cx="${780 - seed * 90}" cy="390" r="120" fill="#fff6d8" opacity=".9"/>
<path d="M0 520 L160 430 L300 500 L470 380 L640 480 L820 400 L1000 470 L1200 410 V800 H0Z" fill="${c}" opacity=".85"/>
<path d="M0 600 L200 540 L420 610 L600 560 L840 630 L1040 570 L1200 610 V800 H0Z" fill="${d}"/>
<g fill="${d}" opacity=".9"><rect x="140" y="560" width="46" height="120"/><rect x="196" y="520" width="60" height="160"/><rect x="266" y="580" width="40" height="100"/><rect x="900" y="540" width="70" height="140"/><rect x="980" y="590" width="44" height="90"/></g>
<path d="M0 700 Q300 660 600 700 T1200 690 V800 H0Z" fill="#0d1b2a" opacity=".55"/>
</svg>`);
}

/** A logo with a transparent background, to show the checkerboard. */
export function logoDataUrl(): string {
  return svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 600">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff7a59"/><stop offset="1" stop-color="#d63a7a"/></linearGradient></defs>
<circle cx="300" cy="300" r="190" fill="none" stroke="url(#g)" stroke-width="44"/>
<path d="M300 170 C312 270 330 288 430 300 C330 312 312 330 300 430 C288 330 270 312 170 300 C270 288 288 270 300 170Z" fill="url(#g)"/>
</svg>`);
}

export function screenshotDataUrl(): string {
  return svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 800">
<rect width="1280" height="800" fill="#f4f5f7"/>
<rect width="250" height="800" fill="#e7e8ec"/>
<g fill="#c9ccd4"><rect x="24" y="70" width="160" height="14" rx="7"/><rect x="24" y="104" width="190" height="14" rx="7"/><rect x="24" y="138" width="140" height="14" rx="7"/></g>
<rect x="290" y="60" width="560" height="28" rx="8" fill="#1f2937"/>
<g fill="#ffffff" stroke="#e1e3e8"><rect x="290" y="120" width="300" height="200" rx="14"/><rect x="620" y="120" width="300" height="200" rx="14"/><rect x="950" y="120" width="300" height="200" rx="14"/></g>
<rect x="310" y="140" width="120" height="120" rx="12" fill="#6366f1"/>
<rect x="640" y="140" width="120" height="120" rx="12" fill="#22c55e"/>
<rect x="970" y="140" width="120" height="120" rx="12" fill="#f59e0b"/>
<rect x="290" y="360" width="960" height="380" rx="14" fill="#fff" stroke="#e1e3e8"/>
<polyline points="320,690 420,620 520,650 620,560 720,590 820,480 920,520 1020,430 1120,460 1220,400" fill="none" stroke="#6366f1" stroke-width="6"/>
</svg>`);
}

export const BENCH: BenchResult = {
  threads: 12,
  rows: [
    { codec: 'Zstandard', level: 'Rápido (3)', compressMBs: 1840, decompressMBs: 4120, ratio: 0.352 },
    { codec: 'Zstandard', level: 'Ultra (19)', compressMBs: 96, decompressMBs: 3880, ratio: 0.291 },
    { codec: 'Deflate', level: 'Normal (6)', compressMBs: 612, decompressMBs: 1460, ratio: 0.371 },
    { codec: 'LZMA2', level: 'Normal (5)', compressMBs: 74, decompressMBs: 410, ratio: 0.268 },
    { codec: 'LZMA2', level: 'Ultra (9)', compressMBs: 38, decompressMBs: 402, ratio: 0.257 },
    { codec: 'BZip2', level: 'Normal (9)', compressMBs: 118, decompressMBs: 240, ratio: 0.309 },
  ],
};
