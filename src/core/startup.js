'use strict';
const path = require('path');
const { admin, home, sys, list, exists, run, readPlist, isMac, ROOT } = require('./util');
const reg = require('./registry');

const ADWARE = /(genieo|vsearch|conduit|pirrit|shlayer|bundlore|adload|searchmine|mughthesec|crossrider|installmac|trovi|spigot)/i;
const known = new Map();

function judge({ label, program, args }, missing) {
  const all = [program, ...args].join(' ');
  if (ADWARE.test(label) || ADWARE.test(all)) return { level: 'bad', why: 'Name matches known adware' };
  if (/^(\/private)?\/(tmp|var\/tmp)\//.test(program) || program.startsWith('/Users/Shared/')) return { level: 'bad', why: 'Runs from a temporary or shared folder' };
  if (/(curl|wget)\b[^|]*\|\s*(ba|z)?sh\b/.test(all) || /base64\s+(-d|-D|--decode)/.test(all)) return { level: 'bad', why: 'Downloads or decodes code, then runs it' };
  if (/^com\.apple\./.test(label)) return { level: 'warn', why: 'Uses an Apple name outside the system folder' };
  if (program.split('/').some((s) => /^\.[^.]/.test(s))) return { level: 'warn', why: 'Runs from a hidden folder' };
  if (missing) return { level: 'warn', why: 'The program it starts no longer exists' };
  return { level: 'ok', why: '' };
}

async function scan() {
  reg.reset('startup');
  known.clear();
  const disabled = new Set();
  if (isMac) {
    const t = await run('launchctl', ['print-disabled', `gui/${process.getuid()}`]);
    for (const m of t.matchAll(/"([^"]+)"\s*=>\s*(disabled|true)/g)) disabled.add(m[1]);
    const s = await run('launchctl', ['print-disabled', 'system']);
    for (const m of s.matchAll(/"([^"]+)"\s*=>\s*(disabled|true)/g)) disabled.add(m[1]);
  }
  const out = [];
  for (const [dir, kind] of [[home('Library/LaunchAgents'), 'user'], [sys('Library/LaunchAgents'), 'shared'], [sys('Library/LaunchDaemons'), 'system']]) {
    for (const e of await list(dir)) {
      if (!e.name.endsWith('.plist')) continue;
      const file = path.join(dir, e.name);
      const pl = await readPlist(file);
      const label = String(pl?.Label || path.basename(e.name, '.plist'));
      const args = Array.isArray(pl?.ProgramArguments) ? pl.ProgramArguments.map(String) : [];
      const program = String(pl?.Program || args[0] || '');
      const missing = program.startsWith('/') && !(await exists(ROOT ? path.join(ROOT, program) : program));
      const id = reg.add('startup', file);
      const item = { id, label, program, kind, file, enabled: !disabled.has(label) && pl?.Disabled !== true, ...judge({ label, program, args }, missing) };
      known.set(id, item);
      out.push(item);
    }
  }
  const rank = { bad: 0, warn: 1, ok: 2 };
  return out.sort((a, b) => rank[a.level] - rank[b.level] || a.label.localeCompare(b.label));
}

async function toggle(id, on) {
  const it = known.get(id);
  if (!it) throw new Error('Scan the startup items again');
  if (!isMac) throw new Error('Only works on macOS');
  if (it.kind === 'system') {
    await admin(on ? '/bin/launchctl enable' : '/bin/launchctl disable', [`system/${it.label}`]);
    it.enabled = on;
    return on;
  }
  const dom = `gui/${process.getuid()}`;
  if (on) {
    await run('launchctl', ['enable', `${dom}/${it.label}`], { strict: true });
    await run('launchctl', ['bootstrap', dom, it.file]);
  } else {
    await run('launchctl', ['disable', `${dom}/${it.label}`], { strict: true });
    await run('launchctl', ['bootout', `${dom}/${it.label}`]);
  }
  it.enabled = on;
  return on;
}
module.exports = { scan, toggle, judge };
