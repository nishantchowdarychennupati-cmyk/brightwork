// Installed apps: remove them completely, update them, and clear up after ones that are gone.

import { S, h, btn, size, count, sum, call, job, busy, working, intro, top, take, prune, tick, foot, repaintFoot, chips, render, empty, face, ago, state, app, say, onEvent } from './lib.js';
import { line } from './art.js';

const DAY = 86400;
const KIND = { data: 'What the app saved', settings: 'Settings', cache: 'Caches', log: 'Logs', job: 'Helpers that run in the background', record: 'Records' };
const SURE = { 3: 'Certain', 2: 'Likely', 1: 'A guess' };
async function list() {
  await job('Listing apps', async () => { S.data.apps = await call('apps'); });
  sizes();
}
/** The names are there at once. The sizes follow one by one, and the list is sorted when all are known. */
async function sizes() {
  const mine = S.data.apps;
  if (!mine) return;
  try { new Map(await call('appSizes')).forEach((n, id) => { const a = mine.find((x) => x.id === id); if (a) a.size = n; }); } catch { /* without sizes it is still a list */ }
  if (S.data.apps === mine && S.page === 'apps' && S.tab.apps === 'uninstall' && !S.review) render();
}
onEvent((m) => {
  if (m.event !== 'size') return;
  const a = (S.data.apps || []).find((x) => x.id === m.id), el = document.querySelector(`[data-app="${m.id}"]`);
  if (a) a.size = m.size;
  if (el) el.textContent = size(m.size);
});

/** Opens the review for these apps. */
export async function review(ids) {
  await job('Finding everything that belongs to it', async () => {
    const v = await call('leftovers', ids);
    v.forEach((a) => { a.files.forEach((f) => (f.tick ? S.picked.add(f.id) : S.picked.delete(f.id))); });
    S.review = v;
  }, 'apps/uninstall');
  document.getElementById('main').scrollTop = 0;
}
export async function dropped(files) {
  S.page = 'apps'; S.tab.apps = 'uninstall'; S.review = null;
  if (!S.data.apps) await list();
  const ids = (S.data.apps || []).filter((a) => files.includes(a.file)).map((a) => a.id);
  if (ids.length) await review(ids); else { render(); say('Brightwork can remove apps from your Applications folder, except the ones that belong to macOS.'); }
}
export async function gone(a) {
  S.page = 'apps'; S.tab.apps = 'uninstall';
  await job('Finding what it left behind', async () => { const v = await call('trashedLeftovers', a.bundle); v[0].file = a.path; v.forEach((x) => x.files.forEach((f) => (f.tick ? S.picked.add(f.id) : S.picked.delete(f.id)))); S.review = v; }, 'apps/uninstall');
}

