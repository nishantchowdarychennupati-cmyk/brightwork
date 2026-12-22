'use strict';
const { contextBridge, ipcRenderer } = require('electron');
const names = ['stats', 'processes', 'access', 'openAccess', 'openLogin', 'openMonitor', 'junk', 'large', 'duplicates', 'apps',
  'leftovers', 'startup', 'toggle', 'tasks', 'runTasks', 'space', 'clean', 'uninstall', 'reveal', 'revealPath', 'network', 'battery', 'privacy', 'permissions',
  'revoke', 'virus', 'orphans', 'extensions', 'updates', 'update', 'similar', 'downloads', 'cloud', 'evict', 'openMain', 'resetApp'];
const api = Object.fromEntries(names.map((n) => [n, (...a) => ipcRenderer.invoke(n, ...a)]));
api.onProgress = (fn) => ipcRenderer.on('progress', (_, p) => fn(p));
contextBridge.exposeInMainWorld('bw', api);
