// What every page uses: building the screen, asking the engine, and the steps from choosing to removing.

import { emblem, line } from './art.js';

export const S = {
  page: 'checkup', tab: {}, data: {}, picked: new Set(), open: new Set(), job: null, live: null, access: true, settings: {}, undo: null, trend: null, info: {}, filter: {}, sort: {}, badges: {},
};
let paint = () => {};
export const onPaint = (f) => { paint = f; };
export const render = () => paint();

// ---- building the screen. Text always goes in as text, so a file name can never become markup.
export function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'css') for (const [a, b] of Object.entries(v)) el.style.setProperty(a, b);
    else if (k === 'class') el.className = v;
    else if (k in el && !['list', 'form', 'width', 'height'].includes(k)) el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...kids.flat(9).filter((x) => x !== null && x !== undefined && x !== false && x !== ''));
  return el;
}

export const size = (n) => {
  const u = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  n = n || 0;
  while (n >= 999.5 && i < 4) { n /= 1000; i += 1; }
  return `${i > 2 && n < 99.95 ? n.toFixed(1) : Math.round(n)} ${u[i]}`;
};
/** For speeds: always at least kilobytes, so the number does not jump about. */
export const rate = (n) => (n < 1e6 ? `${Math.round((n || 0) / 1e3)} KB/s` : `${(n / 1e6).toFixed(1)} MB/s`);
export const count = (n, one, many) => `${n.toLocaleString('en')} ${n === 1 ? one : many || `${one}s`}`;
export const sum = (a, k = 'size') => a.reduce((t, x) => t + (x[k] || 0), 0);
export function ago(t) {
  if (!t) return 'No record';
  const d = Math.floor(Date.now() / 864e5 - t / 86400);
  if (d < 1) return 'Today';
  if (d < 2) return 'Yesterday';
  if (d < 60) return `${d} days ago`;
  return d < 700 ? `${Math.round(d / 30.4)} months ago` : `${Math.round(d / 365)} years ago`;
}
export const date = (t) => new Date(t * 1000).toLocaleDateString('en', { day: 'numeric', month: 'long', year: 'numeric' });
export const time = (t) => `${date(t)}, ${new Date(t * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`;
export const AFTER = { itself: 'Comes back by itself', download: 'Downloads again when needed', rebuild: 'Is built again when needed', never: 'Does not come back' };

export const btn = (label, onclick, cls = '', more = {}) => h('button', { type: 'button', class: `btn ${cls}`, onclick, ...more }, label);
export const iconBtn = (id, label, onclick) => h('button', { type: 'button', class: 'btn icon', onclick, 'aria-label': label, title: label }, line(id));
export const chips = (list, now, pick) => h('div', { class: 'chips' }, list.map(([k, t]) => h('button', { type: 'button', class: 'chip', 'aria-pressed': String(k === now), onclick: () => pick(k) }, t)));
export const top = (title, text, ...act) => h('header', { class: 'top' }, h('div', null, h('h1', null, title), text && h('p', null, text)), act);
export const after = (id) => h('span', { class: 'after', title: AFTER[id] }, line(id, 14), AFTER[id]);
export const state = (id, text) => h('span', { class: `state ${id}` }, line(id === 'unknown' ? 'unknown' : id, 15), text);
export const level = (share) => h('div', { class: 'level' }, h('i', { css: { width: `${Math.min(100, Math.max(share > 0 ? 1.5 : 0, share * 100))}%` } }));
export const show = (file, name) => btn('Show', () => app('reveal', file), 'small', { 'aria-label': `Show ${name} in Finder` });
export const intro = (id, title, text, ...act) => h('div', { class: 'intro' }, emblem(id, 200), h('div', null, h('h1', null, title), h('p', null, text), act));
export const empty = (title, text, ...act) => h('div', { class: 'empty' }, h('h2', null, title), text && h('p', null, text), act);

