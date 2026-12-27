import { S, h, onPaint, render, call, app, size, say, btn, progress, count, level, onEvent, clearFoot, job } from './lib.js';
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
const main = document.getElementById('main'), side = document.getElementById('side');

function badge(id) {
  const D = S.data;
  if (id === 'protection') return ((D.malware && D.malware.items.length) || 0) + (D.startup || []).filter((i) => i.level === 'bad').length;
  if (id === 'apps') return D.updates ? D.updates.items.length : 0;
  return 0;
}
function drawSide() {
  const L = S.live;
  side.replaceChildren(h('div', { class: 'drag', 'data-tauri-drag-region': true, css: { width: '214px' } }),
    ...Object.entries(PAGES).flatMap(([id, [name]]) => [id === 'history' && h('div', { class: 'gap' }), h('button', { type: 'button', class: 'page', 'aria-current': S.page === id ? 'page' : null, onclick: () => go(id) }, emblem(id, 23), name, badge(id) > 0 && h('span', { class: 'count', 'aria-label': `${badge(id)} to look at` }, badge(id)))]).filter(Boolean),
    ...(S.job ? [h('div', { class: 'job' }, h('b', { class: 'cut' }, S.job.label), progress(true))] : L ? [h('div', { class: 'disk' }, h('b', null, `${size(L.disk.free)} free`), ` of ${size(L.disk.total)}`, h('div', { css: { 'margin-top': '6px' } }, level(1 - L.disk.free / L.disk.total)))] : []));
}

let shown = '';
onPaint(() => {
  const held = document.activeElement && document.activeElement.getAttribute && document.activeElement.getAttribute('aria-label');
  const inMain = main.contains(document.activeElement);
  document.body.dataset.page = S.page;
  drawSide();
  const tabs = PAGES[S.page][1], now = tabs.find((t) => t[0] === S.tab[S.page]) || tabs[0], at = `${S.page}/${now[0]}/${!!S.review}`;
  const y = at === shown ? main.scrollTop : 0;
  shown = at;
  clearFoot();
  const first = S.settings.welcomed === false && S.page === 'checkup';
  const view = first ? welcome() : now[2]();
  main.replaceChildren(h('div', { class: 'drag', 'data-tauri-drag-region': true }),
    ...(tabs.length > 1 && !S.review ? [h('div', { class: 'tabs', role: 'tablist' }, tabs.map(([id, t]) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(id === now[0]), onclick: () => go(S.page, id) }, t)))] : []),
    ...[view].flat(9).filter(Boolean));
  main.scrollTop = y;
  // The page was drawn anew; put the keyboard back where it was.
  if (inMain && held) { const el = main.querySelector(`[aria-label="${CSS.escape(held)}"]`); if (el) el.focus({ preventScroll: true }); }
});

async function tick() {
  if (document.hidden) return;
  try {
    S.live = await call('live');
    if (S.page === 'speed' && S.tab.speed === 'memory' && !document.querySelector('dialog[open]')) { S.data.activity = await call('activity'); render(); } else if (!S.job) drawSide();
  } catch { /* the next round tries again */ }
}
let asked = new Set();
async function watch() {
  if (document.hidden || !S.settings.watch_trash || S.job) return;
  try {
    const list = await call('trashedApps');
    const fresh = list.find((a) => !asked.has(a.bundle));
    list.forEach((a) => asked.add(a.bundle));
    if (watch.ready && fresh) say(`${fresh.name} is in the Trash.`, btn('Clear up after it', () => gone(fresh)), true);
    watch.ready = true;
  } catch { /* no access to the Trash */ }
}

onEvent((m) => {
  if (m.event === 'open') go(m.page || 'checkup', m.tab);
  if (m.event === 'drop') { document.body.classList.remove('drop'); if (m.files && m.files.length) dropped(m.files); }
  if (m.event === 'hover') document.body.classList.toggle('drop', m.on);
  if (m.event === 'trashed') gone(m.app);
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
  setInterval(tick, 3000);
  setInterval(watch, 5000);
  watch();
})();
window.brightwork = { S, go, render };
