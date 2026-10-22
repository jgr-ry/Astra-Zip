// Rubber-band selection, as in Windows Explorer: press on empty space (or on
// a row outside its name) and drag; everything the rectangle touches is
// selected. Ctrl toggles against the current selection, Shift adds to it.
// The view scrolls by itself when the pointer reaches its top or bottom edge.

import { archive } from '../../stores/archive.svelte';

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Options {
  /** The scrolling element; rectangle coordinates are in its content space. */
  scroller: HTMLElement;
  /** The paths under a rectangle (content coordinates). */
  hits: (r: Rect) => string[];
  /** Draws (or hides, with null) the rectangle. */
  show: (r: Rect | null) => void;
}

/** Below this distance a press is a click, not a drag. */
const THRESHOLD = 4;
const EDGE = 28;

/** True for a press the marquee should take (left button, not renaming). */
export function marqueeAllowed(e: PointerEvent): boolean {
  return e.button === 0 && !archive.renaming && e.pointerType !== 'touch';
}

/**
 * Starts tracking a press. Returns nothing; on release without movement it
 * leaves the click to the caller (`onclick`), unless it happened on empty
 * space, where it clears the selection like Explorer.
 */
export function startMarquee(e: PointerEvent, opts: Options, onEmpty: boolean) {
  const { scroller } = opts;
  const box = () => scroller.getBoundingClientRect();
  const toContent = (cx: number, cy: number) => {
    const b = box();
    return { x: cx - b.left + scroller.scrollLeft, y: cy - b.top + scroller.scrollTop };
  };
  const origin = toContent(e.clientX, e.clientY);
  const additive = e.shiftKey;
  const toggle = e.ctrlKey || e.metaKey;
  const base = new Set(archive.selection);
  let last = { cx: e.clientX, cy: e.clientY };
  let active = false;
  let raf = 0;

  const update = () => {
    const p = toContent(last.cx, last.cy);
    const r: Rect = { x: Math.min(origin.x, p.x), y: Math.min(origin.y, p.y), w: Math.abs(p.x - origin.x), h: Math.abs(p.y - origin.y) };
    opts.show(r);
    const hit = opts.hits(r);
    let next: Set<string>;
    if (toggle) {
      next = new Set(base);
      for (const h of hit) {
        if (base.has(h)) next.delete(h);
        else next.add(h);
      }
    } else if (additive) {
      next = new Set([...base, ...hit]);
    } else {
      next = new Set(hit);
    }
    archive.selection = next;
    if (hit.length) {
      archive.focusPath = hit[hit.length - 1];
      archive.anchor = hit[0];
    }
  };

  // Keeps scrolling while the pointer rests near an edge.
  const autoscroll = () => {
    raf = 0;
    if (!active) return;
    const b = box();
    let dy = 0;
    if (last.cy < b.top + EDGE) dy = -Math.ceil((b.top + EDGE - last.cy) / 3);
    else if (last.cy > b.bottom - EDGE) dy = Math.ceil((last.cy - (b.bottom - EDGE)) / 3);
    if (dy) {
      scroller.scrollTop += dy;
      update();
      raf = requestAnimationFrame(autoscroll);
    }
  };

  const move = (ev: PointerEvent) => {
    last = { cx: ev.clientX, cy: ev.clientY };
    if (!active) {
      if (Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < THRESHOLD) return;
      active = true;
      (scroller.closest('.browser-pane') as HTMLElement | null)?.focus({ preventScroll: true });
      // The click that follows this drag must not change the selection again.
      window.addEventListener('click', swallow, { capture: true, once: true });
    }
    update();
    if (!raf) raf = requestAnimationFrame(autoscroll);
  };
  const onScroll = () => {
    if (active) update();
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
    scroller.removeEventListener('scroll', onScroll);
    if (raf) cancelAnimationFrame(raf);
    if (active) {
      active = false;
      opts.show(null);
      // If the button was released outside the window no click follows: don't eat the next one.
      setTimeout(() => window.removeEventListener('click', swallow, { capture: true }), 0);
    } else if (onEmpty && !toggle && !additive) {
      archive.clearSelection();
    }
  };
  const swallow = (ev: MouseEvent) => {
    ev.stopPropagation();
    ev.preventDefault();
  };

  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
  scroller.addEventListener('scroll', onScroll);
}