// ---- icons, fetched when they come into view
const faces = new Map();
const seen = new IntersectionObserver((list) => {
  for (const e of list) {
    if (!e.isIntersecting) continue;
    seen.unobserve(e.target);
    const f = e.target.dataset.file;
    if (!faces.has(f)) faces.set(f, call(e.target.dataset.kind, f).catch(() => null));
    faces.get(f).then((src) => {
      if (src) { e.target.classList.add('has'); e.target.replaceChildren(h('img', { src, alt: '' })); }
    });
  }
}, { rootMargin: '200px' });
export function face(file, name, large) {
  const el = h('span', { class: `face ${large ? 'large' : ''}`, 'data-file': file || '', 'data-kind': 'icon', 'aria-hidden': 'true' }, ([...(name || '').trim()][0] || '?').toUpperCase());
  if (file) seen.observe(el);
  return el;
}
export function picture(file) {
  const el = h('div', { class: 'pic', 'data-file': file, 'data-kind': 'thumb' });
  seen.observe(el);
  return el;
}

// ---- asking the engine
const T = window.__TAURI__;
const listeners = [];
export const onEvent = (f) => listeners.push(f);
export const heard = (m) => listeners.forEach((f) => f(m));
if (T) T.event.listen('engine', (e) => heard(e.payload));
else { const s = new EventSource('/events'); s.onmessage = (e) => heard(JSON.parse(e.data)); }

export async function call(name, ...args) {
  if (T) {
    try { return await T.core.invoke('call', { name, args }); } catch (e) { throw new Error(String(e)); }
  }
  const r = await (await fetch('/call', { method: 'POST', body: JSON.stringify({ name, args }) })).json();
  if (r.error !== undefined) throw new Error(r.error);
  return r.ok;
}
/** Things only the app around this page can do: Finder, System Settings, windows. */
export async function app(name, ...args) {
  try {
    if (T) return await T.core.invoke('app', { name, args });
    return await call(`app:${name}`, ...args);
  } catch (e) { say(e.message || String(e)); return null; }
}

// ---- one job at a time, with progress and a way to stop
export async function job(label, fn, key = `${S.page}/${S.tab[S.page] || ''}`) {
  if (S.job) { say(`"${S.job.label}" is still running. Wait for it or stop it first.`); return undefined; }
  S.job = { label, key, p: {} };
  render();
  let r;
  try { r = await fn(); } catch (e) { if (e.message !== 'Stopped') say(e.message); }
  S.job = null;
  render();
  return r;
}
onEvent((m) => {
  if (m.event || !S.job) return;
  S.job.p = { ...m, share: m.total ? m.done / m.total : null };
  for (const el of document.querySelectorAll('.progress')) fill(el);
});
function fill(el) {
  const p = S.job.p;
  el.querySelector('p').textContent = p.label || '';
  const l = el.querySelector('.level');
  l.classList.toggle('any', p.share === null || p.share === undefined);
  l.firstChild.style.width = p.share ? `${p.share * 100}%` : '';
}
export function progress(small) {
  const el = h('div', { class: 'progress' }, h('p', { class: 'cut' }), h('div', { class: 'level any' }, h('i')), btn('Stop', () => { call('stop'); }, small ? 'small' : ''));
  fill(el);
  return el;
}
export const working = (id) => h('div', { class: 'working' }, emblem(id, 150), h('h2', null, S.job.label), progress());
export const busy = (key) => S.job && S.job.key === key;

// ---- the bar at the bottom: what just happened, and undo while it lasts
let timer;
export function say(text, act, keep) {
  const bar = document.getElementById('bar');
  clearTimeout(timer);
  bar.replaceChildren(h('span', { class: 'grow' }, text), act || '', iconBtn('close', 'Close', () => bar.classList.remove('on')));
  bar.classList.add('on');
  if (!keep) timer = setTimeout(() => bar.classList.remove('on'), Math.max(act ? 15000 : 5000, text.length * 70));
}
/** The lists that show one of these items. When it comes back, they have to be made anew. */
function listsWith(ids) {
  const gone = new Set(ids), inside = (v) => !!v && typeof v === 'object' && ((v.id !== undefined && gone.has(v.id)) || Object.values(v).some(inside));
  return Object.keys(S.data).filter((k) => k !== 'history' && inside(S.data[k]));
}
const forget = (keys) => [...keys, 'room', 'history'].forEach((k) => { S.data[k] = null; });
let ticking;
function offerUndo(text, batch, seconds, lists) {
  const end = Date.now() + seconds * 1000;
  S.undo = batch;
  clearInterval(ticking);
  const b = btn('', async () => {
    clearInterval(ticking);
    try {
      const r = await call('undo', batch);
      S.undo = null;
      say(r.problem ? `${count(r.back, 'item')} put back. ${r.problem}.` : r.lost ? `${count(r.back, 'item')} put back. ${count(r.lost, 'item')} could not be put back, because something newer is there.` : `Everything is back where it was.`);
    } catch (e) { say(e.message); }
    forget(lists);
    refresh();
  });
  const tick = () => { b.textContent = `Undo (${Math.max(0, Math.ceil((end - Date.now()) / 1000))})`; };
  tick();
  ticking = setInterval(tick, 500);
  say(text, b, true);
}
onEvent((m) => {
  if (m.event !== 'final' || S.undo !== m.undo) return;
  clearInterval(ticking);
  S.undo = null;
  say(m.problem ? `Some files could not be deleted: ${m.problem}` : `Done. ${size(m.free)} free now.`);
  refresh();
});
export async function refresh() {
  try { S.live = await call('live'); } catch { /* the next tick tries again */ }
  render();
}

