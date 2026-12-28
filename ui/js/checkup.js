// The first page: the disk as a porthole, one scan, and what came out of it.

import { porthole, setLevel } from './art.js';
import { S, h, btn, size, count, sum, call, job, busy, progress, take, prune, top, foot, clearFoot, render, state, app, tick } from './lib.js';

let glass;
const KEY = 'checkup/';
export const ready = () => (S.data.junk ? S.data.junk.groups.flatMap((g) => g.rows).flatMap((r) => r.items).filter((i) => S.picked.has(i.id)) : []);

export function setJunk(v) {
  S.data.junk = v;
  v.groups.forEach((g) => g.rows.forEach((r) => r.items.forEach((i) => { if (r.tick) S.picked.add(i.id); })));
}

// The quick ones first. Looking for copies reads the most, so whoever stops it still has the rest.
const STEPS = [
  ['junk', 'Looking for things that can go', async () => setJunk(await call('junk'))],
  ['startup', 'Checking what starts by itself', async () => { S.data.startup = await call('startup'); }],
  ['security', 'Checking your security settings', async () => { S.data.security = await call('security'); }],
  ['malware', 'Looking for malware', async () => { S.data.malware = await call('malware', false); }],
  ['updates', 'Looking for updates', async () => { S.data.updates = await call('updates'); }],
  ['duplicates', 'Looking for copies', async () => { S.data.duplicates = await call('duplicates', 1e6); }],
];
async function all() {
  S.problems = [];
  for (const [id] of STEPS) delete S.data[id];
  for (const [, label, fn] of STEPS) {
    S.job.label = label;
    S.job.p = {};
    render();
    try { await fn(); } catch (e) { if (e.message === 'Stopped') break; S.problems.push(`${label}: ${e.message}`); }
  }
  S.checked = true;
}

const outlook = () => {
  const n = S.trend && S.trend.full_in, more = S.live && S.live.disk.more;
  // Finder adds what macOS could give up, so its number is larger.
  if (!n && more > 1e9 && !S.checked) return `macOS can free another ${size(more)} by itself when it needs to.`;
  return n ? `At the pace of the last weeks the disk is full in about ${n < 14 ? count(n, 'day') : count(Math.round(n / 7), 'week')}.` : '';
};

/** What the checkup found so far, the most urgent first. */
function results() {
  const D = S.data, rows = [];
  const add = (id, title, text, page, tab, st) => rows.push({ id, title, text, page, tab, st });
  if (D.malware) add('malware', D.malware.items.length ? `${count(D.malware.items.length, 'harmful file')} found` : 'No known malware', `${count(D.malware.checked, 'file')} compared with ${count(D.malware.rules, 'rule')} from Apple.`, 'protection', 'malware', D.malware.items.length ? 'bad' : 'ok');
  if (D.startup) { const bad = D.startup.filter((i) => i.level !== 'ok'); add('startup', bad.length ? `${count(bad.length, 'startup item')} to look at` : 'Startup items look fine', bad.length ? `${bad[0].name}: ${bad[0].why}.` : D.startup.length === 1 ? '1 program starts by itself.' : `${D.startup.length} programs start by themselves.`, 'protection', 'startup', bad.some((i) => i.level === 'bad') ? 'bad' : bad.length ? 'warn' : 'ok'); }
  if (D.security) {
    const off = D.security.filter((i) => i.state === 'warn'), dark = D.security.filter((i) => i.state === 'unknown'), names = (v) => v.map((i) => i.title).join(', ');
    if (off.length) add('security', `${count(off.length, 'security setting')} to look at`, names(off), 'protection', 'security', 'warn');
    else if (dark.length) add('security', `${count(dark.length, 'security setting')} could not be checked`, names(dark), 'protection', 'security', 'unknown');
    else add('security', 'Security settings are on', 'Encryption, firewall and app checks.', 'protection', 'security', 'ok');
  }
  if (D.duplicates) { const x = sum(D.duplicates, 'extra'); add('copies', x ? `${size(x)} in extra copies` : 'No extra copies', x ? `${D.duplicates.length === 1 ? '1 file exists' : `${D.duplicates.length} files exist`} more than once. One of each always stays.` : 'Every file over 1 MB exists once.', 'files', 'duplicates', x > 1e9 ? 'warn' : 'ok'); }
  if (D.updates) add('updates', D.updates.items.length ? `${count(D.updates.items.length, 'update')} available` : 'Apps are up to date', D.updates.items.length ? D.updates.items.slice(0, 4).map((i) => i.name).join(', ') : `${count(D.updates.checked, 'app')} checked.`, 'apps', 'updates', D.updates.items.length ? 'warn' : 'ok');
  const rank = { bad: 0, warn: 1, unknown: 2, ok: 3 };
  rows.sort((a, b) => rank[a.st] - rank[b.st]);
  return rows;
}

