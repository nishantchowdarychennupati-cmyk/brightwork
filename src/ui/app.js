'use strict';
const $main = document.getElementById('main');
const S = { view: 'overview', tab: {}, data: {}, picked: new Set(), care: { cleanup: true, clutter: false, performance: false }, tasks: [], chosen: new Set(), app: null, q: '', filter: 'all', age: 0, access: true, busy: null, cared: false };

// Everything on screen goes through textContent, so file names can never become markup.
function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'css') Object.entries(v).forEach(([a, b]) => el.style.setProperty(a, b));
    else if (k in el && k !== 'list') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...kids.flat(9).filter((x) => x !== null && x !== undefined && x !== false));
  return el;
}
function size(n) { const u = ['bytes', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1000 && i < 4) { n /= 1000; i++; } return `${n.toFixed(i > 2 ? 1 : 0)} ${u[i]}`; }
const sum = (a) => a.reduce((t, i) => t + i.size, 0);
const count = (n, w) => `${n.toLocaleString()} ${w}${n === 1 ? '' : 's'}`;
function ago(t) { if (!t) return 'No record of use'; const d = Math.floor((Date.now() - t) / 864e5); return d < 1 ? 'today' : d < 60 ? `${count(d, 'day')} ago` : d < 730 ? `${Math.floor(d / 30)} months ago` : `${Math.floor(d / 365)} years ago`; }
let toastTimer;
function toast(t) { const el = document.getElementById('toast'); el.textContent = t; el.classList.add('on'); clearTimeout(toastTimer); toastTimer = setTimeout(() => el.classList.remove('on'), 6000); }
async function call(name, ...a) { const r = await window.bw[name](...a); if (r.error) throw new Error(r.error); return r.value; }
async function work(label, fn) {
  if (S.busy) return;
  S.busy = { label }; render();
  try { await fn(); } catch (e) { toast(e.message.split('\n')[0]); }
  S.busy = null; render();
}
window.bw.onProgress((p) => {
  if (!S.busy) return;
  S.busy.p = p;
  const t = document.querySelector('.wait p'), b = document.querySelector('.wait .bar');
  if (t) { t.textContent = p.label || ''; b.classList.toggle('any', !p.total); b.firstChild.style.width = p.total ? `${p.done / p.total * 100}%` : ''; }
});
const waiting = () => h('div', { className: 'wait' }, art(S.view, 170), h('h2', null, S.busy.label), h('p', null, S.busy.p?.label || ''), h('div', { className: 'bar any' }, h('i')));
const btn = (label, onclick, cls = '', more = {}) => h('button', { className: `btn ${cls}`, onclick, disabled: !!S.busy, ...more }, label);
const head = (t, sub, ...act) => h('header', null, h('div', null, h('h1', null, t), sub && h('p', null, sub)), act);
const show = (i) => btn('Show', () => call('reveal', i.id), 'small', { 'aria-label': `Show ${i.name} in Finder` });

