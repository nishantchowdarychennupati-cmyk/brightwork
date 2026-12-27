// History and settings.

import { S, h, btn, size, count, call, job, top, render, empty, time, app, say, chips, state, refresh, after, iconBtn } from './lib.js';
import { line, emblem } from './art.js';
import { trend } from './charts.js';

export function history() {
  const d = S.data.history;
  if (!d) { Promise.all([call('history'), call('trend')]).then(([v, t]) => { S.data.history = v; S.trend = t; render(); }); return top('History'); }
  const back = async (r, i) => {
    try { const x = await call('putBack', r.id, i); say(x.problem ? `${count(x.back, 'item')} put back. ${x.problem}.` : `${count(x.back, 'item')} put back.`); } catch (e) { say(e.message); }
    S.data.history = null;
    refresh();
  };
  const HOW = { clear: 'Deleted', trash: 'In the Trash', admin: 'In the Trash', tool: 'Removed', evict: 'Only in iCloud', merge: 'Merged' };
  const days = (S.trend && S.trend.days) || [];
  return [
    top('History', d.items.length ? `${size(d.total)} removed so far. What is still in the Trash can go back to its old place.` : 'Everything you remove is written down here.'),
    h('div', { class: 'body stack' },
      h('section', null, h('h2', { css: { 'margin-bottom': '8px' } }, 'Free space'), days.length >= 3 ? trend(days) : h('p', null, 'Brightwork notes your free space once a day. A curve appears here after three days.')),
      d.items.length > 0 && h('h2', null, 'What you removed'),
      d.items.map((r) => { const open = S.open.has(r.id); return h('div', { class: 'list' }, h('div', { class: 'row' }, h('button', { type: 'button', class: 'fold', 'aria-expanded': String(open), onclick: () => { if (open) S.open.delete(r.id); else S.open.add(r.id); render(); } }, line('chevron', 13), h('div', { class: 'grow' }, h('div', { class: 'cut' }, r.title || 'Cleanup'), h('div', { class: 'sub' }, `${time(r.time)}, ${count(r.count, 'item')}`))), h('span', { class: 'num' }, size(r.freed + r.trashed)), r.can > 0 && btn('Put back', () => back(r, null), 'small', { 'aria-label': `Put back everything from ${r.title}` })),
        open && h('div', { class: 'more' }, r.items.slice(0, 300).map((i, n) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut' }, i.path)), h('span', { class: 'aside' }, i.restored ? 'Put back' : i.trash && !i.back ? 'No longer in the Trash' : HOW[i.method]), h('span', { class: 'num' }, i.size ? size(i.size) : ''), i.back && btn('Put back', () => back(r, n), 'small', { 'aria-label': `Put back ${i.name}` }))))); })),
  ];
}

const set = async (v) => { try { S.settings = await call('setSettings', v); app('changed'); } catch (e) { say(e.message); } render(); };
const line2 = (title, text, ...control) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', null, title), text && h('div', { class: 'sub' }, text)), control);
const flip = (on, name, f) => h('input', { type: 'checkbox', class: 'switch', checked: on, 'aria-label': name, onchange: (e) => f(e.target.checked) });

/** What the self-test found, as text to send to somebody. It names no files of yours. */
const report = (t) => [`Brightwork ${t.version} on ${t.mac}`, ...t.checks.map((c) => `${c.ok ? 'ok  ' : 'FAIL'} ${c.name}: ${c.say}`), `Full Disk Access: ${S.access ? 'on' : 'off'}`].join('\n');
function tested() {
  const t = S.test, open = S.open.has('selftest');
  if (!t) return h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', null, 'Self-test'), h('div', { class: 'sub' }, 'Running…')));
  const good = t.checks.filter((c) => c.ok).length;
  return h('div', { class: 'group' }, h('div', { class: 'row' }, state(t.ok ? 'ok' : 'bad', ''),
    h('button', { type: 'button', class: 'fold', 'aria-expanded': String(open), onclick: () => { if (open) S.open.delete('selftest'); else S.open.add('selftest'); render(); } }, h('div', { class: 'grow' }, h('div', null, `Self-test: ${good} of ${t.checks.length} checks passed`), h('div', { class: 'sub' }, t.ok ? 'At every start Brightwork tries out on its own files that it works correctly on this Mac.' : 'Nothing can be removed until every check passes. The report helps to find out why.')), line('chevron', 13)),
    btn('Copy report', async () => { await app('copy', report(t)); say('The report is copied. It contains no names of your files.'); }, 'small')),
  open && h('div', { class: 'more' }, t.checks.map((c) => h('div', { class: 'row' }, state(c.ok ? 'ok' : 'bad', ''), h('div', { class: 'grow' }, c.name), h('span', { class: 'aside', css: { 'white-space': 'normal' } }, c.say)))));
}

export function settings() {
  const s = S.settings;
  return [
    top('Settings'),
    h('div', { class: 'body stack', css: { 'max-width': '760px' } },
      h('div', { class: 'list' }, h('div', { class: 'row' }, state(S.access ? 'ok' : 'warn', ''), h('div', { class: 'grow' }, h('div', null, 'Full Disk Access'), h('div', { class: 'sub' }, S.access ? 'Brightwork can see the Trash, Safari and Mail.' : 'Turn on Brightwork in the list that opens, then come back and restart Brightwork.')), S.access ? null : [btn('Open the list', () => app('settings', 'access'), 'go'), btn('Restart Brightwork', () => app('restart'))]), tested()),
      h('h2', null, 'Leave these alone'), h('p', null, 'Brightwork never offers or removes these folders and what is in them.'),
      h('div', { class: 'list' }, (s.exclusions || []).map((x) => h('div', { class: 'row' }, line('folder'), h('div', { class: 'grow cut' }, x), iconBtn('close', `Stop protecting ${x}`, () => set({ exclusions: s.exclusions.filter((y) => y !== x) })))), h('div', { class: 'row' }, h('div', { class: 'grow sub' }, (s.exclusions || []).length ? '' : 'No folders yet.'), btn('Add a folder', async () => { const p = await app('choose'); if (p) set({ exclusions: [...s.exclusions, p] }); }, 'small'))),
      h('h2', null, 'Cleaning'),
      h('div', { class: 'list' },
        line2('Time to undo', 'Deleted caches wait this long before their space is given back.', chips([[30, '30 s'], [60, '1 min'], [300, '5 min'], [1800, '30 min']], s.undo_seconds, (v) => set({ undo_seconds: v }))),
        line2('Remind me', 'Once a week Brightwork looks how much can go. It never cleans by itself.', chips([[0, 'Never'], [2, 'From 2 GB'], [5, 'From 5 GB'], [20, 'From 20 GB']], s.remind_gb, (v) => set({ remind_gb: v }))),
        line2('Watch the Trash', 'When you drag an app to the Trash, Brightwork offers to clear up what it left behind.', flip(s.watch_trash, 'Watch the Trash', (v) => set({ watch_trash: v }))),
        line2('Project folders', 'Where else to look for old projects.', (s.projects || []).map((p) => h('button', { type: 'button', class: 'chip', onclick: () => set({ projects: s.projects.filter((x) => x !== p) }), title: `Stop looking in ${p}` }, p.split('/').pop())), btn('Add a folder', async () => { const p = await app('choose'); if (p) set({ projects: [...s.projects, p] }); }, 'small'))),
      h('h2', null, 'Menu bar'),
      h('div', { class: 'list' }, line2('Show beside the icon', null, chips([['disk', 'Free space'], ['cpu', 'Processor'], ['memory', 'Memory'], ['network', 'Network'], ['icon', 'Nothing']], s.menu, (v) => set({ menu: v }))), line2('Open at login', 'Only the menu bar icon. The window stays closed.', flip(S.info.login, 'Open at login', async (v) => { S.info.login = await app('login', v); render(); }))),
      h('div', { css: { display: 'flex', gap: '14px', 'align-items': 'center', padding: '14px 0' } }, emblem('checkup', 44), h('p', null, `Brightwork ${S.info.version || ''}. It works on this Mac only. The one thing it asks the internet for is the newest version of your apps, and only when you look for updates.`))),
  ];
}

export function welcome() {
  const go = async () => { await set({ welcomed: true }); };
  if (S.info.place === false) return h('div', { class: 'intro' }, emblem('apps', 200), h('div', null, h('h1', null, 'One step first'), h('p', null, 'Drag Brightwork onto the Applications folder, eject the disk image and open the copy there. macOS forgets the permissions of an app that runs from a disk image.'), btn('Quit', () => app('exit'), 'go big'), btn('Continue anyway', () => { S.info.place = true; render(); })));
  return h('div', { class: 'intro' }, emblem('checkup', 200), h('div', null, h('h1', null, 'Welcome aboard'),
    h('p', null, S.access ? 'Brightwork can see everything it needs. Nothing is ever removed before you have seen it and said yes.' : 'macOS hides some folders from every app, such as the Trash, Safari and Mail. Allow Brightwork to see them, so it can tell you what is there. Nothing is ever removed before you have seen it and said yes.'),
    S.access ? btn('Start', go, 'go big') : [btn('Allow access', () => app('settings', 'access'), 'go big'), btn('Later', go)],
    !S.access && h('p', { css: { 'font-size': '13px', 'margin-top': '18px' } }, 'Turn on Brightwork in the list that opens. macOS then offers to reopen it.')));
}
