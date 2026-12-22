'use strict';
// Drives the real app against the fake Mac. Needs Playwright.
const { _electron } = require('playwright'), assert = require('assert'), fs = require('fs'), path = require('path');
(async () => {
  const root = require('./fixture')(); const out = process.argv[2]; const errors = []; const has = (p) => fs.existsSync(path.join(root, p));
  const app = await _electron.launch({ executablePath: require('electron'), args: [...(process.platform === 'linux' ? ['--no-sandbox'] : []), path.join(__dirname, '..')], env: { ...process.env, BRIGHTWORK_ROOT: root, BRIGHTWORK_RUNNING: 'com.acme.chat' } });
  // Two versions of one picture, plus a different one
  const pics = await app.evaluate(({ nativeImage }) => {
    const w = 640, h = 480, make = (f) => { const b = Buffer.alloc(w * h * 4); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const v = f(x, y) + (x * 7919 + y * 104729) % 9; b.set([v, v * 0.8, 255 - v, 255], (y * w + x) * 4); } return nativeImage.createFromBitmap(b, { width: w, height: h }); };
    const a = make((x, y) => 110 + 100 * Math.sin(x / 60) * Math.cos(y / 70)), c = make((x, y) => 110 + 100 * Math.cos(x / 35 + y / 50));
    return { 'beach.png': a.toPNG().toString('base64'), 'beach small.jpg': a.resize({ width: 500 }).toJPEG(95).toString('base64'), 'hill.png': c.toPNG().toString('base64') };
  });
  fs.mkdirSync(path.join(root, 'Users/me/Pictures/Trip'));
  for (const [n, d] of Object.entries(pics)) fs.writeFileSync(path.join(root, 'Users/me/Pictures/Trip', n), Buffer.from(d, 'base64'));
  const answer = (n) => app.evaluate(({ dialog }, r) => { dialog.showMessageBox = async () => ({ response: r }); }, n);
  const p = await app.firstWindow(); p.setDefaultTimeout(6000); p.on('console', (m) => m.type() === 'error' && errors.push(m.text())); p.on('pageerror', (e) => errors.push(e.message));
  const shot = async (n) => out && p.screenshot({ path: path.join(out, `${n}.png`) });
  const nav = (n) => p.locator('nav').getByRole('button', { name: n }).click();
  const b = (n) => p.locator('main').getByRole('button', { name: n, exact: true });
  const tab = (n) => p.locator('.tabs').getByRole('button', { name: n, exact: true }).click();
  await p.getByText('free of').waitFor(); await shot('1-start'); await b('Scan').click(); await b('Run').waitFor(); await shot('2-checkup');
  await nav('Cleanup'); await p.getByText('App caches').click(); await shot('3-cleanup');
  await answer(1); await b('Remove selected').click(); await b('Remove selected').waitFor(); assert(has('Users/me/Library/Caches/com.acme.paint'), 'cancel keeps files');
  await answer(0); await nav('Checkup'); await b('Run').click(); await p.getByText('freed').waitFor(); assert(!has('Users/me/Library/Caches/com.acme.paint'));
  await nav('Protection'); await p.getByText('Downloads or decodes code').waitFor(); await shot('4-startup');
  await tab('Privacy'); await b('Scan').click(); await p.locator('summary', { hasText: 'Chrome' }).click(); await p.getByLabel('Select History and download list').check(); await b('Remove selected').click(); await p.getByText('Nothing found').waitFor();
  await tab('Virus scan'); await b('Scan').click(); await p.getByText('ClamAV is not installed').waitFor(); await tab('App permissions'); await b('Scan').click(); await p.getByText('No app has been given').waitFor();
  await nav('Performance'); await shot('5-tasks'); await tab('Activity'); await p.locator('#procs .row').first().waitFor();
  await nav('Applications'); await b('Uninstall Paint').click(); await b('Reset app').waitFor(); await shot('6-uninstall'); await b('Uninstall').click(); await b('Uninstall Paint Beta').waitFor(); assert(!has('Applications/Paint.app'));
  await tab('Updates'); await p.getByText('could not be checked').waitFor(); await tab('Leftovers'); await b('Scan').click(); await p.getByText('org.longgone').first().waitFor(); await tab('Extensions'); await b('Scan').click(); await p.getByText('Old.qlgenerator').first().waitFor();
  await nav('Clutter'); await b('Scan').click(); await p.getByText('trip.mov').first().waitFor(); await tab('Similar photos'); await b('Scan').click(); await b('Select all but the largest').click(); assert.equal(await p.locator('.thumbs img').count(), 2); await shot('7-similar'); await b('Move to Trash').click(); await p.getByText('Nothing found').waitFor(); assert(has('Users/me/Pictures/Trip/beach.png'));
  await tab('Duplicates'); await b('Select all but the oldest').click(); await b('Move to Trash').click(); await p.getByText('Nothing found').waitFor(); await tab('Downloads'); await b('Scan').click(); await p.getByText('Paint.dmg').first().waitFor();
  await nav('Space map'); await b('Map my home folder').click(); await b('Up one level').waitFor(); await shot('8-space'); await b('Open Library').click(); await p.getByText('Application Support').first().waitFor();
  await nav('Cloud files'); await b('Scan').click(); await p.getByText('talk.key').first().waitFor();
  await app.evaluate(({ BrowserWindow }) => { const w = BrowserWindow.getAllWindows()[0]; w.setMinimumSize(320, 430); w.setSize(320, 430); return w.loadURL(w.webContents.getURL().replace('index.html', 'menu.html')); }); await p.getByText('Processor').waitFor(); await shot('9-menu');
  assert.deepEqual(errors, []); await app.close(); fs.rmSync(root, { recursive: true, force: true }); console.log('UI walk-through passed');
})().catch((e) => { console.error(e); process.exit(1); });
