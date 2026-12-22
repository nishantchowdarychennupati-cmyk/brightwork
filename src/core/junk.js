'use strict';
const path = require('path');
const { ROOT, home, sys, list, stat, sizes, run, isMac } = require('./util');
const reg = require('./registry');

const DEV_CACHES = ['Homebrew', 'pip', 'Yarn', 'go-build', 'CocoaPods', 'JetBrains', 'ms-playwright', 'typescript', 'node-gyp', 'electron', 'pnpm', 'uv'];
const KEEP = /^(com\.apple\.|CloudKit$|FamilyCircle$|GeoServices$|PassKit$|\.|brightwork|local\.brightwork|Metadata$)/i;

async function runningIds() {
  if (ROOT || !isMac) return (process.env.BRIGHTWORK_RUNNING || '').split(',').filter(Boolean);
  return [...(await run('lsappinfo', ['list'])).matchAll(/bundleID="([^"]+)"/g)].map((m) => m[1]);
}
function isRunning(name, ids) {
  const n = name.toLowerCase();
  return ids.some((id) => {
    const l = id.toLowerCase();
    return l === n || n.startsWith(l + '.') || l.split('.').includes(n);
  });
}

async function children(dir, filter = () => true) {
  return (await list(dir)).filter((e) => e.name !== '.DS_Store' && filter(e)).map((e) => path.join(dir, e.name));
}

async function scan(onProgress = () => {}) {
  reg.reset('junk');
  const running = await runningIds();
  const caches = home('Library/Caches');
  const support = home('Library/Application Support');

  const appCaches = (await children(caches, (e) => !KEEP.test(e.name) && !DEV_CACHES.includes(e.name)))
    .map((p) => ({ p, name: path.basename(p), owner: path.basename(p) }));
  for (const e of await list(support)) {
    if (!e.isDirectory() || /^(com\.apple\.|brightwork$)/i.test(e.name)) continue;
    const dir = path.join(support, e.name);
    const sub = new Set((await list(dir)).filter((x) => x.isDirectory()).map((x) => x.name));
    // Only Chromium-based apps are known to rebuild these folders by themselves.
    if (!sub.has('GPUCache') && !sub.has('Code Cache')) continue;
    for (const c of ['Cache', 'Code Cache', 'GPUCache']) {
      if (sub.has(c)) appCaches.push({ p: path.join(dir, c), name: `${e.name}: ${c}`, owner: e.name });
    }
  }

  const dev = DEV_CACHES.map((n) => path.join(caches, n));
  dev.push(home('.npm/_cacache'), home('.gradle/caches'));
  dev.push(...await children(home('Library/Developer/Xcode/DerivedData')));
  dev.push(...await children(home('Library/Developer/Xcode/iOS DeviceSupport')));

  const partial = [];
  for (const p of await children(home('Downloads'), (e) => /\.(crdownload|download|part)$/i.test(e.name))) {
    const s = await stat(p);
    if (s && Date.now() - s.mtimeMs > 86400e3) partial.push(p);
  }

  const vols = [];
  for (const v of await list(sys('Volumes'))) if (v.isDirectory()) vols.push(...await children(sys('Volumes', v.name, '.Trashes', String(process.getuid()))));
  const shared = [...await children(sys('Library/Caches'), (e) => !KEEP.test(e.name)), ...await children(sys('Library/Logs'))];
  const mail = await children(home('Library/Containers/com.apple.mail/Data/Library/Mail Downloads'));
  const state_ = await children(home('Library/Saved Application State'), (e) => !KEEP.test(e.name));

  const plain = (ps) => ps.map((p) => ({ p, name: path.basename(p) }));
  const defs = [
    { id: 'caches', title: 'App caches', note: 'Temporary files that apps rebuild when they need them. Caches of apps that are open stay unticked.', on: true, mode: 'delete', src: appCaches },
    { id: 'logs', title: 'Logs and crash reports', note: 'Diagnostic text files. Only useful if you are chasing a bug.', on: true, mode: 'delete', src: plain(await children(home('Library/Logs'))) },
    { id: 'partial', title: 'Unfinished downloads', note: 'Partial files, untouched for over a day.', on: true, mode: 'trash', src: plain(partial) },
    { id: 'mail', title: 'Opened mail attachments', note: 'Copies Mail made when you opened an attachment. The originals stay in your mail.', on: false, mode: 'trash', src: plain(mail) },
    { id: 'state', title: 'Saved window positions', note: 'Apps reopen with their default windows.', on: false, mode: 'trash', src: plain(state_) },
    { id: 'shared', title: 'System-wide caches and logs', note: 'Shared by every account on this Mac. Asks for your password.', on: false, mode: 'admin', src: plain(shared) },
    { id: 'dev', title: 'Developer caches', note: 'Safe to remove, but your next build or install will be slower.', on: false, mode: 'delete', src: plain(dev) },
    { id: 'installers', title: 'Installers in Downloads', note: 'Disk images and packages. Keep any you cannot download again.', on: false, mode: 'trash', src: plain(await children(home('Downloads'), (e) => /\.(dmg|pkg|xip)$/i.test(e.name))) },
    { id: 'backups', title: 'iPhone and iPad backups', note: 'Full device backups. Check that you have a newer one first.', on: false, mode: 'trash', src: plain(await children(path.join(support, 'MobileSync/Backup'))) },
    { id: 'trash', title: 'Trash', note: 'Emptying it cannot be undone.', on: false, mode: 'delete', src: plain([...await children(home('.Trash')), ...vols]) },
  ];
  const out = [];
  for (const [i, d] of defs.entries()) {
    onProgress({ done: i, total: defs.length, label: d.title });
    const sz = await sizes(d.src.map((s) => s.p));
    const items = d.src.filter((s) => sz.get(s.p) > 0).map((s) => {
      const size = sz.get(s.p);
      const live = d.id === 'caches' && isRunning(s.owner, running);
      return { id: reg.add('junk', s.p, { mode: d.mode, size }), name: s.name, path: s.p, size, running: live, selected: d.on && !live };
    }).sort((a, b) => b.size - a.size);
    if (items.length) out.push({ id: d.id, title: d.title, note: d.note, mode: d.mode, items });
  }
  return out;
}
module.exports = { scan, runningIds };
