// Original line glyphs, 20×20 grid, drawn for 1.5px strokes with round caps.
// Each entry is SVG inner markup; `fill` elements use class "f".

export const GLYPHS = {
  back: '<path d="M12.5 4.5 7 10l5.5 5.5"/>',
  forward: '<path d="M7.5 4.5 13 10l-5.5 5.5"/>',
  up: '<path d="M5 12.5 10 7.5l5 5"/>',
  down: '<path d="M5 7.5 10 12.5l5-5"/>',
  chevronRight: '<path d="M8 5.5 12.5 10 8 14.5"/>',
  chevronDown: '<path d="M5.5 8 10 12.5 14.5 8"/>',
  chevronUpDown: '<path d="M7 8 10 5l3 3M7 12l3 3 3-3"/>',
  close: '<path d="M5.5 5.5l9 9M14.5 5.5l-9 9"/>',
  check: '<path d="M4.5 10.5 8.2 14 15.5 6"/>',
  plus: '<path d="M10 4.5v11M4.5 10h11"/>',
  minus: '<path d="M4.5 10h11"/>',
  search: '<circle cx="8.8" cy="8.8" r="5"/><path d="m12.5 12.5 3.6 3.6"/>',
  list: '<path d="M7.5 5.5h9M7.5 10h9M7.5 14.5h9"/><circle class="f" cx="4.1" cy="5.5" r=".9"/><circle class="f" cx="4.1" cy="10" r=".9"/><circle class="f" cx="4.1" cy="14.5" r=".9"/>',
  grid: '<rect x="3.5" y="3.5" width="5.5" height="5.5" rx="1.4"/><rect x="11" y="3.5" width="5.5" height="5.5" rx="1.4"/><rect x="3.5" y="11" width="5.5" height="5.5" rx="1.4"/><rect x="11" y="11" width="5.5" height="5.5" rx="1.4"/>',
  extract:
    '<path d="M10 3.5v9M6.5 9.2 10 12.7l3.5-3.5"/><path d="M4 12.5v1.8A2.2 2.2 0 0 0 6.2 16.5h7.6a2.2 2.2 0 0 0 2.2-2.2v-1.8"/>',
  compress:
    '<path d="M10 12.7V3.7M6.5 7 10 3.5 13.5 7"/><path d="M4 12.5v1.8A2.2 2.2 0 0 0 6.2 16.5h7.6a2.2 2.2 0 0 0 2.2-2.2v-1.8"/>',
  add: '<rect x="3.5" y="3.5" width="13" height="13" rx="3"/><path d="M10 7v6M7 10h6"/>',
  folderPlus:
    '<path d="M3 6.2A1.7 1.7 0 0 1 4.7 4.5h3l1.6 1.7h6a1.7 1.7 0 0 1 1.7 1.7v6.4a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 14.3Z"/><path d="M10 8.6v4.2M7.9 10.7h4.2"/>',
  trash:
    '<path d="M4 6h12M8 6V4.6c0-.6.4-1 1-1h2c.6 0 1 .4 1 1V6"/><path d="M5.5 6l.7 9.2c.1.8.7 1.3 1.5 1.3h4.6c.8 0 1.4-.5 1.5-1.3L14.5 6"/><path d="M8.5 9v4.5M11.5 9v4.5"/>',
  test: '<path d="M10 3.2 15.5 5.3v4.1c0 3.4-2.3 5.9-5.5 7.3-3.2-1.4-5.5-3.9-5.5-7.3V5.3Z"/><path d="m7.4 10.1 1.8 1.8 3.5-3.6"/>',
  info: '<circle cx="10" cy="10" r="6.8"/><path d="M10 9.2v4.3"/><circle class="f" cx="10" cy="6.6" r=".95"/>',
  more: '<circle class="f" cx="5" cy="10" r="1.3"/><circle class="f" cx="10" cy="10" r="1.3"/><circle class="f" cx="15" cy="10" r="1.3"/>',
  moreCircle:
    '<circle cx="10" cy="10" r="6.8"/><circle class="f" cx="7" cy="10" r=".95"/><circle class="f" cx="10" cy="10" r=".95"/><circle class="f" cx="13" cy="10" r=".95"/>',
  sidebar: '<rect x="3" y="4" width="14" height="12" rx="2.6"/><path d="M8 4v12"/>',
  inspector: '<rect x="3" y="4" width="14" height="12" rx="2.6"/><path d="M12 4v12"/>',
  lock: '<rect x="5" y="8.8" width="10" height="7.7" rx="2"/><path d="M7.2 8.8V6.9a2.8 2.8 0 0 1 5.6 0v1.9"/>',
  lockFill:
    '<path class="f" stroke="none" d="M7 8.3V6.9a3 3 0 0 1 6 0v1.4h.3A1.8 1.8 0 0 1 15.1 10v4.8a1.8 1.8 0 0 1-1.8 1.8H6.7a1.8 1.8 0 0 1-1.8-1.8V10a1.8 1.8 0 0 1 1.8-1.7Zm1.5 0h3V6.9a1.5 1.5 0 0 0-3 0Z"/>',
  unlock: '<rect x="5" y="8.8" width="10" height="7.7" rx="2"/><path d="M7.2 8.8V6.9a2.8 2.8 0 0 1 5.4-1"/>',
  eye: '<path d="M2.8 10s2.6-5 7.2-5 7.2 5 7.2 5-2.6 5-7.2 5-7.2-5-7.2-5Z"/><circle cx="10" cy="10" r="2.3"/>',
  eyeOff:
    '<path d="M4.4 6.3C3.3 7.6 2.8 10 2.8 10s2.6 5 7.2 5c1.3 0 2.4-.4 3.4-1M8 5.3c.6-.2 1.3-.3 2-.3 4.6 0 7.2 5 7.2 5s-.5 1-1.5 2.1"/><path d="M3.5 3.5l13 13"/><path d="M8.5 8.4a2.3 2.3 0 0 0 3.1 3.2"/>',
  home: '<path d="M3.8 9.2 10 4l6.2 5.2"/><path d="M5.5 8v7a1.5 1.5 0 0 0 1.5 1.5h6a1.5 1.5 0 0 0 1.5-1.5V8"/><path d="M8.5 16.5v-4h3v4"/>',
  clock: '<circle cx="10" cy="10" r="6.8"/><path d="M10 6.2V10l2.6 1.6"/>',
  gear: '<circle cx="10" cy="10" r="2.4"/><path d="M10 2.8v2M10 15.2v2M17.2 10h-2M4.8 10h-2M15.1 4.9l-1.4 1.4M6.3 13.7l-1.4 1.4M15.1 15.1l-1.4-1.4M6.3 6.3 4.9 4.9"/><circle cx="10" cy="10" r="5"/>',
  wrench:
    '<path d="M12.6 3.5a3.8 3.8 0 0 0-3.7 4.9l-5 5a1.7 1.7 0 0 0 2.4 2.4l5-5a3.8 3.8 0 0 0 4.9-3.7l-2.2 2.2-2-.4-.4-2 2.2-2.2c-.4-.1-.8-.2-1.2-.2Z"/>',
  convert: '<path d="M4 7.5h11l-3-3M16 12.5H5l3 3"/>',
  hash: '<path d="M8 3.8 6.6 16.2M13.4 3.8 12 16.2M4 7.6h12.4M3.6 12.4H16"/>',
  scissors:
    '<circle cx="5.8" cy="6" r="2.2"/><circle cx="5.8" cy="14" r="2.2"/><path d="M7.7 7.2 16 13.5M7.7 12.8 16 6.5"/>',
  gauge: '<path d="M3.6 13.8a6.8 6.8 0 1 1 12.8 0"/><path d="m10 11.3 3.2-4"/><circle cx="10" cy="11.6" r="1.3"/>',
  copy: '<rect x="7" y="7" width="9.5" height="9.5" rx="2.2"/><path d="M13 7V5.6a2 2 0 0 0-2-2H5.6a2 2 0 0 0-2 2V11a2 2 0 0 0 2 2H7"/>',
  reveal:
    '<path d="M3 6.2A1.7 1.7 0 0 1 4.7 4.5h3l1.6 1.7h6a1.7 1.7 0 0 1 1.7 1.7v6.4a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 14.3Z"/><path d="m9 9.3 2.6 1.6L9 12.5"/>',
  folder:
    '<path d="M3 6.2A1.7 1.7 0 0 1 4.7 4.5h3l1.6 1.7h6a1.7 1.7 0 0 1 1.7 1.7v6.4a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 14.3Z"/>',
  doc: '<path d="M5.5 3.5h6l3.5 3.5v8.3a1.6 1.6 0 0 1-1.6 1.6H5.5a1.6 1.6 0 0 1-1.6-1.6V5.1a1.6 1.6 0 0 1 1.6-1.6Z"/><path d="M11.2 3.6V7.2h3.6"/>',
  archive:
    '<rect x="3.5" y="4" width="13" height="3.6" rx="1.2"/><path d="M4.7 7.6v7.2a1.6 1.6 0 0 0 1.6 1.6h7.4a1.6 1.6 0 0 0 1.6-1.6V7.6"/><path d="M8.3 10.5h3.4"/>',
  pencil: '<path d="M12.8 4.3a1.7 1.7 0 0 1 2.4 2.4L7.4 14.5l-3.2.8.8-3.2Z"/><path d="m11.6 5.5 2.4 2.4"/>',
  comment: '<path d="M4 5.6A2 2 0 0 1 6 3.6h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H9.3L6 16.4v-2.8H6a2 2 0 0 1-2-2Z"/>',
  open: '<path d="M11 3.8h5.2V9M16 4l-6.6 6.6"/><path d="M14 12v2.4a1.6 1.6 0 0 1-1.6 1.6H5.6A1.6 1.6 0 0 1 4 14.4V7.6A1.6 1.6 0 0 1 5.6 6H8"/>',
  quicklook: '<circle cx="9" cy="9" r="5.3"/><path d="m13 13 3.5 3.5"/><path d="M6.5 9h5M9 6.5v5"/>',
  link: '<path d="M8.4 11.6a3 3 0 0 0 4.3 0l2.2-2.2a3 3 0 0 0-4.3-4.3l-.8.8"/><path d="M11.6 8.4a3 3 0 0 0-4.3 0L5.1 10.6a3 3 0 0 0 4.3 4.3l.8-.8"/>',
  warning:
    '<path d="M8.6 4.1a1.6 1.6 0 0 1 2.8 0l5.6 9.8a1.6 1.6 0 0 1-1.4 2.4H4.4A1.6 1.6 0 0 1 3 13.9Z"/><path d="M10 8v3.5"/><circle class="f" cx="10" cy="13.9" r=".95"/>',
  checkCircle: '<circle cx="10" cy="10" r="6.8"/><path d="m7.1 10.3 2 2 3.9-4.3"/>',
  xCircle: '<circle cx="10" cy="10" r="6.8"/><path d="m7.6 7.6 4.8 4.8M12.4 7.6l-4.8 4.8"/>',
  star: '<path d="M10 2.6c.4 4.4 1.3 5.4 5.6 5.8-4.3.4-5.2 1.4-5.6 5.8-.4-4.4-1.3-5.4-5.6-5.8 4.3-.4 5.2-1.4 5.6-5.8Z"/>',
  drop: '<path d="M10 3v8.5M6.5 8 10 11.5 13.5 8"/><path d="M3.5 12.5 5 16h10l1.5-3.5"/>',
  cpu: '<rect x="5" y="5" width="10" height="10" rx="2"/><rect x="8" y="8" width="4" height="4" rx=".8"/><path d="M8 2.8V5M12 2.8V5M8 15v2.2M12 15v2.2M2.8 8H5M2.8 12H5M15 8h2.2M15 12h2.2"/>',
  paint: '<circle cx="10" cy="10" r="6.8"/><circle class="f" cx="7.2" cy="8" r="1"/><circle class="f" cx="10.4" cy="6.5" r="1"/><circle class="f" cx="13" cy="9" r="1"/><path d="M9.5 16.8c-1-1.4.2-3 1.8-2.6"/>',
  globe: '<circle cx="10" cy="10" r="6.8"/><path d="M3.4 10h13.2M10 3.2c2 2 2.8 4.4 2.8 6.8s-.8 4.8-2.8 6.8c-2-2-2.8-4.4-2.8-6.8s.8-4.8 2.8-6.8Z"/>',
  windows: '<path d="M3.5 5.2 9 4.4v5.1H3.5ZM10.5 4.2l6-.8v6.1h-6ZM3.5 10.5H9v5.1l-5.5-.8ZM10.5 10.5h6v6.1l-6-.8Z"/>',
  sliders: '<path d="M4 6h7M15 6h1M4 14h1M9 14h7"/><circle cx="13" cy="6" r="1.9"/><circle cx="7" cy="14" r="1.9"/>',
  boxArrow:
    '<path d="M3.8 7.2 10 4l6.2 3.2v5.6L10 16l-6.2-3.2Z"/><path d="M3.8 7.2 10 10.4l6.2-3.2M10 10.4V16"/>',
  sun: '<circle cx="10" cy="10" r="3.2"/><path d="M10 3v1.6M10 15.4V17M17 10h-1.6M4.6 10H3M15 5l-1.1 1.1M6.1 13.9 5 15M15 15l-1.1-1.1M6.1 6.1 5 5"/>',
  copyDoc: '<rect x="6" y="3.5" width="9.5" height="11.5" rx="2"/><path d="M4.5 6.5v8.2a1.8 1.8 0 0 0 1.8 1.8h6.2"/>',
  arrowDownCircle: '<circle cx="10" cy="10" r="6.8"/><path d="M10 6.6v6.6M7.3 10.6 10 13.2l2.7-2.6"/>',
  shield: '<path d="M10 3.2 15.5 5.3v4.1c0 3.4-2.3 5.9-5.5 7.3-3.2-1.4-5.5-3.9-5.5-7.3V5.3Z"/><path d="M10 6.6v6.2M7 9.7h6"/>',
  findDoc: '<path d="M5.5 3.5h5.5l3.5 3.5v2.5"/><path d="M10.8 3.6V7.2h3.6"/><path d="M8 16.5H5.5a1.6 1.6 0 0 1-1.6-1.6V5.1a1.6 1.6 0 0 1 1.6-1.6"/><circle cx="12.6" cy="13" r="2.8"/><path d="m14.7 15.1 1.9 1.9"/>',
  export: '<path d="M5.5 3.5h6l3.5 3.5v8.3a1.6 1.6 0 0 1-1.6 1.6H5.5a1.6 1.6 0 0 1-1.6-1.6V5.1a1.6 1.6 0 0 1 1.6-1.6Z"/><path d="M7 10h6M7 13h4"/>',
  key: '<circle cx="7" cy="10" r="3.4"/><path d="M10.4 10h6.4M14.2 10v2.6M16.6 10v2"/>',
  pause: '<path d="M7.5 5.5v9M12.5 5.5v9"/>',
  stop: '<rect x="5.5" y="5.5" width="9" height="9" rx="2"/>',
} as const;

export type GlyphName = keyof typeof GLYPHS;
