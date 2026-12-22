'use strict';
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');
const { HOME, list, stat } = require('./util');
const reg = require('./registry');

// Bundles look like one file in Finder. Never reach inside them.
const PACKAGE = /\.(app|photoslibrary|musiclibrary|tvlibrary|fcpbundle|imovielibrary|logicx|band|bundle|framework|sparsebundle|xcodeproj|xcworkspace|pages|numbers|key|rtfd|aplibrary|lrdata|lrlibrary|vmwarevm|pvm|utm|download|plugin|kext)$/i;
const SKIP = new Set(['node_modules', 'Library', 'Applications', 'venv', '__pycache__']);

async function* walk(dir) {
  const stack = [dir];
  while (stack.length) {
    const d = stack.pop();
    const files = [];
    for (const e of await list(d)) {
      if (e.name.startsWith('.')) continue;
      const p = path.join(d, e.name);
      if (e.isDirectory()) { if (!SKIP.has(e.name) && !PACKAGE.test(e.name)) stack.push(p); }
      else if (e.isFile()) files.push(p);
    }
    for (let i = 0; i < files.length; i += 64) {
      const part = files.slice(i, i + 64);
      const st = await Promise.all(part.map(stat));
      for (const [j, s] of st.entries()) {
        // No blocks on disk means an iCloud placeholder: reading it would download it.
        if (s && s.blocks > 0) yield { path: part[j], s };
      }
    }
  }
}
const pub = (id, f) => ({ id, name: path.basename(f.path), path: f.path, size: f.s.blocks * 512, used: Math.max(f.s.atimeMs, f.s.mtimeMs) });
const track = (f, group = null) => reg.add(group ? 'dupes' : 'large', f.path, { size: f.s.blocks * 512, bytes: f.s.size, mtimeMs: f.s.mtimeMs, group });

async function large(minBytes = 50e6, onProgress = () => {}) {
  reg.reset('large');
  const found = [];
  let n = 0;
  for await (const f of walk(HOME)) {
    if (++n % 2000 === 0) onProgress({ label: `${n.toLocaleString()} files checked` });
    if (f.s.blocks * 512 >= minBytes) found.push(f);
  }
  return found.sort((a, b) => b.s.blocks - a.s.blocks).slice(0, 500).map((f) => pub(track(f), f));
}

function hash(file, limit) {
  return new Promise((resolve) => {
    const h = crypto.createHash('sha256');
    fs.createReadStream(file, limit ? { end: limit - 1 } : { highWaterMark: 1 << 20 })
      .on('data', (d) => h.update(d)).on('error', () => resolve(null)).on('end', () => resolve(h.digest('hex')));
  });
}
async function split(groups, key) {
  const out = [];
  for (const g of groups) {
    const m = new Map();
    for (const f of g) {
      const k = await key(f);
      if (k === null) continue;
      if (!m.has(k)) m.set(k, []);
      m.get(k).push(f);
    }
    out.push(...[...m.values()].filter((x) => x.length > 1));
  }
  return out;
}

async function duplicates(minBytes = 1e6, onProgress = () => {}) {
  reg.reset('dupes');
  const bySize = new Map();
  const inodes = new Set();
  let n = 0;
  for await (const f of walk(HOME)) {
    if (++n % 2000 === 0) onProgress({ label: `${n.toLocaleString()} files checked` });
    if (f.s.size < minBytes) continue;
    const ino = `${f.s.dev}:${f.s.ino}`;
    if (inodes.has(ino)) continue; // a hard link, not a second copy
    inodes.add(ino);
    if (!bySize.has(f.s.size)) bySize.set(f.s.size, []);
    bySize.get(f.s.size).push(f);
  }
  let groups = [...bySize.values()].filter((g) => g.length > 1);
  groups = await split(groups, (f) => hash(f.path, 65536));
  const total = groups.reduce((a, g) => a + g.length, 0);
  let done = 0;
  groups = await split(groups, (f) => {
    onProgress({ done: done++, total, label: `Comparing ${path.basename(f.path)}` });
    return hash(f.path);
  });
  return groups.map((g, i) => {
    g.sort((a, b) => a.s.birthtimeMs - b.s.birthtimeMs || a.path.length - b.path.length);
    return { size: g[0].s.blocks * 512, files: g.map((f) => pub(track(f, `g${i}`), f)) };
  }).sort((a, b) => b.size * (b.files.length - 1) - a.size * (a.files.length - 1));
}
async function downloads() {
  reg.reset('downloads');
  const { home, sizes } = require('./util');
  const ps = (await list(home('Downloads'))).filter((e) => !e.name.startsWith('.')).map((e) => home('Downloads', e.name));
  const sz = await sizes(ps);
  const out = [];
  for (const p of ps) { const s = await stat(p); if (s) out.push({ id: reg.add('downloads', p, { size: sz.get(p) || 0 }), name: path.basename(p), path: p, size: sz.get(p) || 0, used: Math.max(s.atimeMs, s.mtimeMs) }); }
  return out.sort((a, b) => b.size - a.size);
}

