// Your own files: large, copies, look-alikes, downloads and iCloud.

import { S, h, btn, size, count, sum, call, job, busy, working, intro, top, take, prune, tick, foot, chips, render, empty, show, picture, ago, state, say } from './lib.js';
import { line } from './art.js';

const KINDS = [['', 'All'], ['video', 'Videos'], ['picture', 'Pictures'], ['audio', 'Audio'], ['archive', 'Archives'], ['disk image', 'Disk images'], ['document', 'Documents'], ['model or data', 'Data'], ['folder', 'Folders'], ['other', 'Other']];
const AGES = [[0, 'Any time'], [182, 'Not for 6 months'], [365, 'Not for a year']];
const flat = (d) => (d || []).flatMap((g) => g.files || [g]);
const picked = (d) => flat(d).filter((i) => S.picked.has(i.id));

async function trash(key, title) {
  const r = await take(picked(S.data[key]).map((i) => i.id), { verb: 'Move to Trash', title });
  if (r) { S.data[key] = prune(S.data[key], r.done).filter((g) => !g.files || g.files.length > 1); render(); }
}
const ending = (key, title, ...more) => foot(() => { const c = picked(S.data[key]); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'file')} chosen, ${size(sum(c, 'free'))}` : 'Nothing chosen'), more, btn('Move to Trash', () => trash(key, title), 'go', { disabled: !c.length })); });

function plain(key, title, text, words, scan, note) {
  if (busy(`files/${key}`)) return working('files');
  const d = S.data[key];
  if (!d) return intro('files', title, text, btn('Look for files', scan, 'go big'));
  const f = S.filter[key] || { kind: '', days: 0 }, sort = S.sort[key] || 'size';
  const kinds = KINDS.filter(([k]) => !k || d.some((i) => i.kind === k));
  const rows = d.filter((i) => (!f.kind || i.kind === f.kind) && (!f.days || Date.now() / 1000 - i.used > f.days * 86400)).sort((a, b) => (sort === 'size' ? b.size - a.size : a.used - b.used));
  const set = (x) => { S.filter[key] = { ...f, ...x }; render(); };
  return [
    top(title, words, btn('Look again', scan)),
    d.length === 0 ? empty('Nothing found', note) : h('div', { class: 'body stack' },
      kinds.length > 2 && h('div', { class: 'chips' }, chips(kinds, f.kind, (k) => set({ kind: k }))),
      h('div', { class: 'chips' }, h('span', { class: 'aside' }, 'Opened'), chips(AGES, f.days, (k) => set({ days: k })), h('span', { class: 'grow' }), h('span', { class: 'aside' }, 'Sort by'), chips([['size', 'Size'], ['used', 'Longest unused']], sort, (k) => { S.sort[key] = k; render(); })),
      rows.length ? h('div', { class: 'list' }, rows.slice(0, 400).map((i) => h('label', { class: 'row' }, tick(i.id, i.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut', title: i.path }, i.path)), h('span', { class: 'aside' }, ago(i.used)), h('span', { class: 'num' }, size(i.size)), show(i.path, i.name)))) : h('p', null, 'No file matches these filters.')),
    d.length > 0 && ending(key, title),
  ];
}

export const large = () => plain('large', 'Large files', 'Finds files over 50 MB in your home folder and shows when you last opened each one.', 'Files over 50 MB, wherever they are in your home folder.', () => job('Looking for large files', async () => { S.data.large = await call('large', 50e6); }), 'No file in your home folder is larger than 50 MB.');
export const downloads = () => plain('downloads', 'Downloads', 'Shows everything in your Downloads folder by size and age.', 'Everything in your Downloads folder.', () => job('Measuring your downloads', async () => { S.data.downloads = await call('downloads'); }), 'Your Downloads folder is empty.');

export function duplicates() {
  const scan = () => job('Looking for copies', async () => { S.data.duplicates = await call('duplicates', 1e6); });
  if (busy('files/duplicates') || busy('remove') && S.page === 'files') return working('files');
  const d = S.data.duplicates;
  if (!d) return intro('files', 'Duplicates', 'Finds files with exactly the same contents. You can remove the extra copies, or merge them: every file stays where it is, but the contents are stored only once.', btn('Look for copies', scan, 'go big'));
  if (!d.length) return [top('Duplicates', null, btn('Look again', scan)), empty('No copies', 'Every file over 1 MB in your home folder exists once.')];
  const extras = d.filter((g) => !g.shared).flatMap((g) => g.files.slice(1));
  const merge = async () => {
    const chosen = picked(d).map((i) => i.id);
    let pairs;
    try { pairs = await call('asMerge', chosen); } catch (e) { return void say(e.message); }
    const r = await take(pairs.map((p) => p[1]), { verb: 'Merge', title: 'Merged copies' });
    if (!r) return;
    // A file has another number for the merge. Take the files behind those that worked off the list.
    const done = pairs.filter((p) => r.done.includes(p[1])).map((p) => p[0]);
    done.forEach((i) => S.picked.delete(i));
    S.data.duplicates = prune(S.data.duplicates, done).filter((g) => g.files.length > 1);
    render();
  };
  return [
    top('Duplicates', `${size(sum(d, 'extra'))} in extra copies. The first file of each set looks like the original.`, btn('Look again', scan)),
    h('div', { class: 'body stack' },
      h('div', { class: 'chips' }, btn('Tick all extra copies', () => { extras.forEach((i) => S.picked.add(i.id)); d.forEach((g) => S.picked.delete(g.files[0].id)); render(); }, 'small'), btn('Untick all', () => { flat(d).forEach((i) => S.picked.delete(i.id)); render(); }, 'small')),
      d.slice(0, 200).map((g) => h('div', { class: 'list' }, g.shared && h('div', { class: 'row lead' }, state('ok', 'These already share their storage. Removing one frees nothing.')),
        g.files.map((f, n) => h('label', { class: 'row' }, tick(f.id, f.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, f.name), h('div', { class: 'sub cut', title: f.path }, f.path)), n === 0 && h('span', { class: 'aside' }, 'Probably the original'), h('span', { class: 'num' }, size(f.size)), show(f.path, f.name))))),
      d.length > 200 && h('p', null, `These are the 200 largest of ${d.length} sets.`)),
    ending('duplicates', 'Duplicates', btn('Merge', merge, '', { disabled: !picked(d).length, title: 'Keeps every file where it is and stores the contents once' })),
  ];
}

export function similar() {
  const scan = () => job('Comparing pictures', async () => { const r = await call('similar'); S.data.similar = r.groups; S.left = r.left; });
  if (busy('files/similar')) return working('files');
  const d = S.data.similar;
  if (!d) return intro('files', 'Similar pictures', 'Finds pictures that look alike, such as bursts and smaller copies. Pictures inside the Photos app are not part of it.', btn('Compare pictures', scan, 'go big'));
  if (!d.length) return [top('Similar pictures', null, btn('Look again', scan)), empty('No look-alikes', 'No two pictures in your folders look the same.')];
  return [
    top('Similar pictures', 'The first picture of each set has the most detail. Ticked ones move to the Trash.', btn('Look again', scan)),
    h('div', { class: 'body stack' },
      h('div', { class: 'chips' }, btn('Tick all but the best', () => { d.forEach((g) => g.files.forEach((f, n) => (n ? S.picked.add(f.id) : S.picked.delete(f.id)))); render(); }, 'small'), btn('Untick all', () => { flat(d).forEach((i) => S.picked.delete(i.id)); render(); }, 'small')),
      d.slice(0, 120).map((g) => h('div', { class: 'list thumbs' }, g.files.map((f, n) => h('label', { title: f.path }, picture(f.file), h('span', { class: 'line2' }, tick(f.id, f.name), h('span', { class: 'cut' }, f.name)), h('div', { class: 'aside' }, `${f.pixels}, ${size(f.size)}${n ? '' : ', best'}`))))),
      S.left > 0 && h('p', null, `The ${S.left} oldest pictures were not compared.`)),
    ending('similar', 'Similar pictures'),
  ];
}

export function cloud() {
  const scan = () => job('Looking for cloud files', async () => { S.data.cloud = await call('cloud'); });
  if (busy('files/cloud')) return working('files');
  const d = S.data.cloud;
  if (!d) return intro('files', 'iCloud downloads', 'Files in iCloud Drive that also take up space here. Removing the download keeps the file in iCloud; it comes back when you open it.', btn('Look for files', scan, 'go big'));
  if (!d.length) return [top('iCloud downloads', null, btn('Look again', scan)), empty('Nothing stored twice', 'No large file from iCloud or another service is kept on this Mac.')];
  const go = async () => { const r = await take(picked(d).map((i) => i.id), { verb: 'Remove download', title: 'iCloud downloads' }); if (r) { S.data.cloud = prune(d, r.done); render(); } };
  return [
    top('iCloud downloads', 'Files of other services can only be managed in their own app.', btn('Look again', scan)),
    h('div', { class: 'body' }, h('div', { class: 'list' }, d.map((i) => h('label', { class: 'row' }, i.can ? tick(i.id, i.name) : h('input', { type: 'checkbox', disabled: true, 'aria-label': `${i.name} is managed by ${i.tag}` }), h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut' }, i.path)), h('span', { class: 'aside' }, i.tag), h('span', { class: 'aside' }, ago(i.used)), h('span', { class: 'num' }, size(i.size)), show(i.path, i.name))))),
    foot(() => { const c = picked(d); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'file')} chosen, ${size(sum(c))}` : 'Nothing chosen'), btn('Remove download', go, 'go', { disabled: !c.length })); }),
  ];
}
