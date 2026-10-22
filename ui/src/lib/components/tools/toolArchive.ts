// Tools work on an archive picked from disk, or on the one open in the browser.
import { api, toAzError, type OpenedArchive } from '../../api';
import { archive } from '../../stores/archive.svelte';
import { ui } from '../../stores/ui.svelte';
import { hostBasename } from '../../util/tree';

/** Opens `path` for a tool (reusing the browser's handle when it is the same file). Returns a release callback. */
export async function openForTool(path: string): Promise<{ opened: OpenedArchive; release: () => void } | null> {
  const cur = archive.opened;
  if (cur && cur.info.path === path) return { opened: cur, release: () => {} };
  let opened: OpenedArchive | null = null;
  try {
    opened = await api.openArchive(path);
  } catch (e) {
    const err = toAzError(e);
    if (err.kind !== 'passwordRequired') throw err;
    const ok = await ui.askPassword(hostBasename(path), async (pw) => {
      opened = await api.openArchive(path, pw);
    });
    if (!ok || !opened) return null;
  }
  const o = opened as OpenedArchive;
  return { opened: o, release: () => void api.closeArchive(o.id).catch(() => {}) };
}
