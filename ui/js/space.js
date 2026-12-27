import { S, h, btn, size, count, sum, call, job, busy, working, intro, top, take, tick, foot, render, empty, show, date } from './lib.js';
import { line } from './art.js';
import { treemap } from './charts.js';

export function space() {
  const scan = (at, whole) => job('Measuring every folder', async () => { S.data.space = await call('spaceScan', at, whole); S.whole = whole; });
  const open = async (i) => { if (i.dir === false) return void (await call('app:reveal', i.path).catch(() => null)); S.data.space = await call('spaceView', i.path); render(); document.getElementById('main').scrollTop = 0; };
  if (busy('space/')) return working('space');
  const d = S.data.space;
  if (!d) return intro('space', 'Space map', 'Draws your folders as large as they are. One scan, then you can open every folder at once.', btn('Map my home folder', () => scan(null, false), 'go big'), btn('Map the whole disk', () => scan(null, true)));
  const mine = d.items.filter((i) => i.id), chosen = () => mine.filter((i) => S.picked.has(i.id));
  const go = async () => { const r = await take(chosen().map((i) => i.id), { verb: 'Move to Trash', title: 'Space map' }); if (r) { S.data.space = await call('spaceView', d.path); render(); } };
  const crumb = d.crumbs.map((c, n) => [n > 0 && line('chevron', 11), n === d.crumbs.length - 1 ? h('b', { css: { padding: '3px 4px' } }, c.name) : btn(c.name, () => open(c), 'text')]);
  return [
    top('Space map', `${size(d.size)} in ${count(d.files, 'file')}${d.denied && d.crumbs.length === 1 ? `. macOS kept ${count(d.denied, 'folder')} closed` : ''}`, btn(S.whole ? 'Map my home folder' : 'Map the whole disk', () => scan(null, !S.whole)), btn('Measure again', () => scan(null, S.whole))),
    h('div', { class: 'body stack' },
      h('div', { class: 'crumbs' }, crumb),
      d.items.length ? treemap(d.items, d.size, open) : empty('An empty folder'),
      d.grown.items && d.grown.items.length > 0 && h('section', null, h('h2', null, `Grown since ${date(d.grown.since)}`), h('div', { class: 'list', css: { 'margin-top': '8px' } }, d.grown.items.map((g) => h('div', { class: 'row' }, line('up'), h('div', { class: 'grow' }, h('div', { class: 'cut' }, g.name), h('div', { class: 'sub cut' }, g.short)), h('span', { class: 'num' }, `+${size(g.by)}`), btn('Open', () => open({ path: g.path }), 'small', { 'aria-label': `Open ${g.name}` }))))),
      d.items.length > 0 && h('div', { class: 'list' }, d.items.map((i) => h('div', { class: 'row' }, i.id ? tick(i.id, i.name) : h('input', { type: 'checkbox', disabled: true, title: 'This one stays. Use the other pages for settings and system folders.', 'aria-label': `${i.name} stays` }), line(i.dir ? 'folder' : 'file'), h('div', { class: 'grow cut' }, i.name), h('span', { class: 'aside' }, i.files > 1 ? count(i.files, 'file') : ''), h('span', { class: 'num' }, size(i.size)), i.dir ? btn('Open', () => open(i), 'small', { 'aria-label': `Open ${i.name}` }) : show(i.path, i.name))),
        d.rest > 0 && h('div', { class: 'row' }, h('div', { class: 'grow sub' }, 'Smaller files'), h('span', { class: 'num' }, size(d.rest)))),
      d.hidden > 1e9 && h('p', null, `Another ${size(d.hidden)} is used by macOS itself, its snapshots and folders Brightwork may not open.`)),
    mine.length > 0 && foot(() => { const c = chosen(); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'item')} chosen, ${size(sum(c))}` : 'Nothing chosen'), btn('Move to Trash', go, 'go', { disabled: !c.length })); }),
  ];
}