function report(r) {
  const parts = [];
  if (r.freed) parts.push(`${size(r.freed)} freed.`);
  if (r.trashed) parts.push(`${size(r.trashed)} moved to the Trash. Empty it to get the space back.`);
  if (r.failed.length) parts.push(`${count(r.failed.length, 'item')} left in place: ${r.failed[0].reason}.`);
  toast(parts.join(' ') || (r.done.length ? `${count(r.done.length, 'item')} removed.` : 'Nothing was removed.'));
}
const flat = (key) => (S.data[key] || []).flatMap((g) => g.items || g.files || [g]);
const picked = (key) => flat(key).filter((i) => S.picked.has(i.id));
function drop(key, ids) {
  const gone = new Set(ids), d = S.data[key];
  if (!d) return;
  ids.forEach((i) => S.picked.delete(i));
  const keep = (a) => a.filter((i) => !gone.has(i.id));
  S.data[key] = d[0]?.items ? d.map((g) => ({ ...g, items: keep(g.items) })).filter((g) => g.items.length) : d[0]?.files ? d.map((g) => ({ ...g, files: keep(g.files) })).filter((g) => g.files.length > 1) : keep(d);
}
const remove = (key, verb = 'clean') => work('Removing', async () => {
  const r = await call(verb, picked(key).map((i) => i.id));
  if (!r) return;
  drop(key, r.done);
  if (key === 'space') S.space.items = S.space.items.filter((i) => !r.done.includes(i.id));
  if (verb === 'evict') toast(`${count(r.done.length, 'download')} removed.${r.failed.length ? ` ${r.failed.length} left in place: ${r.failed[0].reason}` : ''}`); else report(r);
});
const tick_ = (i) => h('input', { type: 'checkbox', checked: S.picked.has(i.id), 'aria-label': `Select ${i.name}`, onchange: (e) => { e.target.checked ? S.picked.add(i.id) : S.picked.delete(i.id); refoot(); } });
const row = (i, extra, box = true) => h('div', { className: 'row' }, box && tick_(i), h('div', { className: 'grow' }, h('div', { className: 'name' }, i.name), h('div', { className: 'path', title: i.path }, i.path)), extra, i.size > 0 && h('span', { className: 'num' }, size(i.size)), show(i));
let footFn = null;
function foot(key, label, verb) {
  footFn = () => { const s = picked(key); return h('div', { className: 'foot' }, h('span', { className: 'grow' }, s.length ? `${count(s.length, 'item')} selected${sum(s) ? `, ${size(sum(s))}` : ''}` : 'Nothing selected'), btn(label, () => remove(key, verb), 'main', { disabled: !s.length || !!S.busy })); };
  return footFn();
}
function refoot() { const f = document.querySelector('.foot'); if (f && footFn) f.replaceWith(footFn()); }

