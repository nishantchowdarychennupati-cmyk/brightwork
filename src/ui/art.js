'use strict';
// Original line-and-brass emblems, one ship's instrument per section.
const spin = (n, f) => Array.from({ length: n }, (_, i) => `<g transform="rotate(${i * 360 / n} 100 100)">${f}</g>`).join('');
const ring = (r, w, c = '#d9a441') => `<circle cx="100" cy="100" r="${r}" fill="none" stroke="${c}" stroke-width="${w}"/>`;
const ART = {
  // porthole
  overview: `<circle cx="100" cy="100" r="62" fill="url(#glass)"/><path d="M38 108c16-10 26 8 42 0s26-10 42 0 26 6 40-2a62 62 0 0 1-124 2z" fill="#0b3b42" opacity=".55"/>${ring(72, 20)}${ring(61, 2, '#5e3f0b')}${spin(8, '<circle cx="100" cy="28" r="4.5" fill="#6b4910"/>')}<path d="M66 82a40 40 0 0 1 26-22" stroke="#fff" stroke-width="6" stroke-linecap="round" fill="none" opacity=".6"/>`,
  // deck brush
  cleanup: `<path d="M150 22 104 96" stroke="#d9a441" stroke-width="12" stroke-linecap="round"/><path d="m66 92 62 38-10 17-62-38z" fill="url(#brass)"/><path d="m58 112 58 36-20 32-6-14-10 6-4-15-11 5-3-15-12 4-2-14-12 3z" fill="url(#glass)"/><path d="M30 182h140" stroke="#fff" stroke-width="4" stroke-linecap="round" opacity=".35"/>`,
  // bell
  protection: `<path d="M100 34c34 0 42 28 44 58 2 26 8 36 20 48H36c12-12 18-22 20-48 2-30 10-58 44-58z" fill="url(#brass)"/><rect x="32" y="138" width="136" height="12" rx="6" fill="#8c6118"/><circle cx="100" cy="163" r="12" fill="url(#glass)"/><circle cx="100" cy="27" r="10" fill="none" stroke="#d9a441" stroke-width="7"/><path d="M76 66c-5 12-6 26-7 40" stroke="#fff" stroke-width="6" stroke-linecap="round" fill="none" opacity=".5"/>`,
  // ship's wheel
  performance: `${spin(8, '<path d="M100 82V26" stroke="#d9a441" stroke-width="8" stroke-linecap="round"/><circle cx="100" cy="22" r="7" fill="#f4d58c"/>')}${ring(50, 13)}<circle cx="100" cy="100" r="20" fill="url(#glass)" stroke="#d9a441" stroke-width="7"/>`,
  // cargo crates
  apps: `<g stroke="#5e3f0b" stroke-width="3"><rect x="28" y="104" width="68" height="68" rx="6" fill="url(#brass)"/><rect x="104" y="104" width="68" height="68" rx="6" fill="url(#glass)"/><rect x="64" y="28" width="68" height="68" rx="6" fill="url(#brass)"/></g><path d="M36 138h52M112 138h52M72 62h52" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".5"/>`,
  // coiled rope
  clutter: `${ring(68, 13)}${ring(50, 13, '#b98225')}${ring(32, 13)}<circle cx="100" cy="100" r="17" fill="url(#glass)"/><path d="M166 112c8 26-2 48-20 62" stroke="#d9a441" stroke-width="13" stroke-linecap="round" fill="none"/>`,
  // compass
  space: `<circle cx="100" cy="100" r="66" fill="url(#glass)"/>${ring(72, 13)}${spin(12, '<path d="M100 44v8" stroke="#fff" stroke-width="3" opacity=".7"/>')}<g transform="rotate(35 100 100)"><path d="M100 48 113 100H87z" fill="url(#brass)"/><path d="M100 152 113 100H87z" fill="#0b2f35"/></g><circle cx="100" cy="100" r="6" fill="#fff"/>`,
  // sail
  cloud: `<path d="M96 24v124" stroke="#d9a441" stroke-width="8" stroke-linecap="round"/><path d="M106 32c40 22 56 60 58 96h-58z" fill="url(#glass)"/><path d="M86 52c-22 20-34 46-38 76h38z" fill="#f4d58c"/><path d="M30 144h140c-8 24-26 32-44 32H74c-20 0-36-10-44-32z" fill="url(#brass)"/>`,
};
function art(id, px) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" width="${px}" height="${px}" aria-hidden="true"><defs><linearGradient id="brass" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#ffe6a6"/><stop offset=".5" stop-color="#d9a441"/><stop offset="1" stop-color="#8c6118"/></linearGradient><linearGradient id="glass" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#d5f3ee"/><stop offset="1" stop-color="#4fa7a5"/></linearGradient></defs>${ART[id]}</svg>`;
  return document.importNode(new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement, true);
}
