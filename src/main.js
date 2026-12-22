'use strict';
const { app, BrowserWindow, Tray, Menu, Notification, screen, dialog, ipcMain, shell, nativeImage } = require('electron');
const path = require('path');
const fs = require('fs/promises');
const { pathToFileURL } = require('url');
const { isMac, ROOT, HOME, run, admin } = require('./core/util');
const reg = require('./core/registry');
const junk = require('./core/junk');
const clutter = require('./core/clutter');
const apps = require('./core/apps');
const startup = require('./core/startup');
const system = require('./core/system');

const protect = require('./core/protect');
const updates = require('./core/updates');

const MENU = pathToFileURL(path.join(__dirname, 'ui/menu.html')).href;
const PAGE = pathToFileURL(path.join(__dirname, 'ui/index.html')).href;
let win, tray, pop, lastApps = [], quitting = false;

async function trash(p) {
  if (ROOT) return fs.rename(p, path.join(HOME, '.Trash', `${Date.now()}-${path.basename(p)}`));
  try { await shell.trashItem(p); } catch (e) {
    if (!isMac) throw e;
    // Apps owned by root need Finder, which asks for the password itself.
    await run('osascript', ['-e', 'on run argv', '-e', 'tell application "Finder" to delete (POSIX file (item 1 of argv) as alias)', '-e', 'end run', p], { strict: true });
  }
}
const fmt = (n) => { const u = ['bytes', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1000 && i < 4) { n /= 1000; i++; } return `${n.toFixed(i > 2 ? 1 : 0)} ${u[i]}`; };

async function confirm(message, detail, button) {
  const r = await dialog.showMessageBox(win, { type: 'warning', message, detail, buttons: [button, 'Cancel'], defaultId: 1, cancelId: 1 });
  return r.response === 0;
}
const progress = (p) => { if (win && !win.isDestroyed()) win.webContents.send('progress', p); };

async function clean(ids) {
  const chosen = (Array.isArray(ids) ? ids : []).map(reg.get).filter(Boolean);
  if (!chosen.length) return null;
  const sum = (mode) => chosen.filter((i) => i.mode === mode).reduce((a, i) => a + i.size, 0);
  const del = chosen.filter((i) => i.mode === 'delete').length;
  const lines = [];
  if (del) lines.push(`${del} item${del > 1 ? 's' : ''} (${fmt(sum('delete'))}) will be deleted for good.`);
  const adm = chosen.filter((i) => i.mode === 'admin').length;
  if (adm) lines.push(`${adm} system item${adm > 1 ? 's' : ''} (${fmt(sum('admin'))}) will be deleted for good, with your password.`);
  const tr = chosen.length - del - adm;
  if (tr) lines.push(`${tr} item${tr > 1 ? 's' : ''} (${fmt(sum('trash'))}) will move to the Trash.`);
  if (!(await confirm(`Remove ${chosen.length} item${chosen.length > 1 ? 's' : ''}?`, lines.join('\n'), 'Remove'))) return null;
  return reg.clean(ids, trash, progress, { running: await junk.runningIds(), adminRemove: (ps) => (ROOT ? Promise.all(ps.map((p) => fs.rm(p, { recursive: true }))) : admin('/bin/rm -rf --', ps)) });
}

async function decode(p) {
  try {
    const img = isMac ? await nativeImage.createThumbnailFromPath(p, { width: 160, height: 160 }) : nativeImage.createFromPath(p);
    if (img.isEmpty()) return null;
    const b = img.resize({ width: 9, height: 8 }).toBitmap({ scaleFactor: 1 });
    if (b.length < 288) return null;
    const gray = Array.from({ length: 72 }, (_, i) => b[i * 4] * 0.11 + b[i * 4 + 1] * 0.59 + b[i * 4 + 2] * 0.3);
    return { gray, thumb: `data:image/jpeg;base64,${img.resize({ height: 72 }).toJPEG(70).toString('base64')}` };
  } catch { return null; }
}
const listApps = async () => (lastApps = await apps.scan(progress));