function reviewing() {
  const v = S.review, files = v.flatMap((a) => a.files), on = () => files.filter((f) => S.picked.has(f.id));
  const back = () => { S.review = null; render(); };
  const left = v[0].gone;
  const finish = async (withApps) => {
    const ids = [...on().map((f) => f.id), ...(withApps ? v.map((a) => a.id) : [])];
    const names = v.map((a) => a.name).join(', ');
    const r = await take(ids, { verb: withApps ? 'Uninstall' : left ? 'Move to Trash' : 'Reset', title: `${withApps ? 'Uninstalled' : left ? 'Cleared up after' : 'Reset'} ${names}` });
    if (!r) return;
    S.data.apps = prune(S.data.apps, r.done);
    S.review = null;
    render();
  };
  const keep = files.filter((f) => f.kind === 'data');
  return [
    top(left ? `${v[0].name} is in the Trash` : v.length === 1 ? `Uninstall ${v[0].name}` : `Uninstall ${v.length} apps`, left ? 'It left these files behind. Everything ticked moves to the Trash too.' : v.some((a) => a.files.some((f) => /^\/Library\/(LaunchDaemons|PrivilegedHelperTools)\//.test(f.path))) ? 'Everything ticked moves to the Trash together. History can put it back, except helpers that run as administrator.' : 'Everything ticked moves to the Trash together. History can put it back.', btn('Back', back)),
    h('div', { class: 'body stack' }, v.map((a) => h('section', null,
      h('div', { css: { display: 'flex', gap: '12px', 'align-items': 'center', 'margin-bottom': '8px' } }, face(a.file, a.name, true), h('div', { class: 'grow' }, h('h2', null, a.name), h('p', null, [a.size ? size(a.size) : '', a.signer ? `made by ${a.signer}` : ''].filter(Boolean).join(', ')))),
      a.files.length === 0 ? h('p', null, 'No other files belong to it.') : h('div', { class: 'list' }, Object.keys(KIND).filter((k) => a.files.some((f) => f.kind === k)).map((k) => h('div', { class: 'group' }, h('div', { class: 'row lead', css: { 'min-height': '32px', 'padding-bottom': '0' } }, h('h3', { class: 'grow' }, KIND[k])),
        a.files.filter((f) => f.kind === k).map((f) => h('label', { class: 'row' }, tick(f.id, f.name), h('div', { class: 'grow' }, h('div', { class: 'cut', title: f.path }, f.path), h('div', { class: 'sub' }, f.holds ? h('span', { class: 'state warn' }, line('warn', 14), `May hold ${f.holds}. Tick it only if you have them elsewhere.`) : f.why)), f.admin && h('span', { class: 'after' }, line('lock', 14), 'Password'), h('span', { class: 'aside', title: 'How sure Brightwork is that this file belongs to the app' }, SURE[f.sure]), h('span', { class: 'num' }, size(f.size)))))))))),
    foot(() => h('div', { class: 'foot' }, h('span', { class: 'grow' }, `${count(on().length, 'file')} chosen, ${size(sum(on()))}`),
      keep.length > 0 && btn(keep.some((f) => S.picked.has(f.id)) ? 'Keep what it saved' : 'Remove what it saved too', () => { const off = keep.some((f) => S.picked.has(f.id)); keep.forEach((f) => (off || f.holds ? S.picked.delete(f.id) : S.picked.add(f.id))); render(); }),
      left ? btn('Move to Trash', () => finish(false), 'go', { disabled: !on().length }) : [btn('Reset', () => finish(false), '', { disabled: !on().length, title: 'Removes the ticked files and keeps the app, so it starts like new' }), btn('Uninstall', () => finish(true), 'go')])),
  ];
}

export function uninstall() {
  if (busy('apps/uninstall')) return working('apps');
  if (S.review) return reviewing();
  const d = S.data.apps;
  if (!d) return intro('apps', 'Uninstaller', 'Removes an app together with everything it left on your Mac, and says why each file belongs to it. You can also drop an app on this window.', btn('List apps', list, 'go big'));
  const f = S.filter.apps || { q: '', show: '' }, sort = S.sort.apps || 'size', now = Date.now() / 1000;
  const tests = { unused: (a) => a.used && now - a.used > 182 * DAY, big: (a) => a.size > 1e9, store: (a) => a.from === 'App Store', brew: (a) => a.from === 'Homebrew', old: (a) => a.note };
  const names = { unused: 'Unused for 6 months', big: 'Over 1 GB', store: 'App Store', brew: 'Homebrew', old: 'Made for older Macs' };
  const box = h('div', { class: 'list' });
  const draw = () => {
    const rows = d.filter((a) => a.name.toLowerCase().includes(f.q.toLowerCase()) && (!f.show || tests[f.show](a))).sort((a, b) => (sort === 'size' ? b.size - a.size : sort === 'used' ? (a.used || 9e9) - (b.used || 9e9) : a.name.localeCompare(b.name)));
    box.replaceChildren(...(rows.length ? rows.map((a) => h('label', { class: 'row' }, tick(a.id, a.name), face(a.file, a.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, a.name), h('div', { class: 'sub cut' }, a.uninstaller ? h('span', { class: 'state warn' }, line('warn', 13), `Has drivers that only the uninstaller of ${a.uninstaller} removes`) : a.note ? h('span', { class: 'state warn' }, line('warn', 13), a.note) : [a.version && `Version ${a.version}`, a.from].filter(Boolean).join(', '))),
      a.open && h('span', { class: 'aside' }, 'Open'), h('span', { class: 'aside' }, ago(a.used)), h('span', { class: 'num', 'data-app': a.id }, a.size === null ? '…' : size(a.size)))) : [h('div', { class: 'row sub' }, 'No app matches.')]));
  };
  draw();
  const set = (x) => { S.filter.apps = Object.assign(f, x); render(); };
  const chosen = () => d.filter((a) => S.picked.has(a.id)), kinds = Object.entries(names).filter(([k]) => d.some(tests[k]));
  return [
    top('Uninstaller', 'Apps that belong to macOS are left out.', h('input', { type: 'search', placeholder: 'Find an app', 'aria-label': 'Find an app', value: f.q, oninput: (e) => { f.q = e.target.value; S.filter.apps = f; draw(); } }), btn('List again', list)),
    h('div', { class: 'body stack' }, h('div', { class: 'chips' }, kinds.length > 0 && chips([['', 'All'], ...kinds], f.show, (k) => set({ show: k })), h('span', { class: 'grow' }), h('span', { class: 'aside' }, 'Sort by'), chips([['size', 'Size'], ['used', 'Longest unused'], ['name', 'Name']], sort, (k) => { S.sort.apps = k; render(); })), box),
    foot(() => { const c = chosen(); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'app')} chosen, ${size(sum(c))}` : 'Choose the apps you want to remove'), btn('Continue', () => review(c.map((a) => a.id)), 'go', { disabled: !c.length })); }),
  ];
}

export function updates() {
  const scan = () => job('Looking for updates', async () => { S.data.updates = await call('updates'); });
  if (busy('apps/updates')) return working('apps');
  const d = S.data.updates;
  if (!d) return intro('apps', 'Updates', 'Compares your apps with the newest versions. For this Brightwork asks the App Store, each maker and Homebrew. Nothing else in Brightwork uses the internet.', btn('Look for updates', scan, 'go big'));
  const brew = d.items.filter((u) => u.kind === 'brew' || u.kind === 'tool');
  const drop = (u) => { d.items = d.items.filter((x) => x !== u); render(); };
  const up = (u) => job(`Updating ${u.name}`, async () => { await call('brewUpgrade', u.key, u.kind === 'tool'); drop(u); say(`${u.name} is now ${u.to}.`); }, 'apps/updates');
  const act = { brew: ['Update', up], tool: ['Update', up], store: ['Open App Store', (u) => app('open', `macappstore://apps.apple.com/app/id${u.key}`)], app: ['Open app to update', (u) => app('launch', u.file)], site: ['Open app', (u) => app('launch', u.file)] };
  return [
    top('Updates', `${count(d.checked, 'app')} checked.${d.unknown.length ? ` Nobody publishes the newest version of ${d.unknown.slice(0, 3).join(', ')}${d.unknown.length > 3 ? ` and ${d.unknown.length - 3} more` : ''}.` : ''}`, brew.length > 1 && btn(`Update ${brew.length} with Homebrew`, () => job('Updating', async () => { for (const u of [...brew]) { S.job.label = `Updating ${u.name}`; render(); try { await call('brewUpgrade', u.key, u.kind === 'tool'); d.items = d.items.filter((x) => x !== u); } catch (e) { say(`${u.name}: ${e.message}`); } } }, 'apps/updates')), btn('Look again', scan)),
    h('div', { class: 'body' }, d.items.length ? h('div', { class: 'list' }, d.items.map((u) => h('div', { class: 'row' }, face(u.file, u.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, u.name), h('div', { class: 'sub' }, `${u.from || '?'}, newest is ${u.to}`)), u.notes && btn('What is new', () => app('open', u.notes), 'text'), u.home && btn('Website', () => app('open', u.home), 'text', { 'aria-label': `Website of ${u.name}` }), btn(act[u.kind][0], () => act[u.kind][1](u), 'small', { 'aria-label': `${act[u.kind][0]}: ${u.name}` })))) : empty('Everything is up to date', 'Of the apps that could be checked.')),
  ];
}

export function leftovers() {
  const scan = () => job('Looking for leftovers', async () => { S.data.orphans = await call('orphans'); });
  if (busy('apps/leftovers')) return working('apps');
  const d = S.data.orphans;
  if (!d) return intro('apps', 'Leftovers', 'Finds files of apps you removed earlier. Brightwork only lists what no installed app of the same maker could still use.', btn('Look for leftovers', scan, 'go big'));
  if (!d.length) return [top('Leftovers', null, btn('Look again', scan)), empty('No leftovers', 'Every settings folder belongs to an app that is still here.')];
  const all = d.flatMap((g) => g.files), sure = all.filter((f) => f.sure === 3), picked = () => all.filter((f) => S.picked.has(f.id));
  const go = async () => { const r = await take(picked().map((f) => f.id), { verb: 'Move to Trash', title: 'Leftovers' }); if (r) { S.data.orphans = prune(d, r.done); render(); } };
  return [
    top('Leftovers', 'A command-line tool can look like a removed app, so look at each name.', btn('Look again', scan)),
    h('div', { class: 'body stack' },
      sure.length > 0 && h('div', { class: 'chips' }, btn(`Tick ${count(sure.length, 'file')} nobody changed for two months`, () => { sure.forEach((f) => S.picked.add(f.id)); render(); }, 'small'), btn('Untick all', () => { all.forEach((f) => S.picked.delete(f.id)); render(); }, 'small')),
      d.map((g) => h('div', { class: 'list' }, h('div', { class: 'row lead' }, h('h3', { class: 'grow' }, g.name), h('span', { class: 'num' }, size(sum(g.files)))),
        g.files.map((f) => h('label', { class: 'row' }, tick(f.id, f.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, f.path), h('div', { class: 'sub' }, f.sure === 1 ? h('span', { class: 'state warn' }, line('warn', 14), 'Changed lately, so something may still use it') : `Last changed ${ago(f.changed).toLowerCase()}`)), h('span', { class: 'aside' }, f.place), h('span', { class: 'num' }, size(f.size))))))),
    foot(() => { const c = picked(); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'file')} chosen, ${size(sum(c))}` : 'Nothing chosen'), btn('Move to Trash', go, 'go', { disabled: !c.length })); }),
  ];
}

export function extensions() {
  const scan = () => job('Listing plug-ins', async () => { S.data.extensions = await call('extensions'); });
  if (busy('apps/extensions')) return working('apps');
  const d = S.data.extensions;
  if (!d) return intro('apps', 'Plug-ins', 'Lists what apps added to macOS: audio plug-ins, settings panes, screen savers, services and previews.', btn('List plug-ins', scan, 'go big'));
  if (!d.length) return [top('Plug-ins', null, btn('List again', scan)), empty('No plug-ins', 'No app added anything to macOS.')];
  const picked = () => d.filter((f) => S.picked.has(f.id));
  const go = async () => { const r = await take(picked().map((f) => f.id), { verb: 'Move to Trash', title: 'Plug-ins' }); if (r) { S.data.extensions = prune(d, r.done); render(); } };
  return [
    top('Plug-ins', 'Removing one can break the app it belongs to.', btn('List again', scan)),
    h('div', { class: 'body' }, h('div', { class: 'list' }, d.map((f) => h('label', { class: 'row' }, tick(f.id, f.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, f.name), h('div', { class: 'sub cut' }, f.path)), f.admin && h('span', { class: 'after' }, line('lock', 14), 'Password'), h('span', { class: 'aside' }, f.tag), h('span', { class: 'num' }, size(f.size)))))),
    foot(() => { const c = picked(); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'plug-in')} chosen, ${size(sum(c))}` : 'Nothing chosen'), btn('Move to Trash', go, 'go', { disabled: !c.length })); }),
  ];
}
