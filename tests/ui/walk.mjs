// Walks through every page of the interface with the real engine and a fake Mac, and fails on any error.
//   cargo build -p brightwork-engine --example serve && node tests/ui/walk.mjs [folder for pictures]
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { strict as assert } from 'node:assert';
import { existsSync, rmSync } from 'node:fs';
import { join } from 'node:path';

const { chromium } = createRequire(import.meta.url)('playwright');
const out = process.argv[2], port = 7100 + Math.floor(Math.random() * 800);
const bin = join(process.env.CARGO_TARGET_DIR || 'target', 'debug/examples/serve');
const server = spawn(bin, [String(port)], { env: { ...process.env, BRIGHTWORK_RUNNING: 'com.talk.chat' } });
const root = await new Promise((ok) => server.stdout.on('data', (d) => ok(String(d).trim().split(' ')[1])));
const has = (p) => existsSync(join(root, p));
const browser = await chromium.launch();
const p = await browser.newPage({ viewport: { width: 1180, height: 780 }, reducedMotion: 'reduce' });
p.setDefaultTimeout(7000);
const errors = [];
p.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
p.on('pageerror', (e) => errors.push(e.stack || e.message));

const main = p.locator('main, #under');
const b = (n) => main.getByRole('button', { name: n, exact: true });
const tab = (n) => p.getByRole('tab', { name: n, exact: true }).click();
const nav = (n) => p.locator('#side').getByRole('button', { name: n }).click();
const sheet = (n) => p.locator('dialog').getByRole('button', { name: n, exact: true });
/** The bar with the buttons spans the page, from the sidebar to the right edge and down to the bottom, and nothing sticks out. */
const barFits = async () => assert.equal(await p.evaluate(() => {
  const r = (q) => document.querySelector(q).getBoundingClientRect(), f = r('.foot'), m = r('main'), s = r('#side');
  const out = [...document.querySelectorAll('.foot > *')].filter((e) => { const x = e.getBoundingClientRect(); return x.left < f.left || x.right > f.right; });
  return [f.left === s.right, f.right === innerWidth, f.bottom === innerHeight, m.bottom === f.top, s.bottom === innerHeight, out.length].join();
}), 'true,true,true,true,true,0');
const shot = async (n) => { if (out) { await p.waitForTimeout(250); await p.screenshot({ path: join(out, `${n}.png`) }); } };