// ---- lists you tick and remove. Most tools are one of these.
const LISTS = {
  junk: { t: 'Cleanup', n: 'Ticked items are safe to remove. Look through the rest before you tick them.', hero: 'Clear out caches, logs, unfinished downloads, old installers and the Trash.', busy: 'Looking for junk', act: 'Remove selected' },
  virus: { t: 'Virus scan', n: 'Checks downloads, documents, apps and startup items against the ClamAV database.', hero: 'Check downloads, documents, apps and startup items against the ClamAV virus database.', busy: 'Scanning for viruses. This can take several minutes', act: 'Move to Trash', none: 'No known viruses found.' },
  privacy: { t: 'Privacy', n: 'Removing cookies signs you out of websites. Bookmarks and passwords are never touched.', hero: 'Remove browsing history, cookies, recent items and command history.', busy: 'Looking for private traces', act: 'Remove selected' },
  orphans: { t: 'Leftovers', n: 'Files whose app no longer seems to be installed. Check each name: command-line tools can appear here too.', hero: 'Find files left behind by apps you already removed.', busy: 'Looking for leftovers', act: 'Move to Trash' },
  extensions: { t: 'Extensions', n: 'Plug-ins, services and settings panes installed for your account.', hero: 'Review plug-ins, services and settings panes that apps added.', busy: 'Listing extensions', act: 'Move to Trash' },
  large: { t: 'Large and old', n: 'Files over 50 MB in your home folder.', hero: 'Find files over 50 MB, and see which ones you stopped using.', busy: 'Looking for large files', act: 'Move to Trash', age: true },
  duplicates: { t: 'Duplicates', n: 'Files with exactly the same contents. At least one copy always stays.', hero: 'Find files with exactly the same contents.', busy: 'Comparing files', act: 'Move to Trash', first: 'Oldest', pick: 'Select all but the oldest' },
  similar: { t: 'Similar photos', n: 'Pictures that look alike, outside the Photos library. The largest version comes first.', hero: 'Find near-identical pictures in your folders, such as bursts and resized copies.', busy: 'Comparing pictures', act: 'Move to Trash', first: 'Largest', pick: 'Select all but the largest' },
  downloads: { t: 'Downloads', n: 'Everything in your Downloads folder.', hero: 'Go through your Downloads folder by size and age.', busy: 'Measuring downloads', act: 'Move to Trash', age: true },
  cloud: { t: 'Cloud files', n: 'Removing a download frees space here. The file stays in iCloud and downloads again when you open it. For other services, use Show.', hero: 'Free up space from iCloud Drive files stored on this Mac, without deleting them from the cloud.', busy: 'Looking for cloud files', act: 'Remove downloads', verb: 'evict' },
};
async function load(key) {
  const r = await call(key);
  if (key === 'virus') { S.missing = !!r.missing; S.data.virus = r.missing ? null : r.items; if (r.partial) toast('Some files could not be read during the scan.'); } else S.data[key] = r;
  flat(key).forEach((i) => i.selected && S.picked.add(i.id));
}
const hero = (id, title, text, label, act, ...more) => h('div', { className: 'hero' }, art(id, 230), h('div', null, h('h1', null, title), h('p', null, text), btn(label, act, 'main big'), more));
function listView(key) {
  const L = LISTS[key], d = S.data[key], scan = () => work(L.busy, () => load(key));
  if (S.busy) return waiting();
  if (key === 'virus' && S.missing) return h('div', { className: 'notice' }, h('div', { className: 'grow' }, h('h2', null, 'ClamAV is not installed'), h('p', null, 'It is free. With Homebrew, run "brew install clamav" in Terminal, then set up and run "freshclam" to download the virus database.')), btn('Try again', scan));
  if (!d) return hero(S.view, L.t, L.hero, 'Scan', scan);
  let body;
  if (!d.length) body = h('p', null, L.none || 'Nothing found.');
  else if (d[0].items) body = d.map(category);
  else if (d[0].files) {
    body = [h('div', { className: 'tools' }, h('span', { className: 'dim' }, `Up to ${size(d.reduce((t, g) => t + sum(g.files.slice(1)), 0))} in extra copies.`), btn(L.pick, () => { d.forEach((g) => g.files.forEach((f, n) => (n ? S.picked.add(f.id) : S.picked.delete(f.id)))); render(); }, 'small'), btn('Clear selection', () => { flat(key).forEach((f) => S.picked.delete(f.id)); render(); }, 'small')),
      d.slice(0, 200).map((g) => h('div', { className: 'panel' }, key === 'similar' ? h('div', { className: 'thumbs' }, g.files.map((f) => h('label', { title: f.path }, h('img', { src: f.thumb, alt: '' }), h('span', null, tick_(f), h('div', { className: 'name' }, f.name)), h('span', { className: 'dim' }, size(f.size))))) : g.files.map((f, n) => row(f, n === 0 && h('span', { className: 'dim' }, L.first))))),
      d.length > 200 && h('p', null, `Showing the first 200 of ${d.length} sets.`)];
  } else {
    const rows = L.age ? d.filter((i) => Date.now() - i.used > S.age * 864e5) : d;
    body = [L.age && h('div', { className: 'tools' }, h('span', { className: 'dim' }, 'Not used for'), [[0, 'Any time'], [180, '6 months'], [365, '1 year']].map(([n, t]) => btn(t, () => { S.age = n; d.forEach((i) => S.picked.delete(i.id)); render(); }, 'small', { 'aria-pressed': String(S.age === n) }))),
      rows.length ? h('div', { className: 'panel' }, rows.map((i) => row(i, h('span', { className: 'dim' }, i.tag || ago(i.used)), key !== 'cloud' || i.evict))) : h('p', null, 'Nothing matches.')];
  }
  return [head(L.t, L.n, btn('Scan again', scan)), body, d.length > 0 && foot(key, L.act, L.verb)];
}
function category(c) {
  const on = c.items.filter((i) => S.picked.has(i.id)).length;
  const box = h('input', { type: 'checkbox', 'aria-label': `Select all in ${c.title}`, onclick: (e) => e.stopPropagation(), onchange: (e) => { c.items.forEach((i) => (e.target.checked && !i.running ? S.picked.add(i.id) : S.picked.delete(i.id))); c.open = det.open; render(); } });
  box.checked = on > 0 && on === c.items.length; box.indeterminate = on > 0 && on < c.items.length;
  const det = h('details', { className: 'panel', open: !!c.open, ontoggle: () => { c.open = det.open; } },
    h('summary', null, box, h('div', { className: 'grow' }, h('h2', null, c.title), c.note && h('p', null, c.note)), h('span', { className: 'num' }, size(sum(c.items))), h('span', { className: 'turn', 'aria-hidden': 'true' }, '›')),
    h('div', { className: 'list' }, c.items.map((i) => row(i, i.running && h('span', { className: 'warn' }, 'App is open')))));
  return det;
}

