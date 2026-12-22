'use strict';
const path = require('path');
const os = require('os');
const fs = require('fs/promises');
const reg = require('./registry');
const { admin, HOME, home, sys, isMac, run, list, stat } = require('./util');

let last = null;
function cpu() {
  let idle = 0, total = 0;
  for (const c of os.cpus()) { for (const v of Object.values(c.times)) total += v; idle += c.times.idle; }
  const prev = last;
  last = { idle, total };
  if (!prev || total === prev.total) return null;
  return 1 - (idle - prev.idle) / (total - prev.total);
}
function parseVmStat(t) {
  const page = Number(/page size of (\d+)/.exec(t)?.[1] || 4096);
  const n = (k) => Number(new RegExp(`${k}:\\s+(\\d+)`).exec(t)?.[1] || 0);
  return (n('Anonymous pages') - n('Pages purgeable') + n('Pages wired down') + n('Pages occupied by compressor')) * page;
}
async function stats() {
  const d = await fs.statfs(HOME);
  const total = os.totalmem();
  const used = isMac ? parseVmStat(await run('vm_stat', [])) : total - os.freemem();
  let battery = null;
  if (isMac) {
    const m = /(\d+)%;\s*([\w ]+)/.exec(await run('pmset', ['-g', 'batt']));
    if (m) battery = { percent: Number(m[1]), state: m[2] };
  }
  return { disk: { total: d.blocks * d.bsize, free: d.bavail * d.bsize }, mem: { total, used }, cpu: cpu(), battery, uptime: os.uptime() };
}
async function processes() {
  const rows = (await run('ps', ['-axo', 'pid=,pcpu=,rss=,comm='])).split('\n').map((l) => /^\s*(\d+)\s+([\d.,]+)\s+(\d+)\s+(.*)$/.exec(l)).filter(Boolean)
    .map((m) => ({ pid: Number(m[1]), cpu: Number(m[2].replace(',', '.')), mem: Number(m[3]) * 1024, name: path.basename(m[4]) }));
  return rows.sort((a, b) => b.mem - a.mem).slice(0, 8);
}

async function fullDiskAccess() {
  if (!isMac) return true;
  try { await fs.readdir(home('Library/Safari')); return true; } catch (e) { return e.code === 'ENOENT'; }
}

// Fixed commands only. Nothing from the UI ever reaches a shell.
const TASKS = [
  { id: 'dns', title: 'Flush the DNS cache', note: 'Helps when a site loads elsewhere but not on this Mac.', admin: true, cmd: 'dscacheutil -flushcache; killall -HUP mDNSResponder' },
  { id: 'ram', title: 'Release inactive memory', note: 'Clears the disk cache. macOS manages memory well by itself, so use this only when it feels stuck.', admin: true, cmd: 'purge' },
  { id: 'snapshots', title: 'Thin local Time Machine snapshots', note: 'Asks macOS to give back up to 20 GB. Backups on your external drive are not touched.', admin: true, cmd: 'tmutil thinlocalsnapshots / 21474836480 4' },
  { id: 'spotlight', title: 'Rebuild the Spotlight index', note: 'Fixes missing search results. Search is incomplete and the Mac is busier while it runs.', admin: true, cmd: 'mdutil -E /' },
  { id: 'launch', title: 'Refresh the "Open With" menu', note: 'Rescans apps so that file types open in the right one.', cmd: '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -r -domain local -domain user' },
  { id: 'quicklook', title: 'Reset Quick Look previews', note: 'Fixes blank or outdated thumbnails.', cmd: 'qlmanage -r && qlmanage -r cache' },
  { id: 'finder', title: 'Restart Finder and the Dock', note: 'Clears small interface glitches. Finder windows close and reopen.', cmd: 'killall Finder; killall Dock' },
];
// All admin tasks share one password prompt.
async function runTasks(ids) {
  const ts = TASKS.filter((t) => Array.isArray(ids) && ids.includes(t.id));
  if (!ts.length) throw new Error('Nothing selected');
  if (!isMac) throw new Error('Only works on macOS');
  const root = ts.filter((t) => t.admin);
  if (root.length) await admin(root.map((t) => t.cmd).join('; '));
  for (const t of ts.filter((x) => !x.admin)) await run('/bin/sh', ['-c', t.cmd], { strict: true, timeout: 120000 });
}

let net = null;
async function network() {
  if (!isMac) return null;
  let rx = 0, tx = 0;
  for (const l of (await run('netstat', ['-ibn'])).split('\n')) {
    const c = l.trim().split(/\s+/);
    if (/^en\d/.test(c[0]) && c[2]?.startsWith('<Link') && c.length >= 11) { rx += Number(c[6]); tx += Number(c[9]); }
  }
  const now = Date.now(), prev = net;
  net = { rx, tx, now };
  if (!prev || now === prev.now) return null;
  const s = (now - prev.now) / 1000;
  return { down: Math.max(0, rx - prev.rx) / s, up: Math.max(0, tx - prev.tx) / s };
}
async function battery() {
  if (!isMac) return null;
  const t = await run('system_profiler', ['SPPowerDataType']);
  const g = (k) => new RegExp(`${k}:\\s*(.+)`).exec(t)?.[1];
  return g('Cycle Count') ? { cycles: g('Cycle Count'), condition: g('Condition'), capacity: g('Maximum Capacity') } : null;
}

async function space(dir) {
  reg.reset('space');
  dir = path.resolve(dir || HOME);
  const top = sys('/');
  const base = top.endsWith('/') ? top : top + '/';
  if (dir !== path.resolve(top) && !dir.startsWith(base)) throw new Error('Not a folder on this Mac');
  const text = await run('du', ['-kxd', '1', dir]);
  const dirs = new Map();
  for (const line of text.split('\n')) {
    const m = /^\s*(\d+)\s+(.*)$/.exec(line);
    if (m) dirs.set(path.resolve(m[2]), Number(m[1]) * 1024);
  }
  const items = [];
  for (const e of await list(dir)) {
    const p = path.join(dir, e.name);
    const isDir = e.isDirectory();
    const size = isDir ? dirs.get(p) || 0 : ((await stat(p))?.blocks || 0) * 512;
    if (size > 0) items.push({ name: e.name, path: p, dir: isDir, size });
  }
  items.sort((a, b) => b.size - a.size);
  // Only your own files can go to the Trash from here, never Library, hidden or system items.
  for (const i of items.slice(0, 200)) {
    const top = path.relative(HOME, i.path).split(path.sep)[0];
    if (i.path.startsWith(HOME + path.sep) && top !== 'Library' && !top.startsWith('.')) i.id = reg.add('space', i.path, { size: i.size });
  }
  return { path: dir, home: HOME, parent: dir === path.resolve(top) ? null : path.dirname(dir), total: items.reduce((a, i) => a + i.size, 0), items: items.slice(0, 200) };
}
module.exports = { stats, processes, fullDiskAccess, TASKS, runTasks, network, battery, space, parseVmStat };