try {
  await p.goto(`http://127.0.0.1:${port}/`);
  await main.getByText('Welcome aboard').waitFor();
  await b('Start').click();
  await b('Start checkup').waitFor(); await shot('01-start');
  // Results appear one by one. The last step is slowed down so that this can be seen.
  await p.route('**/call', async (r) => { if (r.request().postData().includes('"duplicates"')) await p.waitForTimeout(900); await r.continue(); }, { times: 40 });
  await b('Start checkup').click();
  await main.getByText('Step 6 of 6').waitFor({ timeout: 30000 }); await main.getByText('No known malware').waitFor(); await shot('02a-running');
  await b('Look through it').waitFor({ timeout: 30000 }); await shot('02-checkup');

  await nav('Cleanup'); await main.getByText('App caches').first().waitFor(); await shot('03-cleanup'); await barFits();
  await main.getByRole('button', { name: /^Developer files/ }).click(); await main.getByText('JetBrains editors').waitFor(); await main.getByText('Homebrew downloads').click(); await shot('04-developer');
  await b('Clean').click(); await p.locator('dialog').getByText('You can undo that for').waitFor(); await shot('05-sheet');
  await sheet('Cancel').click(); assert(has('Users/me/Library/Caches/com.acme.paint'), 'cancelling removes nothing');
  await b('Clean').click(); await sheet('Clean').click();
  await p.locator('#bar').getByRole('button', { name: /^Undo/ }).waitFor(); assert(!has('Users/me/Library/Caches/com.acme.paint')); await shot('06-undo');
  await p.locator('#bar').getByRole('button', { name: /^Undo/ }).click(); await p.locator('#bar').getByText('Everything is back').waitFor(); assert(has('Users/me/Library/Caches/com.acme.paint/a.bin') && has('Users/me/Downloads/film.mp4.crdownload'));
  await tab('Make room'); await b('Look for files').click(); await main.getByText('you have to decide yourself').waitFor(); await shot('07-room');

  await nav('Files'); await b('Look for files').click(); await main.getByText('No file in your home').or(main.getByText('trip.mov')).first().waitFor(); await shot('08-large');
  await tab('Duplicates'); await main.getByText('Probably the original').waitFor(); await b('Tick all extra copies').click(); await shot('09-duplicates');
  await b('Merge').click(); await p.locator('dialog').getByText('will share storage').waitFor(); await sheet('Merge').click(); await p.locator('#bar').getByText('saved by merging').waitFor(); await main.getByText('No copies').waitFor(); assert(has('Users/me/Desktop/report copy.pdf'), 'merging keeps every file');
  await tab('Similar pictures'); await b('Compare pictures').click(); await b('Tick all but the best').click(); await p.waitForTimeout(700); await shot('10-similar');
  assert.equal(await main.locator('.thumbs').count(), 2);
  await b('Move to Trash').click(); await sheet('Move to Trash').click(); await p.locator('#bar').getByText('moved to the Trash').waitFor(); assert(has('Users/me/Pictures/Trip/harbour.png') && !has('Users/me/Pictures/Trip/harbour small.jpg'));
  await tab('Downloads'); await b('Look for files').click(); await main.getByText('Paint.dmg').first().waitFor();
  await main.getByLabel('Choose Paint.dmg').check(); await b('Move to Trash').click(); await sheet('Move to Trash').click(); await p.locator('#bar').getByRole('button', { name: 'Put back' }).waitFor(); assert(!has('Users/me/Downloads/Paint.dmg'));
  await p.locator('#bar').getByRole('button', { name: 'Put back' }).click(); await p.locator('#bar').getByText('Everything is back').waitFor(); assert(has('Users/me/Downloads/Paint.dmg'));
  await tab('iCloud'); await b('Look for files').click(); await main.getByText('talk.key').first().waitFor();

  await nav('Space map'); await b('Map my home folder').click(); await main.locator('.map button').first().waitFor(); await main.locator('.map button').first().hover(); await shot('11-space');
  await main.locator('.map').getByRole('button', { name: /^Movies/ }).click(); await main.getByText('trip.mov').first().waitFor(); await b('Home').click();

  await nav('Applications'); await b('List apps').or(main.getByPlaceholder('Find an app')).first().click(); await main.getByText('Notes Pro').first().waitFor(); await shot('12-apps');
  await main.getByLabel('Choose Paint', { exact: true }).check(); await b('Continue').click(); await b('Uninstall').waitFor(); await shot('13-uninstall'); await barFits();
  await p.setViewportSize({ width: 900, height: 600 }); await barFits(); await p.setViewportSize({ width: 1180, height: 780 });
  // An open review must not take the tabs away from other pages, and it is still there afterwards.
  await nav('Protection'); await p.getByRole('tab', { name: 'Startup items' }).waitFor(); await nav('Applications'); await b('Uninstall').waitFor();
  await b('Uninstall').click(); await sheet('Uninstall').click(); await p.locator('#bar').getByText('moved to the Trash').waitFor(); assert(!has('Applications/Paint.app') && has('Applications/Paint Beta.app'));
  await tab('Updates'); await main.getByText('newest is 9.0').waitFor(); await shot('14-updates');
  await tab('Leftovers'); await b('Look for leftovers').click(); await main.getByText('org.longgone').first().waitFor(); await shot('15-leftovers');
  await tab('Plug-ins'); await b('List plug-ins').click(); await main.getByText('No plug-ins').waitFor();

  await nav('Protection'); await main.getByText('compared with').waitFor(); await shot('16-malware');
  await tab('Startup items'); await main.getByText('It downloads or unpacks code').waitFor(); await main.getByText('Places adware likes').waitFor(); await shot('17-startup');
  await tab('Traces'); await b('Look for traces').click(); await main.getByLabel('Choose Chrome: History').check(); await shot('18-traces'); await b('Clear').click(); await sheet('Clear').click(); await p.locator('#bar').getByText('cleaned').waitFor(); assert(!has('Users/me/Library/Application Support/Google/Chrome/Default/History') && has('Users/me/Library/Application Support/Google/Chrome/Default/Bookmarks'));
  await tab('Extensions and Wi-Fi'); await b('List them').click(); await main.getByText('Coupon Helper').waitFor(); await tab('Permissions'); await b('Show permissions').click(); await main.getByText('No app asked').waitFor(); await tab('Security settings'); await main.getByText('Disk encryption').waitFor(); await shot('19-security');

  await nav('Speed'); await main.getByText('Apps that are open').waitFor(); await p.waitForTimeout(3300); await shot('20-memory');
  await tab('Health'); await main.getByText('of the charge it could hold').waitFor(); await shot('21-health'); await tab('Fixes'); await main.getByText('Thumbnails are blank').waitFor(); await shot('22-fixes');
  await nav('History'); await main.getByText('What you removed').waitFor(); await main.locator('.chart').hover(); await shot('23-history');
  await main.getByRole('button', { name: /Put back everything from Uninstalled Paint/ }).click(); await p.locator('#bar').getByText('put back').waitFor(); assert(has('Applications/Paint.app'));
  // A page that fails says so and offers a way out, instead of staying empty.
  await p.evaluate(() => { window.brightwork.S.data.history = { items: 5 }; window.brightwork.render(); }); await main.getByText('This page could not be shown').waitFor(); await b('Start over').click(); await main.getByText('What you removed').waitFor();
  await nav('Settings'); await main.getByText('Self-test: 8 of 8 checks passed').click(); await main.getByText('Leaves important places alone').waitFor(); await b('Copy report').click(); await b('5 min').click(); await shot('24-settings');
  await p.setViewportSize({ width: 320, height: 480 }); await p.goto(`http://127.0.0.1:${port}/menu.html`); await p.getByText('Processor').waitFor(); await p.waitForTimeout(2500); await shot('25-menu');
  assert.deepEqual(errors, []);
  console.log('Every page works.');
} catch (e) {
  console.error(e.message.split('\n').slice(0, 14).join('\n'), (e.stack || '').split('\n').filter((l) => l.includes('walk.mjs')).join('\n'));
  console.error('page errors:', errors.slice(0, 5));
  if (out) await p.screenshot({ path: join(out, 'failed.png') });
  process.exitCode = 1;
} finally {
  await browser.close();
  server.kill();
  if (root.includes('brightwork-ui-')) rmSync(root, { recursive: true, force: true });
}
