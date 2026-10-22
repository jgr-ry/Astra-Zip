// Context-menu and toolbar actions of the archive browser.
import { archive } from '../../stores/archive.svelte';
import { ui } from '../../stores/ui.svelte';
import { menu, shortcut, type MenuEntry } from '../../stores/menu.svelte';
import { toasts } from '../../stores/toasts.svelte';
import { t } from '../../i18n/index.svelte';
import {
  copyText,
  deletePaths,
  extractHere,
  extractToPicked,
  newFolder,
  openEntry,
  pickAndAdd,
  testCurrent,
} from '../../stores/actions';
import { uniqueName, type Node } from '../../util/tree';
import { api } from '../../api';
import { FORMAT_LABEL } from '../../util/filetypes';

export function readOnlyHint(): string | undefined {
  const a = archive.opened;
  if (!a || a.canEdit) return undefined;
  return t('browser.readOnly', { format: FORMAT_LABEL[a.info.format] });
}

export function activate(n: Node) {
  if (n.isDir) archive.navigate(n.path);
  else if (n.entry) void openEntry(n.entry.index);
}

export function openSelection() {
  const sel = archive.selectedNodes;
  if (sel.length === 1) activate(sel[0]);
  else sel.filter((n) => !n.isDir && n.entry).forEach((n) => void openEntry(n.entry!.index));
}

export function quickLook(n?: Node) {
  const target = n ?? archive.selectedNodes.find((x) => !x.isDir);
  if (target && !target.isDir) ui.quickLook = target.path;
}

export function startRename(n?: Node) {
  const target = n ?? archive.selectedNodes[0];
  if (!target || !archive.canEdit) return;
  archive.renaming = target.path;
}

export async function createFolder() {
  if (!archive.canEdit || !archive.current) return;
  const name = uniqueName(
    t('browser.newFolderName'),
    archive.current.children.map((c) => c.name),
  );
  await newFolder(name);
}

export function deleteSelection() {
  void deletePaths([...archive.selection]);
}

export function openExtractSheet() {
  const sel = [...archive.selection];
  ui.sheet = { type: 'extract', selection: sel, whatSelection: sel.length > 0 };
}

export function contextMenuFor(nodes: Node[], x: number, y: number) {
  const ro = readOnlyHint();
  const one = nodes.length === 1 ? nodes[0] : null;
  const paths = nodes.map((n) => n.path);
  const canEdit = archive.canEdit;
  const items: MenuEntry[] = nodes.length
    ? [
        { label: t('menu.open'), icon: 'open', shortcut: shortcut('Enter'), action: () => (one ? activate(one) : openSelection()) },
        {
          label: t('menu.quickLook'),
          icon: 'quicklook',
          shortcut: t('menu.spaceKey'),
          disabled: !nodes.some((n) => !n.isDir),
          action: () => quickLook(nodes.find((n) => !n.isDir)),
        },
        'separator',
        { label: t('menu.extractHere'), icon: 'extract', action: () => void extractHere(paths) },
        { label: t('menu.extractTo'), icon: 'reveal', action: () => void extractToPicked(paths) },
        'separator',
        { label: t('menu.rename'), icon: 'pencil', shortcut: 'F2', disabled: !canEdit || !one, hint: ro, action: () => startRename(one!) },
        { label: t('menu.delete'), icon: 'trash', shortcut: shortcut('Delete'), danger: true, disabled: !canEdit, hint: ro, action: () => void deletePaths(paths) },
        'separator',
        {
          label: t('menu.copyPath'),
          icon: 'link',
          action: async () => {
            if (await copyText(paths.join('\n'))) toasts.info(t('browser.copiedPath'));
          },
        },
        { label: t('menu.info'), icon: 'info', shortcut: shortcut('Ctrl+I'), action: () => (ui.inspector = true) },
      ]
    : [
        { label: t('menu.newFolder'), icon: 'folderPlus', disabled: !canEdit, hint: ro, action: () => void createFolder() },
        { label: t('menu.add'), icon: 'add', disabled: !canEdit, hint: ro, action: () => void pickAndAdd() },
        'separator',
        { label: t('menu.selectAll'), shortcut: shortcut('Ctrl+A'), action: () => archive.selectAll() },
        { label: t('menu.extractHere'), icon: 'extract', action: () => void extractHere([]) },
        'separator',
        { label: t('menu.info'), icon: 'info', action: () => (ui.inspector = true) },
      ];
  menu.open({ x, y, items });
}

export function moreMenu(button: HTMLElement) {
  const a = archive.opened;
  if (!a) return;
  const ro = readOnlyHint();
  menu.dropdown(
    button,
    [
      { label: t('browser.convert'), icon: 'convert', action: () => ui.showTool('convert') },
      {
        label: t('browser.repair'),
        icon: 'wrench',
        disabled: a.info.format !== 'zip',
        action: () => {
          ui.showTool('repair');
          queueMicrotask(() => window.dispatchEvent(new CustomEvent('astra:repair-path', { detail: a.info.path })));
        },
      },
      {
        label: t('browser.comment'),
        icon: 'comment',
        disabled: !a.canEdit || a.info.format !== 'zip',
        hint: ro,
        action: () => {
          ui.inspector = true;
          queueMicrotask(() => window.dispatchEvent(new CustomEvent('astra:edit-comment')));
        },
      },
      'separator',
      { label: t('browser.test'), icon: 'test', action: () => void testCurrent() },
      { label: t('browser.showInFolder'), icon: 'reveal', action: () => void api.revealPath(a.info.path) },
    ],
    true,
  );
}
