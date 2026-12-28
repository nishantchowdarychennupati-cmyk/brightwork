import { S, h, onPaint, render, call, app, size, btn, empty, progress, level, onEvent, heard, clearFoot } from './lib.js';
import { emblem } from './art.js';
import { checkup } from './checkup.js';
import { found, room } from './cleanup.js';
import { large, duplicates, similar, downloads, cloud } from './files.js';
import { space } from './space.js';
import { uninstall, updates, leftovers, extensions, dropped, gone } from './apps.js';
import { malware, startup, privacy, browsers, permissions, security } from './protect.js';
import { memory, maintenance, health } from './speed.js';
import { history, settings, welcome } from './rest.js';

const PAGES = {
  checkup: ['Checkup', [['', '', checkup]]],
  cleanup: ['Cleanup', [['found', 'What can go', found], ['room', 'Make room', room]]],
  files: ['Files', [['large', 'Large', large], ['duplicates', 'Duplicates', duplicates], ['similar', 'Similar pictures', similar], ['downloads', 'Downloads', downloads], ['cloud', 'iCloud', cloud]]],
  space: ['Space map', [['', '', space]]],
  apps: ['Applications', [['uninstall', 'Uninstaller', uninstall], ['updates', 'Updates', updates], ['leftovers', 'Leftovers', leftovers], ['extensions', 'Plug-ins', extensions]]],
  protection: ['Protection', [['malware', 'Malware', malware], ['startup', 'Startup items', startup], ['privacy', 'Traces', privacy], ['browsers', 'Extensions and Wi-Fi', browsers], ['permissions', 'Permissions', permissions], ['security', 'Security settings', security]]],
  speed: ['Speed', [['memory', 'Memory', memory], ['health', 'Health', health], ['maintenance', 'Fixes', maintenance]]],
  history: ['History', [['', '', history]]],
  settings: ['Settings', [['', '', settings]]],
};
for (const [id, [, tabs]] of Object.entries(PAGES)) S.tab[id] = tabs[0][0];

export function go(page, tab) {
  const same = S.page === page;
  S.page = page;
  if (tab !== undefined) S.tab[page] = tab;
  if (same && page === 'apps' && tab === undefined) S.review = null;
  render();
  main.scrollTop = 0;
}
const main = document.getElementById('main'), side = document.getElementById('side'), under = document.getElementById('under');

function badge(id) {
  const D = S.data;
  if (id === 'protection') return ((D.malware && D.malware.items.length) || 0) + (D.startup || []).filter((i) => i.level === 'bad').length;
  if (id === 'apps') return D.updates ? D.updates.items.length : 0;
  return 0;
}
const diskLine = () => { const d = S.live.disk; return h('div', { class: 'disk' }, h('b', null, `${size(d.free)} free`), ` of ${size(d.total)}`, h('div', { css: { 'margin-top': '6px' } }, level(1 - d.free / d.total))); };
function drawSide() {
  // The buttons are made anew; put the keyboard back where it was.
  const at = [...side.querySelectorAll('button.page')].indexOf(document.activeElement);
  side.replaceChildren(h('div', { class: 'drag', 'data-tauri-drag-region': true, css: { width: '214px' } }),
    ...Object.entries(PAGES).flatMap(([id, [name]]) => [id === 'history' && h('div', { class: 'gap' }), h('button', { type: 'button', class: 'page', 'aria-current': S.page === id ? 'page' : null, onclick: () => go(id) }, emblem(id, 23), name, badge(id) > 0 && h('span', { class: 'count', 'aria-label': `${badge(id)} to look at` }, badge(id)))]).filter(Boolean),
    ...(S.job ? [h('div', { class: 'job' }, h('b', { class: 'cut' }, S.job.label), progress(true))] : S.live ? [diskLine()] : []));
  if (at >= 0) side.querySelectorAll('button.page')[at].focus();
}

