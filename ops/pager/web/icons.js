const symbols = {
 Overview:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
 Pipeline:'M3 3h7v6H3z M14 15h7v6h-7z M6 9v6q0 3 3 3h5 M14 5h7 M18 2l3 3-3 3',
 Sources:'M3 5a16 16 0 0 1 16 16 M3 11a10 10 0 0 1 10 10 M6 19a2 2 0 1 1-4 0 2 2 0 0 1 4 0',
 Editions:'M5 4h16v15q0 2-2 2H5q-3 0-3-3V8h3v10q0 3-2 2 M9 8h8 M9 12h8 M9 16h5',
 Models:'M12 2l9 5v10l-9 5-9-5V7z M3 7l9 5 9-5 M12 12v10',
 Operations:'M2 4h20v6H2z M2 14h20v6H2z M6 7h1 M6 17h1',
 refresh:'M20 10a8 8 0 0 0-14-4L3 9m0-6v6h6 M4 14a8 8 0 0 0 14 4l3-3m0 6v-6h-6',
 menu:'M3 5h18M3 12h18M3 19h18',
 help:'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0 M9 9a3 3 0 1 1 5 2q-2 1-2 3M12 17h.01',
 search:'M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0 M16 16l6 6',
 arrow:'M5 12h14M13 6l6 6-6 6', clock:'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 6v6l4 2',
 terminal:'M4 5l7 7-7 7M13 19h7'
}
export function icon(name) {
 return `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"><path d="${symbols[name]}"/></svg>`
}
