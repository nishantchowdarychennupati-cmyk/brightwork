'use strict';
const path = require('path');
const fs = require('fs/promises');
const { isMac, home, sys, list, exists, sizes, run, readPlist } = require('./util');
const reg = require('./registry');

const PLACES = ['Application Support', 'Caches', 'Preferences', 'Containers', 'Saved Application State', 'HTTPStorages',
  'WebKit', 'Logs', 'LaunchAgents', 'Cookies', 'Application Scripts', 'Group Containers'];
const strip = (n) => n.replace(/\.(plist|savedState|binarycookies)$/i, '');
let installed = [];

async function discover() {
  const found = [];
  const dirs = [sys('Applications'), home('Applications')];
  for (const top of dirs) {
    for (const e of await list(top)) {
      if (e.name.endsWith('.app')) found.push(path.join(top, e.name));
      else if (e.isDirectory() && !e.name.startsWith('.')) {
        for (const s of await list(path.join(top, e.name))) if (s.name.endsWith('.app')) found.push(path.join(top, e.name, s.name));
      }
    }
  }
  return found;
}

// Which processors the app was built for.
async function arch(file) {
  let fh;
  try {
    fh = await fs.open(file);
    const b = Buffer.alloc(4096);
    await fh.read(b, 0, 4096, 0);
    const cpus = [];
    if (b.readUInt32BE(0) === 0xcafebabe) for (let i = 0; i < Math.min(b.readUInt32BE(4), 20); i++) cpus.push(b.readUInt32BE(8 + i * 20));
    else if ([0xfeedfacf, 0xfeedface].includes(b.readUInt32LE(0))) cpus.push(b.readUInt32LE(4));
    if (!cpus.length || cpus.includes(0x0100000c)) return '';
    if (cpus.includes(0x01000007)) return process.arch === 'arm64' ? 'Intel only, needs Rosetta' : '';
    return cpus.includes(7) ? '32-bit, cannot run on this macOS' : '';
  } catch { return ''; } finally { await fh?.close(); }
}

async function scan(onProgress = () => {}) {
  reg.reset('apps');
  const found = await discover();
  const used = new Map();
  if (isMac && found.length) {
    const t = (await run('mdls', ['-raw', '-name', 'kMDItemLastUsedDate', '-nullMarker', '-', ...found])).split('\0');
    found.forEach((p, i) => used.set(p, Date.parse((t[i] || '').replace(/^(\S+) (\S+) \+0000$/, '$1T$2Z')) || 0));
  }
  onProgress({ label: `Measuring ${found.length} apps` });
  const sz = await sizes(found);
  const out = [];
  installed = [];
  for (const p of found) {
    const info = (await readPlist(path.join(p, 'Contents/Info.plist'))) || {};
    const bundle = info.CFBundleIdentifier || '';
    if (bundle) installed.push(bundle);
    if (/^com\.apple\./.test(bundle) || bundle === 'local.brightwork') continue;
    const name = path.basename(p, '.app');
    out.push({ id: reg.add('apps', p, { size: sz.get(p) || 0 }), name, bundle, version: String(info.CFBundleShortVersionString || ''),
      path: p, size: sz.get(p) || 0, used: used.get(p) || 0,
      note: await arch(path.join(p, 'Contents/MacOS', String(info.CFBundleExecutable || name))), feed: String(info.SUFeedURL || ''), build: String(info.CFBundleVersion || ''), store: await exists(path.join(p, 'Contents/_MASReceipt/receipt')) });
  }
  return out.sort((a, b) => b.size - a.size);
}

// Does a Library entry belong to this app? Returns 'id', 'name' or null.
function owns(entry, place, app, allIds) {
  const n = strip(entry).toLowerCase();
  const id = app.bundle.toLowerCase();
  if (id.includes('.')) {
    if (place === 'Group Containers') {
      if (n === `group.${id}` || new RegExp(`^[a-z0-9]{10}\\.${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`).test(n)) return 'id';
    } else if (n === id) return 'id';
    else if (n.startsWith(id + '.')) {
      // com.acme.app.beta may be its own installed app
      const other = allIds.some((o) => { o = o.toLowerCase(); return o.length > id.length && (n === o || n.startsWith(o + '.')); });
      if (!other) return 'id';
    }
  }
  if (['Application Support', 'Caches', 'Logs'].includes(place) && entry.toLowerCase() === app.name.toLowerCase()) return 'name';
  return null;
}

