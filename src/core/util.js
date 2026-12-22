'use strict';
const fs = require('fs/promises');
const path = require('path');
const os = require('os');
const { execFile } = require('child_process');

const isMac = process.platform === 'darwin';
// BRIGHTWORK_ROOT points the whole app at a fake Mac for tests. Real use leaves it unset.
const ROOT = process.env.BRIGHTWORK_ROOT || '';
const HOME = ROOT ? path.join(ROOT, 'Users/me') : os.homedir();
const home = (...p) => path.join(HOME, ...p);
const sys = (...p) => path.join(ROOT || '/', ...p);

// Resolves with stdout even on a non-zero exit: du and friends exit 1 on one unreadable folder.
function run(cmd, args, { strict = false, timeout = 0 } = {}) {
  return new Promise((resolve, reject) => {
    execFile(cmd, args, { maxBuffer: 256 * 1024 * 1024, timeout }, (err, stdout, stderr) => {
      if (err && strict) reject(new Error((stderr || err.message).trim()));
      else resolve(stdout || '');
    });
  });
}

async function list(dir) {
  try { return await fs.readdir(dir, { withFileTypes: true }); } catch { return []; }
}
async function stat(p) {
  try { return await fs.lstat(p); } catch { return null; }
}
const exists = async (p) => !!(await stat(p));

// On-disk size in bytes for each path.
async function sizes(paths) {
  const out = new Map();
  for (let i = 0; i < paths.length; i += 100) {
    const text = await run('du', ['-sk', '--', ...paths.slice(i, i + 100)]);
    for (const line of text.split('\n')) {
      const m = /^\s*(\d+)\s+(.*)$/.exec(line);
      if (m) out.set(m[2], Number(m[1]) * 1024);
    }
  }
  return out;
}

const decode = (s) => s
  .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)))
  .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
  .replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"')
  .replace(/&apos;/g, "'").replace(/&amp;/g, '&');

function parsePlist(xml) {
  const body = xml.replace(/<!--[\s\S]*?-->/g, '');
  const re = /<(\/?)(dict|array|key|string|integer|real|true|false|date|data)\s*(\/?)>/g;
  let m;
  const text = (tag) => {
    const end = body.indexOf(`</${tag}>`, re.lastIndex);
    if (end < 0) throw new Error('Malformed plist');
    const s = body.slice(re.lastIndex, end);
    re.lastIndex = end + tag.length + 3;
    return decode(s);
  };
  const value = (t) => {
    const [, , tag, empty] = t;
    if (tag === 'true' || tag === 'false') return tag === 'true';
    if (tag === 'dict') {
      const o = {};
      if (empty) return o;
      while ((m = re.exec(body)) && !m[1]) {
        const k = text('key');
        m = re.exec(body);
        if (!m) break;
        o[k] = value(m);
      }
      return o;
    }
    if (tag === 'array') {
      const a = [];
      if (empty) return a;
      while ((m = re.exec(body)) && !m[1]) a.push(value(m));
      return a;
    }
    if (empty) return '';
    const s = text(tag);
    return tag === 'integer' || tag === 'real' ? Number(s) : s;
  };
  m = re.exec(body);
  return m ? value(m) : null;
}

async function readPlist(file) {
  try {
    // plutil turns binary plists into XML
    const xml = isMac
      ? await run('plutil', ['-convert', 'xml1', '-o', '-', file], { strict: true })
      : await fs.readFile(file, 'utf8');
    return parsePlist(xml);
  } catch { return null; }
}

// Runs a fixed shell prefix as root. Arguments are quoted by AppleScript, never pasted into the command.
function admin(prefix, args = []) {
  return run('osascript', ['-e', 'on run argv', '-e', 'set c to item 1 of argv', '-e', 'repeat with i from 2 to count of argv',
    '-e', 'set c to c & " " & quoted form of (item i of argv)', '-e', 'end repeat', '-e', 'do shell script c with administrator privileges', '-e', 'end run', prefix, ...args], { strict: true });
}
module.exports = { admin, isMac, ROOT, HOME, home, sys, run, list, stat, exists, sizes, parsePlist, readPlist };
