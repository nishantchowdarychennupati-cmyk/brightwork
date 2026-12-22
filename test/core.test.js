'use strict';
const test = require('node:test'), assert = require('node:assert/strict'), fs = require('fs'), path = require('path');
const root = require('./fixture')();
process.env.BRIGHTWORK_ROOT = root; process.env.BRIGHTWORK_RUNNING = 'com.acme.chat';
const H = (...p) => path.join(root, 'Users/me', ...p);
const reg = require('../src/core/registry'), junk = require('../src/core/junk'), clutter = require('../src/core/clutter');
const apps = require('../src/core/apps'), startup = require('../src/core/startup'), system = require('../src/core/system'), { parsePlist } = require('../src/core/util');
const trashed = []; const trash = async (p) => { trashed.push(p); fs.rmSync(p, { recursive: true }); };
test.after(() => fs.rmSync(root, { recursive: true, force: true }));

test('plist parser', () => assert.deepEqual(parsePlist('<plist><dict><key>a</key><dict/><key>b</key><array><integer>3</integer><false/></array><key>c &amp; d</key><string>x&lt;y</string></dict></plist>'), { a: {}, b: [3, false], 'c & d': 'x<y' }));
test('junk scan picks safe defaults and cleans only those', async () => {
  const cats = await junk.scan(); const all = cats.flatMap((c) => c.items); const by = (n) => all.find((i) => i.name === n);
  assert.equal(by('com.acme.paint').selected, true);
  assert.equal(by('com.acme.chat').selected, false, 'open app');
  assert.equal(by('Chat: Cache').selected, false, 'open app');
  assert.equal(by('com.apple.Safari'), undefined); assert.equal(by('Notebook: Cache'), undefined); assert.equal(by('fresh.crdownload'), undefined);
  for (const n of ['Homebrew', 'old.zip', 'Paint.dmg']) assert.equal(by(n).selected, false);
  const r = await reg.clean(all.filter((i) => i.selected).map((i) => i.id), trash);
  assert.deepEqual(r.failed, []); assert.ok(r.freed > 4e6);
  assert.ok(!fs.existsSync(H('Library/Caches/com.acme.paint'))); assert.ok(fs.existsSync(H('Library/Caches/com.acme.chat'))); assert.ok(fs.existsSync(H('.Trash/old.zip')));
  assert.deepEqual(trashed, [H('Downloads/film.crdownload')]);
});
test('guard refuses protected, outside and symlink-escape paths', async () => {
  fs.mkdirSync(path.join(root, 'outside')); fs.writeFileSync(path.join(root, 'outside/f'), 'x'); fs.symlinkSync(path.join(root, 'outside'), H('Library/Caches/esc'));
  const bad = [[H('Library/Caches')], [H()], [H('Documents/report.pdf')], [path.join(root, 'outside/f')], [H('Library/Caches/esc/f')], [H('Library/Caches/../../Documents')]].map(([p]) => reg.add('t', p, { mode: 'delete' }));
  bad.push(reg.add('t', H('Documents')), reg.add('t', path.join(root, 'outside/f')));
  const r = await reg.clean([...bad, 'nope'], trash); assert.equal(r.done.length, 0); assert.equal(r.failed.length, bad.length);
  const link = reg.add('t', H('Library/Caches/esc'), { mode: 'delete' }); assert.equal((await reg.clean([link], trash)).done.length, 1); assert.ok(fs.existsSync(path.join(root, 'outside/f')));
});
const protect = require('../src/core/protect'), updates = require('../src/core/updates');
test('admin items go through the admin remover only, direct children only', async () => {
  const cats = await junk.scan(); const it = cats.find((c) => c.id === 'shared').items[0]; assert.equal(it.selected, false);
  const nested = reg.add('t', path.join(root, 'Library/Caches/com.vendor.shared/x'), { mode: 'admin' }); const got = [];
  const r = await reg.clean([it.id, nested], trash, undefined, { adminRemove: async (p) => got.push(...p) }); assert.deepEqual(got, [path.join(root, 'Library/Caches/com.vendor.shared')]); assert.equal(r.failed.length, 1);
  const stick = cats.find((c) => c.id === 'trash').items.find((i) => i.name === 'gone.bin'); assert.equal((await reg.clean([stick.id], trash)).done.length, 1);
});
test('privacy: needs the browser closed, keeps bookmarks', async () => {
  const g = await protect.privacy(); const i = g.find((x) => x.id === 'Chrome').items[0]; const D = H('Library/Application Support/Google/Chrome/Default');
  assert.equal((await reg.clean([i.id], trash, undefined, { running: ['com.google.Chrome'] })).done.length, 0);
  assert.equal((await reg.clean([i.id], trash)).done.length, 1); assert.deepEqual(fs.readdirSync(D), ['Bookmarks']);
});
test('permissions, updates, versions', () => {
  assert.deepEqual(protect.parseGrants('kTCCServiceCamera|us.zoom.xos\nkTCCServiceCamera|com.apple.x\n').map((g) => [g.title, g.client]), [['Camera', 'us.zoom.xos']]);
  assert.ok(updates.newer('2.10', '2.9.4')); assert.ok(!updates.newer('2.0', '2'));
  assert.deepEqual(updates.parseFeed('<item><sparkle:channel>beta</sparkle:channel><enclosure sparkle:version="99"/></item><item><enclosure sparkle:version="12" sparkle:shortVersionString="1.2"/></item><item><sparkle:version>9</sparkle:version></item>'), { build: '12', version: '1.2' });
});
test('virus scan never reports clean when it failed', async () => {
  const bin = path.join(root, 'clam'); process.env.BRIGHTWORK_CLAMSCAN = bin; const sh = (t) => fs.writeFileSync(bin, `#!/bin/sh\n${t}\n`, { mode: 0o755 });
  sh('echo no database >&2; exit 2'); await assert.rejects(protect.virus(), /did not finish/);
  sh('exit 0'); assert.deepEqual((await protect.virus()).items, []);
  sh(`echo "${H('Downloads/Paint.dmg')}: Osx.Test-1 FOUND"; exit 1`); assert.equal((await protect.virus()).items[0].tag, 'Osx.Test-1');
});
test('leftovers of removed apps, extensions, cloud, downloads', async () => {
  assert.deepEqual((await apps.orphans()).map((i) => i.name), ['org.longgone.tool.plist']); assert.equal((await apps.extensions()).length, 1);
  const c = await clutter.cloud(); assert.equal(c[0].name, 'talk.key'); assert.equal((await reg.clean([c[0].id], trash)).done.length, 0); assert.ok((await clutter.downloads()).length);
});
test('large files', async () => { const l = await clutter.large(); assert.deepEqual(l.map((f) => f.name), ['trip.mov']); });
test('duplicates: exact, no hard links or packages, never the last copy', async () => {
  let g = await clutter.duplicates(); assert.equal(g.length, 1); assert.equal(g[0].files.length, 2);
  let r = await reg.clean(g[0].files.map((f) => f.id), trash); assert.equal(r.done.length, 0);
  fs.appendFileSync(g[0].files[0].path, 'edit'); r = await reg.clean([g[0].files[1].id], trash); assert.equal(r.done.length, 0, 'survivor changed');
  fs.copyFileSync(g[0].files[1].path, g[0].files[0].path); g = await clutter.duplicates();
  r = await reg.clean([g[0].files[1].id], trash); assert.equal(r.done.length, 1); assert.ok(fs.existsSync(g[0].files[0].path));
});
test('uninstaller matches its own files only', async () => {
  const list = await apps.scan(); assert.ok(!list.some((a) => a.name === 'Safari'));
  const x = await apps.leftovers(list.find((a) => a.name === 'Paint').id);
  assert.deepEqual(x.map((i) => [i.name, i.selected]).sort(), [['ABCDE12345.com.acme.paint', true], ['Paint', false], ['com.acme.paint.plist', true]]);
});
test('startup checks', async () => { const s = await startup.scan(); assert.deepEqual(s.map((i) => [i.label, i.level]), [['com.sneaky', 'bad'], ['com.gone', 'warn'], ['com.acme.helper', 'ok']]); });
test('space map and stats', async () => {
  const s = await system.space(); assert.equal(s.parent, path.join(root, 'Users')); assert.ok(s.items[0].id); assert.equal(s.items.find((i) => i.name === 'Library').id, undefined); assert.equal(s.items[0].name, 'Movies'); await assert.rejects(system.space('/etc'));
  assert.ok((await system.stats()).disk.total > 0); assert.ok((await system.processes()).length);
  assert.equal(system.parseVmStat('(page size of 16384 bytes)\nAnonymous pages:   10.\nPages purgeable:  2.\nPages wired down:   5.\nPages occupied by compressor:  1.'), 14 * 16384);
});
