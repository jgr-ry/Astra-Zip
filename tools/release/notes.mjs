// Writes the release notes of one version (Spanish and English) from the app's own "what's
// new" (locales/*.json), so they are written once. The headings are the ones the app looks
// for (release.rs).
//   node tools/release/notes.mjs 0.4.0 [NOTES.md]
import { readFileSync, writeFileSync } from 'node:fs';

const version = process.argv[2];
if (!version) throw new Error('usage: node notes.mjs <version> [file]');
const id = 'v' + version.replace(/[^0-9A-Za-z]/g, '_');
const list = (lang) => {
  const items = JSON.parse(readFileSync(new URL(`../../locales/${lang}.json`, import.meta.url), 'utf8')).whatsNew?.[id];
  if (!items?.length) {
    console.error(`Missing whatsNew.${id} in locales/${lang}.json`);
    process.exit(1);
  }
  return items.map((x) => `- ${x}`).join('\n');
};
const notes = `## Novedades\n\n${list('es')}\n\n## What's new\n\n${list('en')}\n\n---\n\nDescarga el archivo \`-setup.exe\`. / Download the \`-setup.exe\` file.\n`;
if (process.argv[3]) writeFileSync(process.argv[3], notes, 'utf8');
else process.stdout.write(notes);