let shown = '';
onPaint(() => {
  const held = document.activeElement && document.activeElement.getAttribute && document.activeElement.getAttribute('aria-label');
  const inMain = main.contains(document.activeElement);
  document.body.dataset.page = S.page;
  drawSide();
  const tabs = PAGES[S.page][1], now = tabs.find((t) => t[0] === S.tab[S.page]) || tabs[0], reviewing = S.page === 'apps' && now[0] === 'uninstall' && !!S.review, at = `${S.page}/${now[0]}/${reviewing}`;
  const y = at === shown ? main.scrollTop : 0;
  shown = at;
  clearFoot();
  const first = S.settings.welcomed === false && S.page === 'checkup';
  let view;
  try { view = first ? welcome() : now[2](); } catch (e) { clearFoot(); view = empty('This page could not be shown', `${e.message}. Nothing was changed.`, btn('Start over', () => { for (const k of Object.keys(S.data)) delete S.data[k]; S.review = null; render(); }, 'go')); }
  main.replaceChildren(h('div', { class: 'drag', 'data-tauri-drag-region': true }),
    ...(tabs.length > 1 && !reviewing ? [h('div', { class: 'tabs', role: 'tablist' }, tabs.map(([id, t]) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(id === now[0]), onclick: () => go(S.page, id) }, t)))] : []),
    ...(S.test && !S.test.ok ? [h('div', { class: 'note bad' }, h('p', { class: 'grow' }, `Nothing can be removed right now. Brightwork tests itself at every start, and this check failed: ${S.test.checks.find((c) => !c.ok).name}.`), btn('Show', () => { S.open.add('selftest'); go('settings'); }, 'small'))] : []),
    ...[view].flat(9).filter(Boolean));
  // The bar with the buttons stays below the page, outside of what scrolls.
  under.replaceChildren(...main.querySelectorAll('.foot'));
  main.scrollTop = y;
  // The page was drawn anew; put the keyboard back where it was.
  if (inMain && held) { const el = main.querySelector(`[aria-label="${CSS.escape(held)}"]`); if (el) el.focus({ preventScroll: true }); }
});

// Nothing is redrawn between pressing and letting go, or the click would get lost.
let pressed = false;
addEventListener('pointerdown', () => { pressed = true; }, true);
for (const e of ['pointerup', 'pointercancel', 'blur']) addEventListener(e, () => { pressed = false; }, true);
async function tick() {
  if (document.hidden) return;
  try {
    S.live = await call('live');
    const list = S.page === 'speed' && S.tab.speed === 'memory' && !document.querySelector('dialog[open]') && await call('activity');
    if (pressed) return;
    if (list) { S.data.activity = list; render(); }
    const old = side.querySelector('.disk');
    if (old) old.replaceWith(diskLine());
  } catch { /* the next round tries again */ }
}
/** Something the menu bar asked for before this window could hear it. */
const pending = async () => { const m = await app('pending'); if (m) heard(m); };
onEvent((m) => {
  if (m.event === 'open') go(m.page || 'checkup', m.tab);
  if (m.event === 'drop') { document.body.classList.remove('drop'); if (m.files && m.files.length) dropped(m.files); }
  if (m.event === 'hover') document.body.classList.toggle('drop', m.on);
  if (m.event === 'trashed') gone(m.app);
  if (m.event === 'pending') pending();
});
document.addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key >= '1' && e.key <= '9') { const id = Object.keys(PAGES)[+e.key - 1]; if (id) { e.preventDefault(); go(id); } }
  if (e.metaKey && e.key === ',') { e.preventDefault(); go('settings'); }
  if (e.metaKey && e.key === 'f') { const f = main.querySelector('input[type=search]'); if (f) { e.preventDefault(); f.focus(); } }
});
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input[type=search],input[type=number]')) e.preventDefault(); });
document.addEventListener('visibilitychange', async () => { if (!document.hidden) { const a = await call('access'); if (a !== S.access) { S.access = a; render(); } tick(); } });

(async () => {
  [S.settings, S.access, S.live, S.info, S.trend] = await Promise.all([call('settings'), call('access'), call('live'), app('info').then((i) => i || {}), call('trend')]);
  render();
  call('selftest').then((v) => { S.test = v; if (!v.ok || S.page === 'settings') render(); }).catch(() => {});
  setInterval(tick, 3000);
  pending();
})();
window.brightwork = { S, go, render, heard };