const handlers = {
  network: system.network, battery: system.battery,
  privacy: protect.privacy, permissions: protect.permissions, virus: protect.virus,
  revoke: async (s, c) => ((await confirm(`Take this permission away from ${c}?`, 'The app asks again the next time it needs it.', 'Revoke')) ? (await protect.revoke(s, c), true) : false),
  orphans: () => apps.orphans(progress), extensions: apps.extensions,
  updates: async () => updates.check(lastApps.length ? lastApps : await listApps(), progress),
  update: async (u) => {
    if (u?.kind === 'brew') { await updates.upgrade(String(u.key)); return true; }
    if (u?.kind === 'store' && /^\d+$/.test(u.key)) await shell.openExternal(`macappstore://apps.apple.com/app/id${u.key}`);
    else if (reg.get(u?.appId)?.scope === 'apps') await shell.openPath(reg.get(u.appId).path);
    return false;
  },
  similar: () => clutter.similar(decode, progress), downloads: clutter.downloads, cloud: () => clutter.cloud(progress), evict: (ids) => clutter.evict(Array.isArray(ids) ? ids : []),
  openMain: () => { pop?.hide(); open(); },
  resetApp: async (id, extra) => { if (await apps.isOpen(id)) throw new Error('Quit the app first'); return clean(extra); },
  stats: system.stats,
  processes: system.processes,
  access: system.fullDiskAccess,
  openAccess: () => shell.openExternal('x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles'),
  openLogin: () => shell.openExternal('x-apple.systempreferences:com.apple.LoginItems-Settings.extension'),
  openMonitor: () => run('open', ['-a', 'Activity Monitor']),
  junk: () => junk.scan(progress),
  large: () => clutter.large(50e6, progress),
  duplicates: () => clutter.duplicates(1e6, progress),
  apps: listApps,
  leftovers: apps.leftovers,
  startup: startup.scan,
  toggle: (id, on) => startup.toggle(String(id), on === true),
  tasks: () => system.TASKS.map(({ cmd, ...t }) => t),
  runTasks: system.runTasks,
  space: system.space,
  clean,
  uninstall: async (id, extra) => {
    if (await apps.isOpen(id)) throw new Error('Quit the app first, then uninstall it');
    return clean([id, ...(Array.isArray(extra) ? extra : [])]);
  },
  reveal: (id) => { const it = reg.get(id); if (it) shell.showItemInFolder(it.path); },
  revealPath: (p) => shell.showItemInFolder(String(p)),
};
for (const [name, fn] of Object.entries(handlers)) {
  ipcMain.handle(name, async (e, ...args) => {
    if (![PAGE, MENU].includes(e.senderFrame?.url.split('#')[0])) return { error: 'Blocked' };
    try { return { value: await fn(...args) }; } catch (err) { return { error: err.message }; }
  });
}

function open() {
  if (win && !win.isDestroyed()) { win.show(); return; }
  win = new BrowserWindow({
    width: 1180, height: 780, minWidth: 920, minHeight: 580, titleBarStyle: 'hiddenInset', title: 'Brightwork',
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, sandbox: true, nodeIntegration: false, spellcheck: false },
  });
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.on('close', (e) => { if (isMac && !quitting) { e.preventDefault(); win.hide(); } });
  win.loadURL(PAGE);
}

let warned = 0;
function popover() {
  pop = new BrowserWindow({ width: 320, height: 430, show: false, frame: false, resizable: false, skipTaskbar: true, alwaysOnTop: true, fullscreenable: false,
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, sandbox: true, nodeIntegration: false, spellcheck: false } });
  pop.on('blur', () => pop.hide());
  pop.loadURL(MENU);
}
async function menuBar() {
  const icon = nativeImage.createFromPath(path.join(__dirname, '../assets/trayTemplate.png'));
  icon.setTemplateImage(true);
  tray = new Tray(icon);
  popover();
  tray.on('click', () => {
    if (pop.isVisible()) return pop.hide();
    const b = tray.getBounds(), area = screen.getDisplayMatching(b).workArea;
    pop.setPosition(Math.round(Math.max(area.x + 8, Math.min(b.x + b.width / 2 - 160, area.x + area.width - 328))), Math.round(b.y + b.height + 4));
    pop.show();
  });
  tray.on('right-click', () => tray.popUpContextMenu(Menu.buildFromTemplate([{ label: 'Open Brightwork', click: open }, { label: 'Quit', click: () => app.quit() }])));
  const tick = async () => {
    try {
      const { disk } = await system.stats();
      tray.setTitle(` ${fmt(disk.free)}`);
      if (disk.free < disk.total * 0.08 && Date.now() - warned > 864e5) {
        warned = Date.now();
        const n = new Notification({ title: 'Your disk is almost full', body: `${fmt(disk.free)} left. Open Brightwork to make room.` });
        n.on('click', open); n.show();
      }
    } catch { /* try again on the next tick */ }
  };
  await tick();
  setInterval(tick, 30000);
}

if (!app.requestSingleInstanceLock()) app.quit();
else {
  app.on('second-instance', open);
  app.on('activate', open);
  app.on('before-quit', () => { quitting = true; });
  app.on('window-all-closed', () => { if (!isMac) app.quit(); });
  app.whenReady().then(() => { open(); if (isMac) menuBar(); });
}
