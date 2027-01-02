const symbols = {
  Overview:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
  Pipeline:'M3 3h7v6H3z M14 15h7v6h-7z M6 9v6q0 3 3 3h5 M14 5h7 M18 2l3 3-3 3',
  Sources:'M3 5a16 16 0 0 1 16 16 M3 11a10 10 0 0 1 10 10 M6 19a2 2 0 1 1-4 0 2 2 0 0 1 4 0',
  Editions:'M5 4h16v15q0 2-2 2H5q-3 0-3-3V8h3v10q0 3-2 2 M9 8h8 M9 12h8 M9 16h5',
  Models:'M12 2l9 5v10l-9 5-9-5V7z M3 7l9 5 9-5 M12 12v10',
  Administration:'M4 7h16 M4 12h16 M4 17h16 M9 5v4 M15 10v4 M8 15v4',
  Operations:'M2 4h20v6H2z M2 14h20v6H2z M6 7h1 M6 17h1',
  'SQL Editor':'M3 6c0-2 4-4 9-4s9 2 9 4-4 4-9 4-9-2-9-4z M3 6v6c0 2 4 4 9 4s9-2 9-4V6 M3 12v6c0 2 4 4 9 4s9-2 9-4v-6',
  'Terminal':'M3 4h18v16H3z M6 8l4 4-4 4 M13 16h5',
  Diagnostics:'M3 13h4l3-8 4 14 3-6h4 M3 3h18v18H3z',
  Assistant:'M4 4h16v13h-7l-5 4v-4H4z M8 9h8 M8 13h6',
  Chat:'M4 4h16v13h-7l-5 4v-4H4z M8 9h8 M8 13h6',
  refresh:'M20 10a8 8 0 0 0-14-4L3 9m0-6v6h6 M4 14a8 8 0 0 0 14 4l3-3m0 6v-6h-6',
  menu:'M4 4h16v16H4z M9 4v16 M5.5 8h1 M5.5 12h1',
  help:'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0 M9 9a3 3 0 1 1 5 2q-2 1-2 3M12 17h.01',
  search:'M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0 M16 16l6 6',
  arrow:'M5 12h14M13 6l6 6-6 6',
  clock:'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 6v6l4 2',
  chevron:'M7 10l5 5 5-5',
  check:'M5 12l5 5L20 7',
  sun:'M12 7a5 5 0 1 1 0 10 5 5 0 1 1 0-10M12 2v2 M12 20v2 M2 12h2 M20 12h2 M5 5l1.5 1.5 M17.5 17.5L19 19 M5 19l1.5-1.5 M17.5 6.5L19 5',
  moon:'M21 14a9 9 0 0 1-11-11 9 9 0 1 0 11 11Z',
  system:'M3 4h18v13H3z M8 21h8 M12 17v4',
  alert:'M12 3l10 18H2z M12 9v5 M12 17h.01',
  play:'M8 5l12 7-12 7Z',
  download:'M12 3v12 M7 10l5 5 5-5 M4 18v3h16v-3',
  server:'M3 4h18v7H3z M3 13h18v7H3z M7 7h.1 M7 17h.1',
  terminal:'M4 5l7 7-7 7M13 19h7',
  close:'M6 6l12 12 M18 6L6 18',
  external:'M13 4h7v7 M20 4l-9 9 M10 4H4v16h16v-6',
  filter:'M3 6h18 M6 12h12 M9 18h6',
  left:'M15 5l-7 7 7 7', right:'M9 5l7 7-7 7',
  sort:'M8 5v14 M5 8l3-3 3 3 M16 19V5 M13 16l3 3 3-3',
  up:'M12 19V5 M6 11l6-6 6 6', down:'M12 5v14 M6 13l6 6 6-6'
};
export const escapeHTML = value => String(value ?? '').replace(/[&<>"']/g, c => ({
  '&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;'
})[c]);
export function icon(name, size = 16) {
  const path = symbols[name] || symbols.Overview;
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.65"><path d="${path}"/></svg>`;
}