// ---- checkup
let live = null;
function strip() {
  const s = live; if (!s) return h('div', { className: 'strip', id: 'strip' });
  const cell = (t, v) => h('div', null, h('span', { className: 'dim' }, t), h('b', null, v));
  return h('div', { className: 'strip', id: 'strip' }, h('div', { className: 'disk' }, h('span', { className: 'dim' }, 'Disk'), h('b', null, `${size(s.disk.free)} free of ${size(s.disk.total)}`), h('div', { className: 'bar' }, h('i', { css: { width: `${(1 - s.disk.free / s.disk.total) * 100}%` } }))),
    cell('Memory', `${Math.round(s.mem.used / s.mem.total * 100)}% used`), cell('Processor', s.cpu === null ? '…' : `${Math.round(s.cpu * 100)}%`), s.battery && cell('Battery', `${s.battery.percent}%`));
}
const care = () => work('Checking your Mac', async () => {
  const errors = [];
  for (const [label, fn] of [['Looking for junk', () => load('junk')], ['Checking startup items', async () => { S.data.startup = await call('startup'); }], ['Checking for app updates', async () => { S.data.apps = await call('apps'); S.data.updates = await call('updates'); }], ['Comparing files', () => load('duplicates')]]) {
    S.busy.label = label; S.busy.p = null; render();
    try { await fn(); } catch (e) { errors.push(`${label}: ${e.message}`); }
  }
  S.cared = true;
  if (errors.length) toast(errors[0]);
});
const QUICK = ['launch', 'quicklook'];
const runCare = () => work('Removing', async () => {
  const keys = [];
  if (S.care.cleanup) keys.push('junk');
  if (S.care.clutter) { (S.data.duplicates || []).forEach((g) => g.files.forEach((f, n) => (n ? S.picked.add(f.id) : S.picked.delete(f.id)))); keys.push('duplicates'); }
  const ids = keys.flatMap((k) => picked(k).map((i) => i.id));
  if (ids.length) { const r = await call('clean', ids); if (!r) return; keys.forEach((k) => drop(k, r.done)); report(r); }
  if (S.care.performance) { S.busy.label = 'Running maintenance'; render(); await call('runTasks', QUICK); if (!ids.length) toast('Maintenance finished.'); }
});
function overview() {
  if (S.busy) return waiting();
  const note = !S.access && h('div', { className: 'notice' }, h('div', { className: 'grow' }, h('h2', null, 'Some folders are hidden from Brightwork'), h('p', null, 'Turn on Full Disk Access for it, then reopen the app. Without it, the Trash, Safari and some caches are skipped.')), btn('Open settings', () => call('openAccess')));
  if (!S.cared) return [note, hero('overview', 'Checkup', 'One scan for junk, risky startup items, app updates and duplicate files. You choose what happens next.', 'Scan', care), strip()];
  const D = S.data, flagged = (D.startup || []).filter((i) => i.level !== 'ok').length, dup = (D.duplicates || []).reduce((t, g) => t + sum(g.files.slice(1)), 0), ups = D.updates?.items.length;
  const tile = (id, title, value, text, tab, can) => h('div', { className: 'tile' }, h('div', { className: 'top' }, art(id, 34), h('h2', null, title), can && h('input', { type: 'checkbox', checked: S.care[id], 'aria-label': `Include ${title}`, onchange: (e) => { S.care[id] = e.target.checked; render(); } })), h('b', null, value), h('p', null, text), btn('Review', () => go(id, tab), 'small', { 'aria-label': `Review ${title}` }));
  const any = (S.care.cleanup && picked('junk').length) || (S.care.clutter && dup) || S.care.performance;
  return [head('Checkup', 'Ticked parts run when you press Run. You confirm before anything is removed.', btn('Scan again', care)), note, strip(),
    h('div', { className: 'tiles' }, tile('cleanup', 'Cleanup', size(sum(picked('junk'))), 'of junk that is safe to remove.', null, true), tile('clutter', 'Clutter', size(dup), 'in extra copies. The oldest of each stays.', 'duplicates', true),
      D.startup ? tile('protection', 'Protection', flagged ? count(flagged, 'item') : 'All clear', flagged ? 'worth a look among your startup items.' : 'No startup item looks suspicious.', 'startup') : tile('protection', 'Protection', 'Not checked', 'The startup items could not be read.', 'startup'),
      tile('performance', 'Performance', count(QUICK.length, 'task'), 'to refresh the "Open With" menu and Quick Look.', 'tasks', true), tile('apps', 'Applications', ups === undefined ? 'Not checked' : count(ups, 'update'), 'available for your apps.', 'updates')),
    h('div', { className: 'foot' }, h('span', { className: 'grow dim' }, any ? '' : 'Tick at least one part to run it.'), btn('Run', runCare, 'main big', { disabled: !any }))];
}

