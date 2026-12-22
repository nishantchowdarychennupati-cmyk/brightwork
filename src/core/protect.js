'use strict';
const path = require('path');
const { execFile } = require('child_process');
const { home, sys, list, exists, sizes, run, isMac } = require('./util');
const reg = require('./registry');

const CHROMIUM = [['Chrome', 'Google/Chrome', 'com.google.Chrome'], ['Brave', 'BraveSoftware/Brave-Browser', 'com.brave.Browser'],
  ['Edge', 'Microsoft Edge', 'com.microsoft.edgemac'], ['Arc', 'Arc/User Data', 'company.thebrowser.Browser'], ['Vivaldi', 'Vivaldi', 'com.vivaldi.Vivaldi'], ['Chromium', 'Chromium', 'org.chromium.Chromium']];

// Bookmarks and passwords are never listed.
async function privacy() {
  reg.reset('privacy');
  const raw = [];
  const put = (group, name, p, quit, also = []) => raw.push({ group, name, p, quit, also });
  for (const [title, dir, id] of CHROMIUM) {
    const base = home('Library/Application Support', dir);
    for (const e of await list(base)) {
      if (!e.isDirectory() || !/^(Default|Profile \d+)$/.test(e.name)) continue;
      const f = (...x) => path.join(base, e.name, ...x);
      const label = e.name === 'Default' ? '' : ` (${e.name})`;
      put(title, `History and download list${label}`, f('History'), id, [f('History-journal'), f('Visited Links')]);
      for (const c of [f('Cookies'), f('Network', 'Cookies')]) put(title, `Cookies${label}`, c, id, [`${c}-journal`]);
      put(title, `Open and recent tabs${label}`, f('Sessions'), id);
    }
  }
  const ff = home('Library/Application Support/Firefox/Profiles');
  for (const e of await list(ff)) {
    // Firefox keeps history and bookmarks in one file, so history is left alone.
    put('Firefox', `Cookies (${e.name})`, path.join(ff, e.name, 'cookies.sqlite'), 'org.mozilla.firefox', ['-wal', '-shm'].map((x) => path.join(ff, e.name, `cookies.sqlite${x}`)));
    put('Firefox', `Form entries (${e.name})`, path.join(ff, e.name, 'formhistory.sqlite'), 'org.mozilla.firefox');
  }
  const s = (n) => home('Library/Safari', n);
  put('Safari', 'History', s('History.db'), 'com.apple.Safari', [s('History.db-wal'), s('History.db-shm')]);
  put('Safari', 'Download list', s('Downloads.plist'), 'com.apple.Safari');
  put('Safari', 'Last session', s('LastSession.plist'), 'com.apple.Safari');
  const recent = home('Library/Application Support/com.apple.sharedfilelist');
  for (const e of await list(recent)) {
    const m = /^com\.apple\.LSSharedFileList\.Recent(Documents|Applications|Servers|Hosts)\.sfl\d?$/.exec(e.name);
    if (m) put('Recent items', `Recent ${m[1].toLowerCase()}`, path.join(recent, e.name), null);
  }
  for (const n of ['.zsh_history', '.bash_history']) put('Terminal', `Command history (${n})`, home(n), null);

  const found = [];
  for (const r of raw) if (await exists(r.p)) found.push(r);
  const sz = await sizes(found.map((r) => r.p));
  const groups = new Map();
  for (const r of found) {
    const size = sz.get(r.p) || 0;
    if (!groups.has(r.group)) groups.set(r.group, { id: r.group, title: r.group, note: r.quit ? 'Quit the browser before removing.' : '', items: [] });
    groups.get(r.group).items.push({ id: reg.add('privacy', r.p, { mode: 'delete', size, also: r.also, quit: r.quit }), name: r.name, path: r.p, size });
  }
  return [...groups.values()];
}

const SERVICES = { Camera: 'Camera', Microphone: 'Microphone', ScreenCapture: 'Screen recording', SystemPolicyAllFiles: 'Full Disk Access', Accessibility: 'Accessibility', ListenEvent: 'Input monitoring',
  AddressBook: 'Contacts', Calendar: 'Calendar', Reminders: 'Reminders', Photos: 'Photos', AppleEvents: 'Automation', SystemPolicyDesktopFolder: 'Desktop folder', SystemPolicyDocumentsFolder: 'Documents folder',
  SystemPolicyDownloadsFolder: 'Downloads folder', SystemPolicyRemovableVolumes: 'Removable drives', SpeechRecognition: 'Speech recognition', BluetoothAlways: 'Bluetooth' };
let grants = new Set();
function parseGrants(text) {
  return text.split('\n').map((l) => l.split('|')).filter((c) => c.length === 2 && c[1] && !c[1].startsWith('com.apple.'))
    .map(([s, client]) => ({ service: s.replace(/^kTCCService/, ''), client })).filter((g) => SERVICES[g.service]).map((g) => ({ ...g, title: SERVICES[g.service] }));
}
async function permissions() {
  if (!isMac) return [];
  let text = '';
  for (const db of [home('Library/Application Support/com.apple.TCC/TCC.db'), sys('Library/Application Support/com.apple.TCC/TCC.db')]) {
    text += await run('sqlite3', ['-readonly', db, 'select service, client from access where client_type = 0 and auth_value >= 2'], { strict: true })
      .catch(() => { throw new Error('Turn on Full Disk Access for Brightwork to read this list'); });
  }
  const out = parseGrants(text).filter((g, i, a) => a.findIndex((x) => x.service === g.service && x.client === g.client) === i);
  grants = new Set(out.map((g) => `${g.service}|${g.client}`));
  return out.sort((a, b) => a.title.localeCompare(b.title) || a.client.localeCompare(b.client));
}
async function revoke(service, client) {
  if (!grants.has(`${service}|${client}`)) throw new Error('Scan again first');
  await run('tccutil', ['reset', service, client], { strict: true });
}

// A real signature scan needs a maintained virus database. ClamAV is the free one.
async function virus() {
  let bin = process.env.BRIGHTWORK_CLAMSCAN;
  for (const p of ['/opt/homebrew/bin/clamscan', '/usr/local/bin/clamscan']) if (!bin && await exists(p)) bin = p;
  if (!bin) return { missing: true };
  reg.reset('virus');
  const where = [];
  for (const p of [home('Downloads'), home('Desktop'), home('Documents'), home('Library/LaunchAgents'), sys('Library/LaunchAgents'), sys('Library/LaunchDaemons'), sys('Applications')]) if (await exists(p)) where.push(p);
  const { code, out, err } = await new Promise((res) => execFile(bin, ['-r', '--infected', '--no-summary', ...where], { maxBuffer: 1 << 26 }, (e, o, x) => res({ code: e ? e.code : 0, out: o, err: x })));
  const items = [...out.matchAll(/^(.*): (\S+) FOUND$/gm)].map((m) => ({ id: reg.add('virus', m[1]), name: path.basename(m[1]), path: m[1], tag: m[2], size: 0 }));
  // 0 clean, 1 found something. Anything else means the scan did not finish.
  if (code !== 0 && code !== 1 && !items.length) throw new Error(`The virus scan did not finish: ${(err || 'unknown error').trim().split('\n').pop()}`);
  return { items, partial: code !== 0 && code !== 1 };
}
module.exports = { privacy, permissions, parseGrants, revoke, virus };
