// Brightwork's own drawings: one ship's instrument per page, and the porthole that shows the disk.

const NS = 'http://www.w3.org/2000/svg';
const spin = (n, f) => Array.from({ length: n }, (_, i) => `<g transform="rotate(${(i * 360) / n} 50 50)">${f}</g>`).join('');

// Drawn on a 100 by 100 grid. b: brass, d: dark brass, g: glass, w: light line
const EMBLEMS = {
  // porthole
  checkup: `<circle cx="50" cy="50" r="33" class="g"/><path d="M18 55c9-6 14 5 23 0s14-6 23 0 13 3 18-1a32 32 0 0 1-64 1z" class="s"/><circle cx="50" cy="50" r="37" class="bo" stroke-width="10"/>${spin(6, '<circle cx="50" cy="13" r="2.4" class="d"/>')}`,
  // deck brush
  cleanup: `<path d="M78 10 55 47" class="bo" stroke-width="7" stroke-linecap="round"/><path d="m33 44 36 22-6 10-36-22z" class="b"/><path d="m26 57 34 21-10 15-4-8-5 5-3-9-6 4-2-9-7 2-1-8-7 1z" class="g"/>`,
  // coiled rope
  files: `<g fill="none" class="bo" stroke-width="8"><circle cx="48" cy="48" r="36"/><circle cx="48" cy="48" r="24" class="do"/><circle cx="48" cy="48" r="12"/><path d="M83 54c5 14-1 26-11 36" stroke-linecap="round"/></g>`,
  // compass
  space: `<circle cx="50" cy="50" r="36" class="g"/><circle cx="50" cy="50" r="39" class="bo" stroke-width="7"/><g transform="rotate(32 50 50)"><path d="M50 21 58 50H42z" class="b"/><path d="M50 79 58 50H42z" class="s"/></g><circle cx="50" cy="50" r="3.4" fill="#fff"/>`,
  // cargo
  apps: `<rect x="9" y="52" width="39" height="38" rx="3" class="b"/><rect x="52" y="52" width="39" height="38" rx="3" class="g"/><rect x="30" y="10" width="39" height="38" rx="3" class="b"/><path d="M9 71h39M52 71h39M30 29h39" class="wo" stroke-width="3"/>`,
  // bell
  protection: `<path d="M50 17c19 0 23 15 24 31 1 13 4 19 11 25H15c7-6 10-12 11-25 1-16 5-31 24-31z" class="b"/><path d="M12 73h76" class="do" stroke-width="7" stroke-linecap="round"/><circle cx="50" cy="85" r="7" class="g"/><circle cx="50" cy="12" r="5" class="bo" stroke-width="4"/>`,
  // ship's wheel
  speed: `${spin(8, '<path d="M50 41V13" class="bo" stroke-width="5" stroke-linecap="round"/>')}<circle cx="50" cy="50" r="26" class="bo" stroke-width="8"/><circle cx="50" cy="50" r="10" class="g"/>`,
  // logbook
  history: `<path d="M20 12h54a6 6 0 0 1 6 6v64a6 6 0 0 1-6 6H20z" class="g"/><path d="M20 12h9v76h-9z" class="b"/><path d="M40 32h29M40 45h29M40 58h19" class="so" stroke-width="4" stroke-linecap="round"/><path d="M80 24v-6a6 6 0 0 0-6-6h-6zM80 76v6a6 6 0 0 1-6 6h-6z" class="b"/>`,
  // sextant
  settings: `<path d="M50 12 16 74a44 44 0 0 0 68 0z" fill="none" class="bo" stroke-width="7" stroke-linejoin="round"/><path d="M50 12 62 84" class="wo" stroke-width="5" stroke-linecap="round"/><circle cx="50" cy="12" r="6" class="b"/><circle cx="50" cy="52" r="9" class="g"/>`,
};

const parse = (s) => document.importNode(new DOMParser().parseFromString(s, 'image/svg+xml').documentElement, true);

export function emblem(id, px) {
  return parse(`<svg xmlns="${NS}" viewBox="0 0 100 100" width="${px}" height="${px}" class="emblem" aria-hidden="true">${EMBLEMS[id] || EMBLEMS.checkup}</svg>`);
}

// ---- the porthole
// The water stands as high as the disk is full. The pale band on top is what could go. Marks on the glass are read
// like the depth marks on a ship's bow.
const wave = (y, h, n) => {
  let d = `M-400 ${y}`;
  for (let i = 0; i < n; i++) d += `q50 ${-h} 100 0t100 0`;
  return `${d}V420H-400z`;
};

