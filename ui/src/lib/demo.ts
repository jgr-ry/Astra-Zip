// URL hash shortcuts to reach UI states without clicking (browser mock only), e.g. #demo=browser.
import { api } from './api';
import { MOCK_PATHS } from './api/mock';
import { archive } from './stores/archive.svelte';
import { ui } from './stores/ui.svelte';
import { settings } from './stores/settings.svelte';
import { jobs } from './stores/jobs.svelte';
import { extract, openArchive, startCompress, handleStartup } from './stores/actions';

export const DEMO_STATES = [
  'home',
  'browser',
  'grid',
  'search',
  'inspector',
  'menu',
  'extract',
  'compress',
  'progress',
  'quicklook',
  'quicklook-code',
  'password',
  'password-wrong',
  'error',
  'settings',
  'settings-compression',
  'settings-integration',
  'settings-about',
  'repair',
  'convert',
  'test',
  'checksums',
  'split',
  'benchmark',
  'standalone',
  'readonly',
] as const;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function runDemo(hash: string) {
  if (!api.isMock) return;
  const params = new URLSearchParams(hash.replace(/^#/, ''));
  const theme = params.get('theme');
  if (theme === 'dark' || theme === 'light') {
    settings.forcedTheme = theme;
    settings.apply();
  }
  const lang = params.get('lang');
  if (lang === 'en' || lang === 'es') {
    settings.value = { ...settings.value, language: lang };
    settings.apply();
  }
  const accent = params.get('accent');
  if (accent) {
    settings.value = { ...settings.value, accent: accent as typeof settings.value.accent };
    settings.apply();
  }
  const demo = params.get('demo');
  if (!demo) return;
  ui.demo = demo;

  const openDemo = async (path = MOCK_PATHS.archive) => {
    await openArchive(path);
  };
  const selectByName = (...names: string[]) => {
    const paths = archive.items.filter((n) => names.includes(n.name)).map((n) => n.path);
    archive.selection = new Set(paths);
    archive.focusPath = paths[0] ?? null;
    archive.anchor = paths[0] ?? null;
  };
  const focusPane = () => (document.querySelector('.browser-pane') as HTMLElement | null)?.focus();

  switch (demo) {
    case 'home':
      return;
    case 'browser':
    case 'inspector':
    case 'menu':
    case 'extract': {
      await openDemo();
      archive.navigate('Fotos');
      archive.navigate('Fotos/Viaje Lisboa');
      archive.back();
      archive.back();
      archive.view = 'list';
      selectByName('Documentos', 'LÉEME.md');
      if (demo === 'browser') selectByName('LÉEME.md');
      await wait(30);
      focusPane();
      if (demo === 'inspector') {
        selectByName('LÉEME.md');
        ui.inspector = true;
      }
      if (demo === 'extract') ui.sheet = { type: 'extract', selection: [...archive.selection], whatSelection: true };
      if (demo === 'menu') {
        await wait(50);
        const row = document.querySelector('[data-path="LÉEME.md"]') as HTMLElement | null;
        const r = row?.getBoundingClientRect();
        row?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: (r?.left ?? 300) + 120, clientY: (r?.top ?? 200) + 12 }));
      }
      return;
    }
    case 'grid':
      await openDemo();
      archive.navigate('Fotos');
      archive.navigate('Fotos/Viaje Lisboa');
      archive.view = 'grid';
      selectByName('Alfama al atardecer.jpg');
      await wait(30);
      focusPane();
      return;
    case 'search':
      await openDemo();
      archive.scope = 'archive';
      archive.query = 'pdf';
      return;
    case 'readonly':
      await openDemo(MOCK_PATHS.rar);
      return;
    case 'compress':
      await startCompress([`${MOCK_PATHS.desktop}\\Fotos Lisboa`, `${MOCK_PATHS.desktop}\\presupuesto.xlsx`, `${MOCK_PATHS.desktop}\\notas.txt`]);
      await wait(200);
      if (params.get('pw') !== '0') {
        // show the password strength meter
        const pw = document.querySelector<HTMLInputElement>('#c-pw');
        if (pw) {
          pw.value = 'Lisboa-2026!tranvia';
          pw.dispatchEvent(new Event('input', { bubbles: true }));
          await wait(50);
          const pw2 = document.querySelector<HTMLInputElement>('#c-pw2');
          if (pw2) {
            pw2.value = 'Lisboa-2026!tranvia';
            pw2.dispatchEvent(new Event('input', { bubbles: true }));
          }
        }
      }
      return;
    case 'progress':
      await openDemo();
      void extract({ dest: MOCK_PATHS.downloads, createFolder: true, selection: ['LÉEME.md', 'Documentos', 'Fotos', 'Código'], flatten: false, overwrite: 'ask', openAfter: false });
      void api
        .createArchive({
          output: `${MOCK_PATHS.desktop}\\Fotos Lisboa.7z`,
          format: 'sevenZ',
          sources: [`${MOCK_PATHS.desktop}\\Fotos Lisboa`],
          level: 'maximum',
          zipMethod: 'deflate',
          password: null,
          encryptNames: false,
          solid: true,
          threads: 0,
          volumeSize: null,
          comment: '',
          exclude: [],
          smartStore: true,
          deleteSources: false,
          rootFolder: null,
          overwrite: false,
        })
        .then((id) => jobs.track(id, 'compress', 'Fotos Lisboa.7z').catch(() => {}));
      return;
    case 'quicklook':
    case 'quicklook-code': {
      await openDemo();
      if (demo === 'quicklook') {
        archive.navigate('Fotos');
        archive.navigate('Fotos/Retratos');
        selectByName('logo-transparente.png');
        ui.quickLook = 'Fotos/Retratos/logo-transparente.png';
      } else {
        archive.navigate('Código');
        archive.navigate('Código/astra-web');
        archive.navigate('Código/astra-web/src');
        archive.navigate('Código/astra-web/src/lib');
        selectByName('api.ts');
        ui.quickLook = 'Código/astra-web/src/lib/api.ts';
      }
      return;
    }
    case 'password':
    case 'password-wrong':
      void openArchive(MOCK_PATHS.locked);
      return;
    case 'error':
      await openArchive(MOCK_PATHS.corrupt);
      return;
    case 'settings':
      ui.showSettings('general');
      return;
    case 'settings-compression':
      ui.showSettings('compression');
      return;
    case 'settings-integration':
      ui.showSettings('integration');
      return;
    case 'settings-about':
      ui.showSettings('about');
      return;
    case 'repair':
      ui.showTool('repair');
      await wait(20);
      window.dispatchEvent(new CustomEvent('astra:repair-path', { detail: MOCK_PATHS.corrupt }));
      return;
    case 'convert':
      await openDemo();
      ui.showTool('convert');
      return;
    case 'test':
      ui.showTool('test');
      return;
    case 'checksums':
      ui.showTool('checksums');
      return;
    case 'split':
      ui.showTool('split');
      return;
    case 'benchmark':
      ui.showTool('benchmark');
      return;
    case 'standalone':
      await handleStartup({ action: 'extractSmart', paths: [MOCK_PATHS.tar], standalone: true });
      return;
  }
}
