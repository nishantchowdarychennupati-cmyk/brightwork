'use strict';
const { run, exists } = require('./util');

function newer(a, b) {
  const p = (v) => String(v).split(/[^0-9]+/).filter(Boolean).map(Number);
  const x = p(a), y = p(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  return false;
}
// Newest stable release in a Sparkle feed, the format most Mac apps outside the App Store publish.
function parseFeed(xml) {
  let best = null;
  for (const [, item] of xml.matchAll(/<item\b[^>]*>([\s\S]*?)<\/item>/g)) {
    if (/<sparkle:channel>/.test(item)) continue;
    const g = (k) => (new RegExp(`<sparkle:${k}>\\s*([^<]+?)\\s*<`).exec(item) || new RegExp(`sparkle:${k}="([^"]+)"`).exec(item))?.[1];
    const r = { build: g('version') || '', version: g('shortVersionString') || '' };
    if ((r.build || r.version) && (!best || newer(r.build || r.version, best.build || best.version))) best = r;
  }
  return best;
}
async function get(url) {
  if (!/^https:\/\//.test(url)) return null;
  try { const r = await fetch(url, { signal: AbortSignal.timeout(12000), headers: { 'User-Agent': 'Mozilla/5.0' } }); return r.ok ? await r.text() : null; } catch { return null; }
}
let casks = new Set();
async function brew() {
  for (const p of ['/opt/homebrew/bin/brew', '/usr/local/bin/brew']) if (await exists(p)) return p;
  return null;
}
async function check(apps, onProgress = () => {}) {
  const out = []; let done = 0, unchecked = 0;
  const jobs = [...apps];
  await Promise.all(Array.from({ length: 6 }, async () => {
    for (let a; (a = jobs.shift());) {
      onProgress({ done: done++, total: apps.length, label: a.name });
      if (a.store) {
        const t = await get(`https://itunes.apple.com/lookup?entity=macSoftware&bundleId=${encodeURIComponent(a.bundle)}`);
        let r; try { r = JSON.parse(t).results[0]; } catch { /* no answer */ }
        if (!r) unchecked++;
        else if (newer(r.version, a.version)) out.push({ kind: 'store', appId: a.id, name: a.name, from: a.version, to: r.version, key: String(r.trackId) });
      } else if (a.feed) {
        const t = await get(a.feed); const f = t && parseFeed(t);
        if (!f) unchecked++;
        else if (f.build && a.build ? newer(f.build, a.build) : newer(f.version, a.version)) out.push({ kind: 'app', appId: a.id, name: a.name, from: a.version, to: f.version || f.build });
      } else unchecked++;
    }
  }));
  const b = await brew();
  casks = new Set();
  if (b) {
    try { for (const c of JSON.parse(await run(b, ['outdated', '--cask', '--json=v2'])).casks) { casks.add(c.name); out.push({ kind: 'brew', name: c.name, from: [].concat(c.installed_versions).join(', '), to: c.current_version, key: c.name }); } } catch { /* nothing to report */ }
  }
  return { items: out.sort((x, y) => x.name.localeCompare(y.name)), unchecked };
}
async function upgrade(name) {
  if (!casks.has(name)) throw new Error('Check for updates again first');
  await run(await brew(), ['upgrade', '--cask', name], { strict: true });
}
module.exports = { newer, parseFeed, check, upgrade };