// decode(path) returns { gray: 72 brightness values of a 9x8 picture, thumb } or null.
function fingerprint(gray) {
  let hi = 0, lo = 0;
  for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) {
    const bit = gray[y * 9 + x] > gray[y * 9 + x + 1] ? 1 : 0;
    if (y < 4) hi = (hi << 1) | bit; else lo = (lo << 1) | bit;
  }
  return [hi, lo];
}
const ones = (n) => { n -= (n >>> 1) & 0x55555555; n = (n & 0x33333333) + ((n >>> 2) & 0x33333333); return (((n + (n >>> 4)) & 0x0f0f0f0f) * 0x01010101) >>> 24; };
async function similar(decode, onProgress = () => {}) {
  reg.reset('similar');
  const files = [];
  for await (const f of walk(HOME)) if (/\.(jpe?g|png|heic|tiff?|webp)$/i.test(f.path) && f.s.size > 10000 && files.length < 10000) files.push(f);
  const groups = [];
  for (const [i, f] of files.entries()) {
    if (i % 10 === 0) onProgress({ done: i, total: files.length, label: path.basename(f.path) });
    const d = await decode(f.path);
    if (!d) continue;
    const [hi, lo] = fingerprint(d.gray);
    const weight = ones(hi) + ones(lo);
    if (weight < 6 || weight > 58) continue; // nearly blank pictures all look alike
    f.thumb = d.thumb;
    const g = groups.find((x) => ones(x.hi ^ hi) + ones(x.lo ^ lo) <= 5);
    if (g) g.files.push(f); else groups.push({ hi, lo, files: [f] });
  }
  return groups.filter((g) => g.files.length > 1).map((g, i) => {
    g.files.sort((a, b) => b.s.size - a.s.size);
    return { size: g.files[0].s.blocks * 512, files: g.files.map((f) => ({ ...pub(reg.add('similar', f.path, { size: f.s.blocks * 512, bytes: f.s.size, mtimeMs: f.s.mtimeMs, group: `s${i}` }), f), thumb: f.thumb })) };
  });
}

// Only files that are on this disk: placeholders have no blocks, so walk() leaves them out.
async function cloud(onProgress = () => {}) {
  reg.reset('cloud');
  const { home } = require('./util');
  const out = [];
  const roots = [[home('Library/Mobile Documents'), 'iCloud Drive', true]];
  for (const e of await list(home('Library/CloudStorage'))) if (e.isDirectory()) roots.push([home('Library/CloudStorage', e.name), e.name.split('-')[0], false]);
  for (const [root, tag, evict] of roots) {
    onProgress({ label: tag });
    for await (const f of walk(root)) if (f.s.size >= 1e6) out.push({ ...pub(reg.add('cloud', f.path, { mode: 'none', size: f.s.blocks * 512 }), f), tag, evict });
  }
  return out.sort((a, b) => b.size - a.size).slice(0, 500);
}
async function evict(ids) {
  const { run, isMac } = require('./util');
  if (!isMac) throw new Error('Only works on macOS');
  const done = [], failed = [];
  for (const id of ids) {
    const it = reg.get(id);
    if (it?.scope !== 'cloud') continue;
    try { await run('brctl', ['evict', it.path], { strict: true }); done.push(id); } catch (e) { failed.push({ id, reason: e.message }); }
  }
  return { done, failed, freed: 0, trashed: 0 };
}
module.exports = { downloads, similar, fingerprint, cloud, evict, large, duplicates };