async function leftovers(id) {
  const it = reg.get(id);
  if (!it || it.scope !== 'apps') throw new Error('Scan the apps again');
  const info = (await readPlist(path.join(it.path, 'Contents/Info.plist'))) || {};
  const app = { name: path.basename(it.path, '.app'), bundle: info.CFBundleIdentifier || '' };
  const hits = [];
  for (const place of PLACES) {
    for (const e of await list(home('Library', place))) {
      const why = owns(e.name, place, app, installed);
      if (why) hits.push({ p: home('Library', place, e.name), place, why });
    }
  }
  const sz = await sizes(hits.map((h) => h.p));
  reg.reset('leftovers');
  return hits.map((h) => ({ id: reg.add('leftovers', h.p, { size: sz.get(h.p) || 0 }), name: path.basename(h.p), place: h.place,
    path: h.p, size: sz.get(h.p) || 0, selected: h.why === 'id' }));
}

async function isOpen(id) {
  const it = reg.get(id);
  if (!it) return false;
  return (await run('ps', ['-axo', 'comm='])).split('\n').some((l) => l.startsWith(it.path + '/'));
}
// Files of apps that are gone. An entry counts only if no installed app shares its vendor prefix.
const vendor = (n) => n.toLowerCase().split('.').slice(0, 2).join('.');
async function orphans(onProgress = () => {}) {
  reg.reset('orphans');
  onProgress({ label: 'Listing installed apps' });
  const all = new Set(await discover());
  if (isMac) for (const p of (await run('mdfind', ['kMDItemContentType == "com.apple.application-bundle"'])).split('\n')) if (p) all.add(p);
  const vendors = new Set(['com.apple', 'local.brightwork']);
  for (const p of all) { const b = (await readPlist(path.join(p, 'Contents/Info.plist')))?.CFBundleIdentifier; if (b) vendors.add(vendor(b)); }
  const hits = [];
  for (const place of ['Application Support', 'Caches', 'Preferences', 'Containers', 'Saved Application State', 'HTTPStorages', 'WebKit']) {
    for (const e of await list(home('Library', place))) {
      if (/^(com|org|net|io|co|de|app|dev|me|us|eu|fr|uk|ai|tv)\.[^.]+\..+/i.test(e.name) && !vendors.has(vendor(e.name))) hits.push({ p: home('Library', place, e.name), place });
    }
  }
  const sz = await sizes(hits.map((h) => h.p));
  return hits.map((h) => ({ id: reg.add('orphans', h.p, { size: sz.get(h.p) || 0 }), name: path.basename(h.p), tag: h.place, path: h.p, size: sz.get(h.p) || 0 })).sort((a, b) => b.size - a.size);
}

async function extensions() {
  reg.reset('extensions');
  const hits = [];
  for (const [dir, tag] of [['QuickLook', 'Quick Look'], ['PreferencePanes', 'Settings pane'], ['Internet Plug-Ins', 'Browser plug-in'], ['Services', 'Service'], ['Screen Savers', 'Screen saver'], ['Spotlight', 'Spotlight'], ['Input Methods', 'Input method'], ['Audio/Plug-Ins/Components', 'Audio unit'], ['Audio/Plug-Ins/VST3', 'VST3']]) {
    for (const e of await list(home('Library', dir))) if (!e.name.startsWith('.')) hits.push({ p: home('Library', dir, e.name), tag });
  }
  const sz = await sizes(hits.map((h) => h.p));
  return hits.map((h) => ({ id: reg.add('extensions', h.p, { size: sz.get(h.p) || 0 }), name: path.basename(h.p), tag: h.tag, path: h.p, size: sz.get(h.p) || 0 }));
}
module.exports = { discover, orphans, extensions, scan, leftovers, owns, isOpen };