export function porthole() {
  const marks = [25, 50, 75].map((m) => `<g transform="translate(0 ${350 - m * 3})"><path d="M50 0h22" class="wo" stroke-width="3"/><text x="80" y="7">${m}</text></g>`).join('');
  const el = parse(`<svg xmlns="${NS}" viewBox="0 0 400 400" class="porthole" role="img">
    <defs><clipPath id="glass"><circle cx="200" cy="200" r="152"/></clipPath>
      <linearGradient id="ring" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#f8dc9c"/><stop offset=".45" stop-color="#d9a441"/><stop offset="1" stop-color="#855a14"/></linearGradient></defs>
    <circle cx="200" cy="200" r="156" class="air"/>
    <g clip-path="url(#glass)">
      <g class="sea"><path d="${wave(6, 13, 8)}" class="deep drift slow"/><path d="${wave(0, 10, 8)}" class="foam drift"/></g>
      <g class="keep"><path d="${wave(0, 7, 8)}" class="water drift"/></g>
      <g class="marks">${marks}</g>
      <path d="M92 132a128 128 0 0 1 62-58" class="wo" stroke-width="13" stroke-linecap="round" opacity=".32"/>
    </g>
    <circle cx="200" cy="200" r="172" fill="none" stroke="url(#ring)" stroke-width="38"/>
    <circle cx="200" cy="200" r="152" fill="none" class="rim" stroke-width="5"/><circle cx="200" cy="200" r="190" fill="none" class="rim" stroke-width="2"/>
    ${Array.from({ length: 8 }, (_, i) => `<g transform="rotate(${i * 45 + 22.5} 200 200)"><circle cx="200" cy="28" r="9" class="d"/><path d="M194 28h12" stroke="#f3cf82" stroke-width="2.5" stroke-linecap="round"/></g>`).join('')}
  </svg>`);
  return el;
}

/** used and spare are shares of the disk, from 0 to 1. */
export function setLevel(el, used, spare, words) {
  const y = (f) => 350 - Math.min(1, Math.max(0, f)) * 300;
  el.style.setProperty('--sea', `${y(used)}px`);
  // A band thinner than this could not be seen, so it is drawn a little larger than it is.
  el.style.setProperty('--keep', `${y(used - (spare > 0 ? Math.max(spare, 0.018) : 0))}px`);
  el.classList.toggle('band', spare > 0);
  el.setAttribute('aria-label', words);
}

// ---- small line drawings for buttons and states
const LINES = {
  ok: 'M3 8.5l3.2 3L13 4.5', warn: 'M8 2.5 14.5 13.5h-13zM8 6.6v3.2M8 11.6v.2', bad: 'M4 4l8 8M12 4l-8 8', unknown: 'M5.7 6a2.4 2.4 0 1 1 3.6 2.1c-.9.5-1.3.9-1.3 1.7M8 12.2v.2',
  itself: 'M13 8a5 5 0 1 1-1.6-3.7M13 2.6v2.8h-2.8', download: 'M8 2.5v7.2M4.9 7l3.1 3 3.1-3M3 13h10', rebuild: 'M9.3 6.7l-6 6M8 4.2l3.8 3.8M9.6 2.6l3.8 3.8-1.8 1.8-3.8-3.8z', never: 'M3.5 4.5h9M6.3 4.5V3h3.4v1.5M4.7 4.5l.6 8.5h5.4l.6-8.5',
  chevron: 'M6 3.5 10.5 8 6 12.5', search: 'M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zM10.3 10.3 13.5 13.5', close: 'M4 4l8 8M12 4l-8 8', up: 'M8 13V3.5M4 7.3l4-4 4 4', folder: 'M2 12.5v-9h4.2l1.4 1.6H14v7.4z', file: 'M4 2h5l3 3v9H4zM9 2v3h3',
  lock: 'M4.5 7.5h7v6h-7zM6 7.5V5.2a2 2 0 0 1 4 0v2.3', eye: 'M1.5 8S4 3.8 8 3.8 14.5 8 14.5 8 12 12.2 8 12.2 1.5 8 1.5 8zM8 9.8a1.8 1.8 0 1 0 0-3.6 1.8 1.8 0 0 0 0 3.6z',
};
export function line(id, px = 16) {
  return parse(`<svg xmlns="${NS}" viewBox="0 0 16 16" width="${px}" height="${px}" class="line" aria-hidden="true"><path d="${LINES[id]}" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>`);
}
