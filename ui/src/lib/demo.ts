// URL hash shortcuts to reach UI states without clicking (browser mock only), e.g. #demo=browser.
import { api } from './api';
import { MOCK_PATHS } from './api/mock';
import { archive } from './stores/archive.svelte';
import { ui } from './stores/ui.svelte';
import { settings } from './stores/settings.svelte';
import { jobs } from './stores/jobs.svelte';
import { updates } from './stores/updates.svelte';
import { extract, extractHere, openArchive, startCompress, handleStartup, scanCurrent, openNested, offerBatch, extractBatch, exportList } from './stores/actions';
import { moreMenu } from './components/browser/browserActions';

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
  'sfx',
  'scan-clean',
  'scan-threats',
  'scan-unavailable',
  'find',
  'nested',
  'batch',
  'batch-result',
  'settings-passwords',
  'export',
  'export-menu',
  'recents-select',
  'setup',
  'setup-look',
  'setup-integration',
  'setup-updates',
  'setup-done',
  'updates-available',
  'updates-downloading',
  'updates-uptodate',
  'updates-error',
  'updates-notconfigured',
  'whatsnew',
  'update-banner',
  'settings-language',
  'settings-updates',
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
  if (lang && ['es', 'en', 'ca', 'fr', 'de', 'it', 'pt'].includes(lang)) {
    settings.value = { ...settings.value, language: lang as typeof settings.value.language };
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
    case 'pending':
      return;
    case 'lowspace':
      await openDemo();
      ui.sheet = { type: 'extract', selection: [], whatSelection: false };
      return;
    case 'lowspace-ask':
      await openDemo();
      void extractHere([]);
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
          sfx: false,
          sfxStub: null,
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
    case 'sfx': {
      await startCompress([`${MOCK_PATHS.desktop}\\Instalador fotos`]);
      await wait(250);
      (document.querySelector('.sfx button[role=switch]') as HTMLElement | null)?.click();
      return;
    }
    case 'scan-clean':
    case 'scan-threats':
    case 'scan-unavailable':
      await openDemo();
      await scanCurrent();
      return;
    case 'find':
      ui.showTool('find');
      return;
    case 'nested': {
      await openDemo();
      archive.navigate('Herramientas');
      const n = archive.tree?.byPath.get('Herramientas/drivers.zip');
      if (n) await openNested(n);
      archive.navigate('red');
      selectByName('intel-wifi-23.60.exe');
      await wait(30);
      focusPane();
      return;
    }
    case 'batch':
      offerBatch(MOCK_PATHS.batch);
      return;
    case 'batch-result':
      await extractBatch(MOCK_PATHS.batch, null, true);
      return;
    case 'settings-passwords':
      ui.showSettings('passwords');
      return;
    case 'export-menu': {
      await openDemo();
      await wait(60);
      const btn = document.querySelector('button[aria-haspopup="menu"][aria-label]') as HTMLElement | null;
      if (btn) moreMenu(btn);
      return;
    }
    case 'export': {
      await openDemo();
      await exportList();
      await wait(50);
      const html = (globalThis as unknown as { __astraLastWritten?: string }).__astraLastWritten;
      if (html) {
        document.open();
        document.write(html);
        document.close();
      }
      return;
    }
    case 'recents-select': {
      await wait(80);
      const rows = [...document.querySelectorAll<HTMLElement>('.recents button.r')];
      rows[0]?.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }));
      rows[2]?.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }));
      rows[3]?.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }));
      return;
    }
    case 'setup':
    case 'setup-look':
    case 'setup-integration':
    case 'setup-updates':
    case 'setup-done':
      ui.setup = true;
      return;
    case 'updates-available':
    case 'updates-uptodate':
    case 'updates-error':
    case 'updates-notconfigured':
    case 'settings-updates':
      ui.showSettings('updates');
      if (demo !== 'settings-updates' && demo !== 'updates-notconfigured') await updates.check();
      return;
    case 'updates-downloading':
      ui.showSettings('updates');
      await updates.check();
      void updates.install();
      return;
    case 'whatsnew':
    case 'update-banner':
      return;
    case 'settings-language': {
      ui.showSettings('general');
      await wait(120);
      const btn = [...document.querySelectorAll<HTMLButtonElement>('button.select')][0];
      btn?.click();
      return;
    }
    case 'standalone':
      await handleStartup({ action: 'extractSmart', paths: [MOCK_PATHS.tar], standalone: true });
      return;
  }
}
