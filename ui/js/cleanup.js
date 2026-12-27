// Everything that can go, by kind, and "Make room": say how much you need.

import { S, h, btn, size, count, sum, call, job, busy, working, intro, top, take, prune, tick, foot, repaintFoot, after, face, render, level, AFTER, empty, say, app, iconBtn, ago } from './lib.js';
import { line } from './art.js';
import { ready, setJunk } from './checkup.js';

const scan = () => job('Looking for things that can go', async () => setJunk(await call('junk')));
const rowsOf = () => S.data.junk.groups.flatMap((g) => g.rows);

async function clean(ids, title) {
  const r = await take(ids, { verb: 'Clean', title });
  if (r) { S.data.junk = { ...S.data.junk, groups: prune(S.data.junk.groups, r.done) }; S.data.room = null; render(); }
}

function box(row) {
  const ids = row.items.map((i) => i.id), on = ids.filter((i) => S.picked.has(i)).length;
  const b = h('input', { type: 'checkbox', 'aria-label': `Choose ${row.name}`, onchange: (e) => { ids.forEach((i) => (e.target.checked ? S.picked.add(i) : S.picked.delete(i))); render(); } });
  b.checked = on > 0 && on === ids.length;
  b.indeterminate = on > 0 && on < ids.length;
  return b;
}