// ---- the remaining tools
function startup() {
  const d = S.data.startup, scan = () => work('Checking startup items', async () => { S.data.startup = await call('startup'); });
  if (S.busy) return waiting();
  if (!d) return hero('protection', 'Startup items', 'See what starts by itself, and spot common signs of adware.', 'Scan', scan);
  const kinds = { user: 'Your account', shared: 'All accounts', system: 'System service' };
  return [head('Startup items', 'Checked for common signs of adware. Use the virus scan for known malware.', btn('Login items in Settings', () => call('openLogin')), btn('Scan again', scan)),
    d.length ? h('div', { className: 'panel' }, d.map((i) => h('div', { className: 'row' }, h('div', { className: 'grow' }, h('div', { className: 'name' }, i.label), h('div', { className: 'path', title: i.program }, i.program || i.file), i.why && h('div', { className: i.level }, i.why)), h('span', { className: 'dim' }, `${kinds[i.kind]}${i.enabled ? '' : ', off'}`),
      btn(i.enabled ? 'Turn off' : 'Turn on', async () => { try { i.enabled = await call('toggle', i.id, !i.enabled); render(); } catch (e) { toast(e.message); } }, 'small', { 'aria-label': `${i.enabled ? 'Turn off' : 'Turn on'} ${i.label}` }),
      i.kind === 'user' && btn('Remove', () => work('Removing', async () => { const r = await call('clean', [i.id]); if (r) { drop('startup', r.done); report(r); } }), 'small', { 'aria-label': `Remove ${i.label}` }), show({ ...i, name: i.label })))) : h('p', null, 'Nothing starts by itself.')];
}
function permissions() {
  const d = S.data.permissions, scan = () => work('Reading permissions', async () => { S.data.permissions = await call('permissions'); });
  if (S.busy) return waiting();
  if (!d) return hero('protection', 'App permissions', 'See which apps can use your camera, microphone, screen and folders.', 'Scan', scan);
  return [head('App permissions', 'Revoked apps have to ask again.', btn('Scan again', scan)), d.length ? h('div', { className: 'panel' }, d.map((g) => h('div', { className: 'row' }, h('div', { className: 'grow name' }, g.client), h('span', { className: 'dim' }, g.title), btn('Revoke', () => work('Revoking', async () => { if (await call('revoke', g.service, g.client)) S.data.permissions = d.filter((x) => x !== g); }), 'small', { 'aria-label': `Revoke ${g.title} from ${g.client}` })))) : h('p', null, 'No app has been given special access.')];
}
function tasks() {
  if (S.busy) return waiting();
  footFn = () => h('div', { className: 'foot' }, h('span', { className: 'grow' }, S.chosen.size ? `${count(S.chosen.size, 'task')} selected` : 'Nothing selected'), btn('Run selected', () => work('Running maintenance', async () => { await call('runTasks', [...S.chosen]); toast(`${count(S.chosen.size, 'task')} finished.`); S.chosen.clear(); }), 'main', { disabled: !S.chosen.size }));
  return [head('Maintenance', 'One-off fixes for specific problems. You type your password once for all of them.'),
    h('div', { className: 'panel' }, S.tasks.map((t) => h('label', { className: 'row' }, h('input', { type: 'checkbox', checked: S.chosen.has(t.id), onchange: (e) => { e.target.checked ? S.chosen.add(t.id) : S.chosen.delete(t.id); refoot(); } }), h('div', { className: 'grow' }, h('h2', null, t.title), h('p', null, t.note)), t.admin && h('span', { className: 'dim' }, 'Needs password')))), footFn()];
}
const procs = () => h('div', { className: 'panel', id: 'procs' }, (S.procs || []).map((p) => h('div', { className: 'row' }, h('div', { className: 'grow name' }, p.name), h('span', { className: 'num dim' }, `${p.cpu.toFixed(0)}% CPU`), h('span', { className: 'num' }, size(p.mem)))));
const activity = () => [head('Activity', 'What uses the most memory right now.', btn('Open Activity Monitor', () => call('openMonitor'))), strip(), procs()];
const listApps = () => work('Listing apps', async () => { S.data.apps = await call('apps'); });
function uninstall() {
  if (S.busy) return waiting();
  if (S.app) {
    const a = S.app, sel = () => a.extra.filter((i) => S.picked.has(i.id)).map((i) => i.id);
    const act = (label, verb) => work(label, async () => { const r = await call(verb, a.id, sel()); if (!r) return; if (r.done.includes(a.id)) { drop('apps', [a.id]); S.app = null; } else a.extra = a.extra.filter((i) => !r.done.includes(i.id)); report(r); });
    return [head(`Uninstall ${a.name}`, 'Everything ticked moves to the Trash. Files matched only by name start unticked, because another app could share them.', btn('Back', () => { S.app = null; render(); })),
      h('div', { className: 'panel' }, row(a, null, false), a.extra.map((i) => row(i, h('span', { className: 'dim' }, i.place)))),
      h('div', { className: 'foot' }, h('span', { className: 'grow dim' }, 'Reset keeps the app and removes only the ticked files.'), btn('Reset app', () => act('Resetting', 'resetApp')), btn('Uninstall', () => act('Uninstalling', 'uninstall'), 'main'))];
  }
  if (!S.data.apps) return hero('apps', 'Uninstaller', 'Remove apps together with the settings and caches they leave behind.', 'List apps', listApps);
  const list = h('div', { className: 'panel' });
  const fill = () => {
    const rows = S.data.apps.filter((a) => a.name.toLowerCase().includes(S.q.toLowerCase()) && (S.filter !== 'unused' || (a.used && Date.now() - a.used > 180 * 864e5)) && (S.filter !== 'old' || a.note));
    list.replaceChildren(...(rows.length ? rows.map((a) => h('div', { className: 'row' }, h('div', { className: 'grow' }, h('div', { className: 'name' }, a.name), h('div', { className: 'path' }, [a.version && `Version ${a.version}`, a.bundle].filter(Boolean).join(', '))), a.note && h('span', { className: 'warn' }, a.note), h('span', { className: 'dim' }, ago(a.used)), h('span', { className: 'num' }, size(a.size)),
      btn('Uninstall…', () => work(`Finding files of ${a.name}`, async () => { const extra = await call('leftovers', a.id); extra.forEach((i) => i.selected && S.picked.add(i.id)); S.app = { ...a, extra }; }), 'small', { 'aria-label': `Uninstall ${a.name}` }))) : [h('div', { className: 'row dim' }, 'No apps match.')]));
  };
  fill();
  return [head('Uninstaller', 'Apple\'s own apps are left out.', btn('Scan again', listApps)), h('div', { className: 'tools' }, h('input', { type: 'search', placeholder: 'Filter by name', 'aria-label': 'Filter apps by name', value: S.q, oninput: (e) => { S.q = e.target.value; fill(); } }), [['all', 'All'], ['unused', 'Unused for 6 months'], ['old', 'Outdated format']].map(([k, t]) => btn(t, () => { S.filter = k; render(); }, 'small', { 'aria-pressed': String(S.filter === k) }))), list];
}
function updates() {
  const d = S.data.updates, scan = () => work('Checking for updates', async () => { S.data.updates = await call('updates'); });
  if (S.busy) return waiting();
  if (!d) return hero('apps', 'Updates', 'Compare your apps with the newest releases. This asks the App Store and each developer\'s own update server.', 'Check for updates', scan);
  const label = { store: 'Open App Store', app: 'Open app to update', brew: 'Update' };
  return [head('Updates', d.unchecked ? `${count(d.unchecked, 'app')} could not be checked, because no public update feed answered.` : null, btn('Check again', scan)), d.items.length ? h('div', { className: 'panel' }, d.items.map((u) => h('div', { className: 'row' }, h('div', { className: 'grow name' }, u.name), h('span', { className: 'dim' }, `${u.from} to ${u.to}`), btn(label[u.kind], () => work(`Updating ${u.name}`, async () => { if (await call('update', u)) { d.items = d.items.filter((x) => x !== u); toast(`${u.name} is up to date.`); } }), 'small', { 'aria-label': `${label[u.kind]}: ${u.name}` })))) : h('p', null, 'Every app that could be checked is up to date.')];
}
// Squarified treemap: each strip is filled while its tiles keep getting closer to square.
function layout(items, W, H) {
  const out = [], total = sum(items); let x = 0, y = 0, w = W, hh = H, rest = items.map((i) => ({ i, a: i.size / total * W * H }));
  while (rest.length) {
    const side = Math.min(w, hh); let n = 1, best = Infinity;
    const worst = (r) => { const k = r.reduce((t, c) => t + c.a, 0) / side; return Math.max(...r.map((c) => Math.max(k * k / c.a, c.a / k / k))); };
    for (let k = 1; k <= rest.length; k++) { const q = worst(rest.slice(0, k)); if (q > best) break; best = q; n = k; }
    const r = rest.slice(0, n), k = r.reduce((t, c) => t + c.a, 0) / side; let p = 0;
    for (const c of r) { const l = c.a / k; out.push(w >= hh ? { i: c.i, x, y: y + p, w: k, h: l } : { i: c.i, x: x + p, y, w: l, h: k }); p += l; }
    if (w >= hh) { x += k; w -= k; } else { y += k; hh -= k; }
    rest = rest.slice(n);
  }
  return out;
}
function space() {
  const s = S.space, open = (p) => work('Measuring folders', async () => { S.space = await call('space', p); S.data.space = S.space.items.filter((i) => i.id); });
  if (S.busy) return waiting();
  if (!s) return hero('space', 'Space map', 'See which folders take up the room, then open them one level at a time.', 'Map my home folder', () => open(), h('div', { css: { 'margin-top': '10px' } }, btn('Map the whole disk', () => open('/'))));
  const map = () => h('div', { className: 'map' }, layout(s.items.slice(0, 24), 100, 36).map((t, n) => h('button', { title: `${t.i.name}, ${size(t.i.size)}`, 'aria-label': `${t.i.name}, ${size(t.i.size)}`, onclick: () => (t.i.dir ? open(t.i.path) : call('revealPath', t.i.path)), css: { left: `${t.x}%`, top: `${t.y / 0.36}%`, width: `${t.w}%`, height: `${t.h / 0.36}%`, '--c': `hsl(${174 - n * 2} 45% ${Math.max(17, 36 - n)}%)` } }, t.w > 8 && t.h > 5 && [h('div', { className: 'name' }, t.i.name), h('small', null, size(t.i.size))])));
  return [head('Space map', `${s.path}, ${size(s.total)}`, s.parent && btn('Up one level', () => open(s.parent)), btn('Measure again', () => open(s.path))),
    s.items.length ? [map(), h('div', { className: 'panel' }, s.items.map((i) => h('div', { className: 'row' }, i.id ? tick_(i) : h('input', { type: 'checkbox', disabled: true, 'aria-label': `${i.name} cannot be removed here` }), h('div', { className: 'grow name' }, i.name), h('span', { className: 'num' }, size(i.size)), i.dir ? btn('Open', () => open(i.path), 'small', { 'aria-label': `Open ${i.name}` }) : btn('Show', () => call('revealPath', i.path), 'small', { 'aria-label': `Show ${i.name} in Finder` })))), foot('space', 'Move to Trash')] : h('p', null, 'This folder is empty, or macOS denied access.')];
}