// ---- from chosen to removed
const sheet = () => document.getElementById('sheet');
/** Shows a sheet and waits for the answer. */
export function ask(content, ends) {
  return new Promise((done) => {
    const d = sheet();
    const finish = (v) => { d.close(); done(v); };
    d.replaceChildren(h('div', { class: 'in' }, content), h('div', { class: 'ends' }, ends(finish)));
    d.oncancel = (e) => { e.preventDefault(); finish(null); };
    d.showModal();
  });
}
const HOW = {
  clear: (n, s) => ['itself', `${count(n, 'item')} (${size(s)}) will be deleted. You can undo that for ${wait()}.`],
  trash: (n, s) => ['never', `${count(n, 'item')} (${size(s)}) will move to the Trash. History can put ${n === 1 ? 'it' : 'them'} back.`],
  admin: (n, s) => ['lock', `${count(n, 'item')} (${size(s)}) belong${n === 1 ? 's' : ''} to the system. macOS asks for your password.`],
  tool: (n) => ['rebuild', `${count(n, 'item')} will be removed by the tool that made ${n === 1 ? 'it' : 'them'}. This cannot be undone.`],
  evict: (n, s) => ['download', `${count(n, 'download')} (${size(s)}) will leave this Mac. The files stay in iCloud.`],
  merge: (n, s) => ['ok', `${count(n, 'file')} (${size(s)}) will share storage with the kept copy. Every file stays where it is.`],
};
const wait = () => (S.settings.undo_seconds >= 120 ? `${Math.round(S.settings.undo_seconds / 60)} minutes` : `${S.settings.undo_seconds || 60} seconds`);