function lineOf(row, g) {
  const open = S.open.has(row.key), many = row.items.length > 1 || row.items[0].note;
  return [
    h('div', { class: 'row' }, box(row), row.icon || g.id === 'apps' || g.id === 'browsers' ? face(row.icon, row.name) : null,
      h('button', { type: 'button', class: 'fold', 'aria-expanded': String(open), onclick: () => { if (open) S.open.delete(row.key); else S.open.add(row.key); render(); } },
        h('div', { class: 'grow' }, h('div', { class: 'cut' }, row.name), h('div', { class: 'sub' }, row.open ? 'Open right now. Quit it to clean it.' : row.what)), many ? line('chevron', 13) : line('chevron', 13)),
      after(row.after), h('span', { class: 'num' }, row.items.every((i) => !i.size) ? '' : size(row.size))),
    open && h('div', { class: 'more' }, row.items.slice(0, 200).map((i) => h('div', { class: 'row' }, tick(i.id, i.name, render), h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut', title: i.path }, i.note || i.path)), h('span', { class: 'num' }, i.size ? size(i.size) : ''))),
      row.items.length > 200 && h('p', { css: { padding: '8px' } }, `And ${row.items.length - 200} more.`)),
  ];
}

export function found() {
  if (busy('cleanup/found')) return working('cleanup');
  if (!S.data.junk) return intro('cleanup', 'Cleanup', 'Finds caches, logs, old installers, forgotten build folders and more. Each entry says what it is and what happens when it goes.', btn('Look for files', scan, 'go big'));
  const gs = S.data.junk.groups;
  if (!gs.length) return [top('Cleanup', 'Nothing left that can go.', btn('Look again', scan))];
  const now = gs.find((g) => g.id === S.group) || gs[0], max = Math.max(...gs.map((g) => g.size));
  const chosen = (g) => sum(g.rows.flatMap((r) => r.items).filter((i) => S.picked.has(i.id)));
  const all = now.rows.flatMap((r) => r.items);
  return [
    top('Cleanup', 'What nobody misses is already ticked. Sizes are what your disk really gets back.', btn('Look again', scan)),
    h('div', { class: 'body split' },
      h('div', { class: 'pickers' }, gs.map((g) => { const c = chosen(g); return h('button', { type: 'button', 'aria-current': g === now ? 'true' : null, onclick: () => { S.group = g.id; render(); document.getElementById('main').scrollTop = 0; } }, h('span', { css: { color: c ? 'var(--brass-lit)' : 'var(--dim)', opacity: c ? 1 : 0.35 } }, line('ok', 14)), h('span', { class: 'cut' }, g.title), h('span', { class: 'num' }, size(g.size)), level(g.size / max)); })),
      h('section', null,
        h('div', { css: { display: 'flex', 'align-items': 'flex-end', gap: '12px', 'margin-bottom': '10px' } }, h('div', { class: 'grow' }, h('h2', null, now.title), h('p', null, now.note)),
          btn(all.every((i) => S.picked.has(i.id)) ? 'Untick all' : 'Tick all', () => { const on = !all.every((i) => S.picked.has(i.id)); now.rows.forEach((r) => r.items.forEach((i) => (on && !r.open ? S.picked.add(i.id) : S.picked.delete(i.id)))); render(); }, 'text')),
        h('div', { class: 'list' }, now.rows.slice(0, 300).map((r) => h('div', { class: 'group' }, lineOf(r, now)))))),
    foot(() => { const c = ready(); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'item')} chosen, ${size(sum(c))}` : 'Nothing chosen'), btn('Clean', () => clean(ready().map((i) => i.id), 'Cleanup'), 'go', { disabled: !c.length })); }),
  ];
}

export function room() {
  if (busy('cleanup/room')) return working('cleanup');
  const go = () => job('Looking for things that can go', async () => { setJunk(await call('junk')); await plan(S.goal || 20e9); });
  const plan = async (n) => { S.goal = n; S.data.room = await call('room', n); };
  if (!S.data.junk) return intro('cleanup', 'Make room', 'Say how much space you need. Brightwork picks what you would miss least and stops when there is enough.', btn('Look for files', go, 'go big'));
  if (!S.data.room) { plan(S.goal || 20e9).then(render); return top('Make room'); }
  const r = S.data.room, L = S.live, by = {};
  r.picked.forEach((p) => { (by[p.after] = by[p.after] || []).push(p); });
  const gb = Math.round((S.goal || 20e9) / 1e9), most = Math.max(5, Math.ceil(r.reach / 1e9));
  const set = async (v) => { await plan(Math.max(1, Math.min(9999, v || 1)) * 1e9); render(); };
  return [
    top('Make room', 'Brightwork starts with what comes back by itself, then takes what you have not used for the longest time.', btn('Look again', go)),
    h('div', { class: 'body stack' },
      h('div', { css: { display: 'flex', gap: '26px', 'align-items': 'center', 'flex-wrap': 'wrap' } }, h('label', { class: 'amount' }, h('span', null, 'I need'), h('input', { type: 'number', min: 1, max: 9999, value: gb, onchange: (e) => set(+e.target.value) }), h('span', null, 'GB')),
        h('input', { type: 'range', min: 1, max: most, value: Math.min(gb, most), 'aria-label': 'Gigabytes needed', css: { flex: 1, 'min-width': '180px' }, onchange: (e) => set(+e.target.value) }), h('p', null, `Up to ${size(r.reach)} without touching your own files`)),
      !r.enough && h('div', { class: 'note' }, h('p', null, `That is ${size(r.total)}. For the other ${size(r.goal - r.total)} you have to decide yourself:`)),
      !r.enough && r.ask.length > 0 && h('div', { class: 'list' }, r.ask.map((a) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, a.name), h('div', { class: 'sub cut' }, a.what)), after(a.after), h('span', { class: 'num' }, size(a.size)), btn('Look', () => { S.group = S.data.junk.groups.find((g) => g.rows.some((x) => x.key === a.key))?.id; S.open.add(a.key); S.tab.cleanup = 'found'; render(); }, 'small', { 'aria-label': `Look at ${a.name}` })))),
      Object.entries(by).map(([k, v]) => h('section', null, h('div', { css: { display: 'flex', gap: '8px', 'align-items': 'center', margin: '4px 0 8px' } }, line(k), h('h2', { class: 'grow' }, AFTER[k]), h('span', { class: 'num' }, size(sum(v)))),
        h('div', { class: 'list' }, v.map((p) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, p.name), h('div', { class: 'sub cut' }, p.what)), h('span', { class: 'num' }, size(p.size))))))),
      !r.picked.length && empty('Nothing that can go', 'There are no caches or old downloads left.')),
    foot(() => h('div', { class: 'foot' }, h('span', { class: 'grow' }, `${size(r.total)} chosen${L ? `, ${size(L.disk.free + r.total)} free afterwards` : ''}`), btn('Clean', () => clean(r.picked.flatMap((p) => p.ids), `Make room: ${gb} GB`), 'go', { disabled: !r.picked.length }))),
  ];
}
