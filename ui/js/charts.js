import { h, size, tip, date, count } from './lib.js';

const NS = 'http://www.w3.org/2000/svg';
const s = (tag, at, ...kids) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(at)) e.setAttribute(k, v); e.append(...kids); return e; };

/** One bar made of named parts, with its legend. */
export function parts(list, total) {
  const bar = h('div', { class: 'parts' }, list.map((p) => tip(h('i', { css: { flex: `${p.size / total} 1 0`, background: p.color } }), () => [h('b', null, p.name), size(p.size)])));
  return h('div', null, bar, h('div', { class: 'legend' }, list.map((p) => h('span', null, h('i', { css: { background: p.color } }), `${p.name} ${size(p.size)}`))));
}

/** Round marks between two values: steps of 1, 2 or 5 times a power of ten. */
function marks(lo, hi) {
  const raw = (hi - lo) / 3, ten = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 5, 10].map((n) => n * ten).find((n) => n >= raw);
  const out = [];
  for (let v = Math.ceil(lo / step) * step; v <= hi; v += step) out.push(v);
  return out;
}

/** Free space by day. */
export function trend(days) {
  const box = h('div', { class: 'chart' }), H = 160, L = 58, B = 22, T = 8;
  const [x0, x1] = [days[0][0], days[days.length - 1][0]], ys = days.map((d) => d[1]);
  const [lo, hi] = [Math.min(...ys), Math.max(...ys)], pad = Math.max((hi - lo) * 0.2, 1e9), [y0, y1] = [Math.max(0, lo - pad), hi + pad];
  const day = (n) => new Date(n * 864e5).toLocaleDateString('en', { day: 'numeric', month: 'short' });
  let W, cross, dot;
  const X = (d) => L + ((d - x0) / Math.max(1, x1 - x0)) * (W - L - 8), Y = (v) => T + (1 - (v - y0) / (y1 - y0)) * (H - B - T);
  const seen = (on) => { for (const e of [cross, dot]) if (e) e.setAttribute('visibility', on ? 'visible' : 'hidden'); };
  const draw = () => {
    W = box.clientWidth;
    if (!W) return;
    const d = days.map((p, i) => `${i ? 'L' : 'M'}${X(p[0]).toFixed(1)} ${Y(p[1]).toFixed(1)}`).join('');
    cross = s('line', { class: 'cross', y1: T, y2: H - B });
    dot = s('circle', { r: 5 });
    seen(false);
    box.replaceChildren(s('svg', { viewBox: `0 0 ${W} ${H}`, width: W, height: H, role: 'img', 'aria-label': `Free space from ${day(x0)} to ${day(x1)}, now ${size(ys[ys.length - 1])}` },
      ...marks(y0, y1).flatMap((v) => [s('line', { class: 'grid', x1: L, x2: W - 8, y1: Y(v), y2: Y(v) }), s('text', { x: L - 8, y: Y(v) + 4, 'text-anchor': 'end' }, size(v).replace('.0 ', ' '))]),
      s('path', { class: 'under', d: `${d}L${X(x1)} ${H - B}L${X(x0)} ${H - B}Z` }), s('path', { class: 'curve', d }),
      s('text', { x: L, y: H - 5 }, day(x0)), s('text', { x: W - 8, y: H - 5, 'text-anchor': 'end' }, day(x1)), cross, dot));
  };
  new ResizeObserver(draw).observe(box);
  box.addEventListener('pointerleave', () => seen(false));
  return tip(box, (e) => {
    const r = box.getBoundingClientRect(), at = x0 + ((e ? e.clientX - r.left : W) - L) / (W - L - 8) * (x1 - x0);
    const p = days.reduce((a, b) => (Math.abs(b[0] - at) < Math.abs(a[0] - at) ? b : a));
    cross.setAttribute('x1', X(p[0])); cross.setAttribute('x2', X(p[0])); dot.setAttribute('cx', X(p[0])); dot.setAttribute('cy', Y(p[1]));
    seen(true);
    return [h('b', null, `${size(p[1])} free`), date(p[0] * 86400)];
  });
}

