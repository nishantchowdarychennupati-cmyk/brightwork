'use strict';
// The only code that removes files. The UI can never name a path: it sends ids that a
// scan handed out, and every path is checked again here right before it is touched.
const fs = require('fs/promises');
const path = require('path');
const { HOME, home, sys, isMac, run, stat } = require('./util');

const items = new Map();
let next = 1;

function reset(scope) {
  for (const [id, it] of items) if (it.scope === scope) items.delete(id);
}
// mode: 'trash' (recoverable), 'delete' (permanent), 'admin' (permanent, asks for a password), 'none' (view only)
// also: companion files removed together with the item. quit: bundle id of an app that must be closed first.
function add(scope, p, { mode = 'trash', size = 0, group = null, mtimeMs = null, bytes = null, also = [], quit = null } = {}) {
  const id = String(next++);
  items.set(id, { id, scope, path: p, mode, size, group, mtimeMs, bytes, also, quit });
  return id;
}
const get = (id) => items.get(id);

// Permanent deletion is only possible strictly inside these folders.
const DELETE_ROOTS = [
  home('Library/Caches'), home('Library/Logs'), home('.Trash'), home('Library/Application Support'),
  home('Library/Developer/Xcode/DerivedData'), home('Library/Developer/Xcode/iOS DeviceSupport'),
  home('.npm'), home('.gradle'), home('Library/Safari'),
];
const TRASH_ROOTS = [HOME, sys('Applications')];
// Never removable, whatever a scan says.
const PROTECTED = new Set([
  HOME, ...['Library', 'Documents', 'Desktop', 'Downloads', 'Pictures', 'Movies', 'Music', 'Applications',
    'Public', '.Trash', '.ssh', 'Library/Application Support', 'Library/Caches', 'Library/Logs',
    'Library/Preferences', 'Library/Containers', 'Library/Group Containers', 'Library/Keychains',
    'Library/Mail', 'Library/Messages', 'Library/Mobile Documents', 'Library/CloudStorage',
    'Library/LaunchAgents'].map((p) => home(p)),
  sys('Applications'), sys('Applications/Utilities'),
]);

const EXACT = new Set([home('.zsh_history'), home('.bash_history')]);
const ADMIN_ROOTS = [sys('Library/Caches'), sys('Library/Logs')];
const uid = process.getuid ? process.getuid() : 0;
const isVolumeTrash = (p) => { const r = path.relative(sys('Volumes'), p).split(path.sep); return r.length === 4 && r[0] !== '..' && r[1] === '.Trashes' && r[2] === String(uid); };
const inside = (p, root) => p.startsWith(root + path.sep);
const real = async (p) => { try { return await fs.realpath(p); } catch { return null; } };

async function check(it, file = it.path) {
  const p = path.normalize(file);
  if (it.mode === 'none') throw new Error('View only');
  if (!path.isAbsolute(p) || PROTECTED.has(p)) throw new Error('Protected location');
  // Resolve the parent, so a symlinked folder cannot lead outside the allowed roots.
  // The item itself stays unresolved: removing a symlink removes only the link.
  const parent = await real(path.dirname(p));
  if (!parent) throw new Error('No longer exists');
  const target = path.join(parent, path.basename(p));
  if (it.mode === 'admin') {
    // Direct children only: their parents belong to root, so nothing can be swapped underneath.
    for (const root of ADMIN_ROOTS) if (path.dirname(target) === await real(root)) return p;
    throw new Error('Outside the folders Brightwork may clean');
  }
  if (it.mode === 'delete' && (EXACT.has(p) || (isVolumeTrash(p) && target === p))) return p;
  for (const root of it.mode === 'delete' ? DELETE_ROOTS : TRASH_ROOTS) {
    const r = await real(root);
    if (r && inside(target, r)) return p;
  }
  throw new Error('Outside the folders Brightwork may clean');
}

async function unchanged(it) {
  const s = await stat(it.path);
  return !!s && s.mtimeMs === it.mtimeMs && s.size === it.bytes;
}

async function clean(ids, trash, onProgress = () => {}, { running = [], adminRemove } = {}) {
  const chosen = [...new Set(ids)].map(get).filter(Boolean);
  const chosenIds = new Set(chosen.map((i) => i.id));
  const result = { freed: 0, trashed: 0, done: [], failed: [] };
  const survivor = new Map();
  let n = 0;
  const admin = [];
  for (const it of chosen) {
    onProgress({ done: n++, total: chosen.length, label: path.basename(it.path) });
    try {
      const p = await check(it);
      if (!(await stat(p))) throw new Error('No longer exists');
      if (it.quit && running.includes(it.quit)) throw new Error('Quit the app first');
      if (it.bytes !== null && !(await unchanged(it))) throw new Error('Changed since the scan. Scan again');
      if (it.group) {
        // One verified copy that is not being removed must exist before a duplicate goes.
        if (!survivor.has(it.group)) {
          let ok = false;
          for (const o of items.values()) {
            if (o.group === it.group && !chosenIds.has(o.id) && await unchanged(o)) { ok = true; break; }
          }
          survivor.set(it.group, ok);
        }
        if (!survivor.get(it.group)) throw new Error('Kept: this would remove every copy');
      }
      if (isMac && path.dirname(p) === home('Library/LaunchAgents')) {
        await run('launchctl', ['bootout', `gui/${process.getuid()}`, p]);
      }
      if (it.mode === 'admin') { admin.push([it, p]); continue; }
      if (it.mode === 'delete') {
        for (const extra of it.also) await fs.rm(await check(it, extra), { recursive: true, force: true });
        await fs.rm(p, { recursive: true, force: true });
        result.freed += it.size;
      } else {
        await trash(p);
        result.trashed += it.size;
      }
      items.delete(it.id);
      result.done.push(it.id);
    } catch (e) {
      const denied = e.code === 'EPERM' || e.code === 'EACCES';
      result.failed.push({ id: it.id, path: it.path, reason: denied ? 'macOS denied access' : e.message });
    }
  }
  if (admin.length) {
    try {
      await adminRemove(admin.map((a) => a[1]));
      for (const [it] of admin) { result.freed += it.size; result.done.push(it.id); items.delete(it.id); }
    } catch (e) { for (const [it] of admin) result.failed.push({ id: it.id, path: it.path, reason: e.message }); }
  }
  return result;
}

module.exports = { reset, add, get, clean };
