import type { GlyphName } from '../icons/glyphs';

export interface MenuItem {
  label: string;
  icon?: GlyphName;
  shortcut?: string;
  disabled?: boolean;
  /** tooltip, e.g. why the item is disabled */
  hint?: string;
  danger?: boolean;
  checked?: boolean;
  action?: () => void;
  submenu?: MenuEntry[];
}
export type MenuEntry = MenuItem | 'separator' | { heading: string };

export interface OpenMenu {
  x: number;
  y: number;
  items: MenuEntry[];
  /** element that opened the menu (focus returns to it) */
  anchor?: HTMLElement | null;
  /** align the menu's right edge to x */
  alignRight?: boolean;
  onClose?: () => void;
}

class MenuStore {
  current = $state<OpenMenu | null>(null);

  open(m: OpenMenu) {
    this.current = m;
  }

  /** Opens a dropdown below a button. */
  dropdown(button: HTMLElement, items: MenuEntry[], alignRight = false) {
    const r = button.getBoundingClientRect();
    this.open({ x: alignRight ? r.right : r.left, y: r.bottom + 4, items, anchor: button, alignRight });
  }

  close() {
    const m = this.current;
    this.current = null;
    m?.onClose?.();
    m?.anchor?.focus?.();
  }
}

export const menu = new MenuStore();

export function shortcut(keys: string): string {
  const mac = typeof navigator !== 'undefined' && /Mac/.test(navigator.platform);
  return mac
    ? keys.replace(/Ctrl\+/g, '⌘').replace(/Shift\+/g, '⇧').replace(/Alt\+/g, '⌥').replace(/Backspace/, '⌫').replace(/Delete/, '⌦').replace(/Enter/, '↩')
    : keys;
}