/** Shows exactly what would happen, asks, and does it. Returns the receipt, or null when nothing was done. */
export async function take(ids, { verb = 'Remove', title = '' } = {}) {
  if (S.job) { say(`"${S.job.label}" is still running.`); return null; }
  let plan;
  try { plan = await call('prepare', ids); } catch (e) { say(e.message); return null; }
  for (;;) {
    const quits = [...new Set(plan.kept.map((k) => k.quit).filter(Boolean))];
    const lines = Object.entries(plan.by).map(([m, v]) => HOW[m](v.count, v.bytes));
    const kept = plan.kept.length > 0 && h('section', null, h('h3', null, plan.count ? `${count(plan.kept.length, 'item')} will stay` : 'Nothing can go right now'),
      h('div', { class: 'list' }, plan.kept.slice(0, 60).map((k) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, k.name), h('div', { class: 'sub' }, k.reason))))));
    const answer = await ask([
      h('h1', { id: 'sheet-title' }, plan.count ? `${verb} ${plan.count === 1 ? plan.items[0].name : count(plan.count, 'item')}${plan.bytes ? `, ${size(plan.bytes)}` : ''}?` : 'Nothing can go right now'),
      plan.count > 0 && h('ul', null, lines.map(([i, t]) => h('li', null, line(i), h('span', null, t)))),
      plan.count > 1 && h('div', { class: 'list' }, plan.items.slice(0, 80).map((i) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut' }, i.path)), h('span', { class: 'num' }, i.size ? size(i.size) : '')))),
      plan.count > 80 && h('p', null, `And ${plan.count - 80} smaller ones.`),
      kept,
    ], (done) => [
      quits.length > 0 && btn(quits.length === 1 ? 'Quit that app and include it' : `Quit ${quits.length} apps and include them`, () => done('quit')),
      h('span', { class: 'grow' }),
      btn(plan.count ? 'Cancel' : 'Close', () => done(null)),
      plan.count > 0 && btn(verb, () => done('yes'), 'go', { autofocus: true }),
    ]);
    if (answer === 'quit') {
      for (const q of quits) { try { await call('quit', q); } catch (e) { say(e.message); } }
      try { plan = await call('prepare', ids); } catch (e) { say(e.message); return null; }
      continue;
    }
    if (answer !== 'yes') return null;
    break;
  }
  const r = await job(`${verb}: ${plan.count === 1 ? plan.items[0].name : count(plan.count, 'item')}`, () => call('execute', plan.token, plan.count, plan.bytes, title || verb), 'remove');
  if (!r) return null;
  r.done.forEach((i) => S.picked.delete(i));
  const parts = [];
  if (r.cleared) parts.push(`${size(r.cleared)} cleaned.`);
  if (r.trashed) parts.push(`${size(r.trashed)} moved to the Trash.`);
  if (r.merged) parts.push(`${size(r.merged)} saved by merging.`);
  if (r.other) parts.push(`${size(r.other)} freed.`);
  if (!parts.length && r.done.length) parts.push(`${count(r.done.length, 'item')} removed.`);
  if (r.failed.length) parts.push(`${count(r.failed.length, 'item')} stayed: ${r.failed[0].reason}.`);
  if (r.stopped) parts.push('You stopped it.');
  const text = parts.join(' ') || 'Nothing was removed.';
  const lists = listsWith(r.done);
  if (r.undo) offerUndo(text, r.undo, r.seconds, lists);
  else if (r.trashed) {
    say(text, btn('Put back', async () => {
      try { const x = await call('putBack', r.batch, null); say(x.problem ? `${count(x.back, 'item')} put back. ${x.problem}.` : 'Everything is back where it was.'); } catch (e) { say(e.message); }
      forget(lists);
      refresh();
    }));
  } else say(text);
  S.data.history = null;
  refresh();
  return r;
}

/** Takes removed items out of a list, a list of groups, or groups of groups. */
export function prune(list, done) {
  const gone = new Set(done);
  return (list || []).filter((x) => !(x.id !== undefined && x.id !== null && gone.has(x.id))).map((x) => {
    const y = { ...x };
    for (const k of ['items', 'files', 'rows']) if (Array.isArray(x[k])) y[k] = prune(x[k], done);
    if (y.items && x.size !== undefined && y.rows === undefined) y.size = sum(y.items);
    if (y.rows) y.size = sum(y.rows);
    if (y.files && x.extra !== undefined) y.extra = sum(y.files.slice(1), 'free');
    return y;
  }).filter((x) => !['items', 'files', 'rows'].some((k) => Array.isArray(x[k]) && x[k].length === 0));
}

export const tick = (id, name, change) => h('input', { type: 'checkbox', checked: S.picked.has(id), 'aria-label': `Choose ${name}`, onclick: (e) => e.stopPropagation(), onchange: (e) => { if (e.target.checked) S.picked.add(id); else S.picked.delete(id); (change || repaintFoot)(); } });
let footer = null;
export function foot(make) { footer = make; return make(); }
export function repaintFoot() { const f = document.querySelector('.foot'); if (f && footer) f.replaceWith(footer()); }
export const clearFoot = () => { footer = null; };

// ---- the label that follows the pointer
const tipEl = () => document.getElementById('tip');
export function tip(el, make) {
  const place = (x, y) => {
    const t = tipEl();
    t.style.left = `${Math.min(x + 14, innerWidth - t.offsetWidth - 10)}px`;
    t.style.top = `${y + 18 + t.offsetHeight > innerHeight ? y - t.offsetHeight - 10 : y + 18}px`;
  };
  const on = (x, y, e) => { const c = make(e); if (!c) return off(); const t = tipEl(); t.replaceChildren(...[c].flat(3).filter(Boolean)); t.hidden = false; return place(x, y); };
  const off = () => { tipEl().hidden = true; };
  el.addEventListener('pointermove', (e) => on(e.clientX, e.clientY, e));
  el.addEventListener('pointerleave', off);
  el.addEventListener('focus', () => { const r = el.getBoundingClientRect(); if (el.matches(':focus-visible')) on(r.left, r.bottom - 18); });
  el.addEventListener('blur', off);
  el.addEventListener('click', off);
  return el;
}