export function spark(values, max) {
  const W = 120, H = 26, top = max || Math.max(...values, 1e-9);
  const d = values.map((v, i) => `${i ? 'L' : 'M'}${((i / Math.max(1, values.length - 1)) * W).toFixed(1)} ${(H - 2 - (Math.min(v, top) / top) * (H - 4)).toFixed(1)}`).join('');
  return s('svg', { viewBox: `0 0 ${W} ${H}`, class: 'spark', preserveAspectRatio: 'none', 'aria-hidden': 'true' }, s('path', { d, 'vector-effect': 'non-scaling-stroke' }));
}

/** Squarified treemap (Bruls, Huizing, van Wijk): a strip takes more tiles as long as they get closer to squares. */
function squarify(items, X, Y, W, H) {
  const all = items.reduce((t, i) => t + i.size, 0), out = [];
  let [x, y, w, k] = [X, Y, W, H], rest = items.map((i) => ({ i, a: (i.size / all) * W * H }));
  while (rest.length && w > 0 && k > 0) {
    const side = Math.min(w, k);
    const worst = (r) => { const t = r.reduce((a, c) => a + c.a, 0) / side; return Math.max(...r.map((c) => Math.max((t * t) / c.a, c.a / (t * t)))); };
    let n = 1, best = Infinity;
    for (let j = 1; j <= rest.length; j += 1) { const q = worst(rest.slice(0, j)); if (q > best) break; best = q; n = j; }
    const r = rest.slice(0, n), t = r.reduce((a, c) => a + c.a, 0) / side;
    let p = 0;
    for (const c of r) { const l = c.a / t; out.push(w >= k ? { i: c.i, x, y: y + p, w: t, h: l } : { i: c.i, x: x + p, y, w: l, h: t }); p += l; }
    if (w >= k) { x += t; w -= t; } else { y += t; k -= t; }
    rest = rest.slice(n);
  }
  return out;
}

export function treemap(items, total, open) {
  const box = h('div', { class: 'map' });
  const draw = () => {
    const W = box.clientWidth, H = box.clientHeight;
    if (!W) return;
    // Tiles nobody could hit with a pointer are left to the list below.
    const big = items.filter((i) => i.size > total * 0.004).slice(0, 60);
    const left = total - big.reduce((t, i) => t + i.size, 0);
    const tiles = squarify(left > total * 0.004 ? [...big, { rest: true, size: left }] : big, 0, 0, W, H);
    box.replaceChildren(...tiles.map((t) => {
      const css = { left: `${t.x + 1}px`, top: `${t.y + 1}px`, width: `${Math.max(1, t.w - 2)}px`, height: `${Math.max(1, t.h - 2)}px` };
      if (t.i.rest) return tip(h('div', { class: 'rest', css }), () => [h('b', null, 'Everything smaller'), size(t.i.size)]);
      const roomy = t.w > 130 && t.h > 100 && t.i.inner && t.i.inner.length > 1;
      const nest = roomy ? squarify(t.i.inner.map(([name, size_]) => ({ name, size: size_ })), 7, 42, t.w - 16, t.h - 51) : [];
      return tip(h('button', { type: 'button', class: t.i.dir ? '' : 'file', css, onclick: () => open(t.i), 'aria-label': `${t.i.name}, ${size(t.i.size)}` },
        t.w > 54 && t.h > 26 ? [h('div', { class: 'cut' }, t.i.name), t.h > 46 && h('small', null, size(t.i.size))] : null,
        nest.map((n) => h('i', { css: { left: `${n.x + 1}px`, top: `${n.y + 1}px`, width: `${Math.max(1, n.w - 2)}px`, height: `${Math.max(1, n.h - 2)}px` } }, n.w > 58 && n.h > 24 && h('span', { class: 'cut' }, n.i.name)))),
      () => [h('b', null, t.i.name), `${size(t.i.size)}, ${Math.round((t.i.size / total) * 100)}% of this folder`, t.i.files > 0 && h('div', null, count(t.i.files, 'file'))]);
    }));
  };
  new ResizeObserver(draw).observe(box);
  return box;
}