const L = (k) => [k, LISTS[k].t, () => listView(k)];
const VIEWS = {
  overview: ['Checkup', [['care', '', overview]]],
  cleanup: ['Cleanup', [L('junk')]],
  protection: ['Protection', [['startup', 'Startup items', startup], L('virus'), L('privacy'), ['permissions', 'App permissions', permissions]]],
  performance: ['Performance', [['tasks', 'Maintenance', tasks], ['activity', 'Activity', activity]]],
  apps: ['Applications', [['uninstall', 'Uninstaller', uninstall], ['updates', 'Updates', updates], L('orphans'), L('extensions')]],
  clutter: ['Clutter', [L('large'), L('duplicates'), L('similar'), L('downloads')]],
  space: ['Space map', [['space', '', space]]],
  cloud: ['Cloud files', [L('cloud')]],
};
function go(v, tab) { if (S.busy) return toast('Wait for the current task to finish.'); S.view = v; if (tab) S.tab[v] = tab; S.app = null; render(); $main.scrollTop = 0; tick(); }
function render() {
  document.body.dataset.view = S.view;
  document.getElementById('nav').replaceChildren(...Object.entries(VIEWS).map(([id, [t]]) => h('button', { onclick: () => go(id), 'aria-current': id === S.view ? 'page' : null }, art(id, 24), t)));
  const y = $main.scrollTop, tabs = VIEWS[S.view][1], cur = tabs.find((t) => t[0] === S.tab[S.view]) || tabs[0];
  footFn = null;
  $main.replaceChildren(...[tabs.length > 1 && h('div', { className: 'tabs' }, tabs.map(([k, t]) => btn(t, () => go(S.view, k), 'small', { 'aria-pressed': String(k === cur[0]) }))), cur[2]()].flat(9).filter(Boolean));
  $main.scrollTop = y;
}
async function tick() {
  if (document.hidden) return;
  try { live = await call('stats'); document.getElementById('strip')?.replaceWith(strip()); if (document.getElementById('procs')) { S.procs = await call('processes'); document.getElementById('procs')?.replaceWith(procs()); } } catch { /* next tick */ }
}
(async () => {
  render();
  try { [S.access, S.tasks] = await Promise.all([call('access'), call('tasks')]); } catch (e) { toast(e.message); }
  render(); await tick(); setInterval(tick, 3000);
})();
