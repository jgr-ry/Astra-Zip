// Renders the Explorer context-menu icons (crates/azshell/assets/*.png) from
// the app's own artwork: the logo and the interface's extract/compress glyphs
// on small coloured tiles, readable on light and dark menus.
// Run: node tools/icons/menu-icons.mjs (needs Playwright with Chromium).
import { chromium } from 'playwright';
import fs from 'fs';
import path from 'path';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const out = path.join(root, 'crates/azshell/assets');
const glyph = (d) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const extract = glyph('<path d="M10 3.5v9M6.5 9.2 10 12.7l3.5-3.5"/><path d="M4 12.5v1.8A2.2 2.2 0 0 0 6.2 16.5h7.6a2.2 2.2 0 0 0 2.2-2.2v-1.8"/>');
const compress = glyph('<path d="M10 12.7V3.7M6.5 7 10 3.5 13.5 7"/><path d="M4 12.5v1.8A2.2 2.2 0 0 0 6.2 16.5h7.6a2.2 2.2 0 0 0 2.2-2.2v-1.8"/>');
const tile = (svg, a, b) => `<div style="width:100%;height:100%;border-radius:24%;background:linear-gradient(180deg,${a},${b});display:grid;place-items:center">
  <img style="width:78%;height:78%" src="data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}"></div>`;
const logo = fs.readFileSync(path.join(root, 'ui/public/icon.svg'), 'utf8');
const icons = {
  app: `<img style="width:100%;height:100%" src="data:image/svg+xml;base64,${Buffer.from(logo).toString('base64')}">`,
  extract: tile(extract, '#4f9bff', '#1d6ff2'),
  add: tile(compress, '#9b7bff', '#6b46f0'),
};
const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const page = await browser.newPage({ viewport: { width: 64, height: 64 } });
for (const [name, html] of Object.entries(icons)) {
  for (const s of [16, 20, 24, 32]) {
    await page.setContent(`<html><body style="margin:0;background:transparent"><div style="width:${s}px;height:${s}px">${html}</div></body></html>`);
    await page.waitForTimeout(30);
    await page.screenshot({ path: path.join(out, `${name}-${s}.png`), omitBackground: true, clip: { x: 0, y: 0, width: s, height: s } });
  }
}
await browser.close();