export function checkup() {
  clearFoot();
  const L = S.live, used = L ? 1 - L.disk.free / L.disk.total : 0, can = sum(ready());
  if (!glass) glass = porthole();
  glass.classList.toggle('live', !!busy(KEY));
  if (L) requestAnimationFrame(() => setLevel(glass, used, can / L.disk.total, `${size(L.disk.free)} of ${size(L.disk.total)} free${can ? `, ${size(can)} can go` : ''}`));
  const legend = L && h('div', { class: 'legend' }, h('span', null, h('i', { css: { background: '#2f8c88' } }), `${size(L.disk.total - L.disk.free)} used`), can > 0 && h('span', null, h('i', { css: { background: 'var(--foam)' } }), `${size(can)} can go`), h('span', null, h('i', { css: { background: '#06191d' } }), `${size(L.disk.free)} free`));
  const locked = !S.access && h('div', { class: 'note', css: { 'margin-bottom': '20px' } }, h('p', { class: 'grow' }, 'macOS hides the Trash, Safari and Mail from Brightwork until you allow Full Disk Access.'), btn('Allow access', () => { S.page = 'settings'; render(); }, 'small'));

  if (busy(KEY)) {
    const now = STEPS.findIndex((x) => x[1] === S.job.label), rows = results();
    if (S.data.junk) rows.unshift({ title: `${size(can)} can go`, text: 'Caches, logs and other files nobody misses.', st: 'ok' });
    return h('div', { class: 'checkup done' }, h('div', null, glass, legend), h('div', null, h('h1', null, S.job.label), h('p', { class: 'say', css: { 'margin-bottom': '12px' } }, `Step ${now + 1} of ${STEPS.length}. Nothing is removed while Brightwork looks.`), progress(),
      rows.length > 0 && h('div', { class: 'list', css: { 'margin-top': '22px' } }, rows.map((r) => h('div', { class: 'row' }, state(r.st, ''), h('div', { class: 'grow' }, h('h3', null, r.title), h('div', { class: 'sub cut' }, r.text)))))));
  }
  if (!S.checked) {
    return h('div', { class: 'checkup' }, h('div', null, glass, legend), h('div', null, locked,
      L && h('div', { class: 'figure' }, size(L.disk.free)), h('h1', null, 'free on this Mac'), h('p', { class: 'say' }, `${outlook()} One checkup looks for files that can go, malware, copies, updates and risky settings. You decide what happens next.`.trim()),
      btn('Start checkup', () => job('Starting', all, KEY), 'go big')));
  }

  const D = S.data, rows = results();
  const groups = D.junk ? D.junk.groups.filter((g) => g.rows.some((r) => r.items.some((i) => S.picked.has(i.id)))).map((g) => g.title.replace(/^[A-Z](?=[a-z])/, (c) => c.toLowerCase())) : [];
  const said = groups.length > 1 ? `${groups.slice(0, -1).join(', ')} and ${groups[groups.length - 1]}` : groups[0] || '';
  const more = D.junk ? sum(D.junk.groups) - can : 0;

  return h('div', { class: 'checkup done' }, h('div', null, glass, legend), h('div', { class: 'stack' }, locked,
    h('div', null, h('h1', null, can ? `${size(can)} can go` : `${size(L ? L.disk.free : 0)} free`), h('p', { class: 'say', css: { 'margin-bottom': '16px' } }, can ? `This is ${said}. Nobody misses these files.` : (D.junk ? 'There is nothing left that everybody can do without.' : 'Check again to see what can go.'), more > 1e6 && ` Another ${size(more)} is up to you.`, ' ', outlook()),
      h('div', { class: 'acts' }, can > 0 && btn(`Clean ${size(can)}`, async () => { const r = await take(ready().map((i) => i.id), { verb: 'Clean', title: 'Checkup' }); if (r) { S.data.junk = { ...S.data.junk, groups: prune(S.data.junk.groups, r.done) }; render(); } }, 'go big'),
      D.junk && btn('Look through it', () => { S.page = 'cleanup'; S.tab.cleanup = 'found'; render(); }, can ? '' : 'go big'),
      btn('Check again', () => job('Starting', all, KEY), D.junk ? '' : 'go big'))),
    h('div', { class: 'list' }, rows.map((r) => h('div', { class: 'row' }, state(r.st, ''), h('div', { class: 'grow' }, h('h3', null, r.title), h('div', { class: 'sub cut' }, r.text)), btn('Review', () => { S.page = r.page; if (r.tab) S.tab[r.page] = r.tab; render(); }, 'small', { 'aria-label': `Review: ${r.title}` })))),
    S.problems && S.problems.length > 0 && h('p', null, `Not everything could be checked. ${S.problems[0]}`)));
}
