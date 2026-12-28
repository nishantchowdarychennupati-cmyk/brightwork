// Clicks through the real app from the inside. See app/src/tour.rs.
(async () => {
  const { invoke } = window.__TAURI__.core;
  const app = (name, ...args) => invoke('app', { name: `tour:${name}`, args });
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const errors = [];
  window.addEventListener('error', (e) => errors.push(e.message));
  window.addEventListener('unhandledrejection', (e) => errors.push(String(e.reason && e.reason.message || e.reason)));
  const until = async (what, f, ms = 25000) => {
    const end = Date.now() + ms;
    for (;;) { const r = f(); if (r) return r; if (Date.now() > end) throw new Error(`waited too long for: ${what}`); await sleep(80); }
  };
  const seen = (e) => e.getClientRects().length > 0;
  const button = (name, root = document) => [...root.querySelectorAll('button')].find((b) => seen(b) && !b.disabled && (b.textContent.trim() === name || b.getAttribute('aria-label') === name || (name.endsWith('*') && b.textContent.trim().startsWith(name.slice(0, -1)))));
  const click = async (name, root) => (await until(`button "${name}"`, () => button(name, root && document.querySelector(root)))).click();
  const text = (t, root = '#main') => until(`text "${t}"`, () => document.querySelector(root).textContent.includes(t));
  const exists = async (path, want) => { const is = await app('exists', path); if (is !== want) throw new Error(`${path} should ${want ? '' : 'not '}exist`); };
  const picture = async (name) => { await sleep(700); await app('picture', name); };
  const page = (n) => click(`${n}*`, '#side'), tab = (n) => click(n, '.tabs');
  let at = '';
  const step = async (name, f) => { at = name; await f(); await app('say', name); };

  try {
    await step('welcome', async () => { if (button('Continue anyway')) await click('Continue anyway'); if (button('Start') || button('Later')) { await picture('01-welcome'); await click(button('Start') ? 'Start' : 'Later'); } });
    await step('checkup', async () => { await picture('02-start'); await click('Start checkup'); await until('the results', () => button('Look through it'), 60000); await sleep(1800); await picture('03-checkup'); });
    await step('cleanup and undo', async () => {
      await page('Cleanup'); await text('App caches'); await picture('04-cleanup');
      await click('Clean', '.foot'); await text('You can undo that for', '#sheet'); await picture('05-question'); await click('Clean', '#sheet');
      await until('undo', () => button('Undo (*', document.getElementById('bar')));
      await exists('Users/me/Library/Caches/com.acme.paint', false); await picture('06-undo');
      await click('Undo (*', '#bar'); await text('Everything is back', '#bar'); await exists('Users/me/Library/Caches/com.acme.paint/a.bin', true);
    });
    await step('make room', async () => { await tab('Make room'); await click('Look for files', '#main'); await text('you have to decide yourself'); await picture('07-room'); });
    await step('duplicates', async () => {
      await page('Files'); await tab('Duplicates'); await text('Probably the original'); await click('Tick all extra copies'); await picture('08-duplicates');
      await click('Merge', '.foot'); await text('will share storage', '#sheet'); await click('Merge', '#sheet'); await until('the merge', () => document.getElementById('bar').textContent.includes('saved by merging'));
      await exists('Users/me/Desktop/report copy.pdf', true);
    });
    await step('similar pictures', async () => { await tab('Similar pictures'); await click('Compare pictures'); await text('has the most detail'); await sleep(900); await picture('09-similar'); });
    await step('space map', async () => { await page('Space map'); await click('Map my home folder'); await until('the map', () => document.querySelector('.map button')); await picture('10-space'); });
    await step('uninstall and put back', async () => {
      await page('Applications'); if (button('List apps')) await click('List apps'); await text('Notes Pro'); await until('all sizes', () => ![...document.querySelectorAll('[data-app]')].some((e) => e.textContent === '…'));
      const box = await until('Paint', () => document.querySelector('[aria-label="Choose Paint"]')); box.click(); await click('Continue', '.foot'); await text('What the app saved'); await picture('11-uninstall');
      await click('Uninstall', '.foot'); await click('Uninstall', '#sheet'); await until('the removal', () => document.getElementById('bar').textContent.includes('moved to the Trash'));
      await exists('Applications/Paint.app', false); await exists('Applications/Paint Beta.app', true);
      await page('History'); await text('Uninstalled Paint'); await picture('12-history'); await click('Put back everything from Uninstalled Paint'); await text('put back', '#bar'); await exists('Applications/Paint.app', true);
    });
    await step('protection', async () => { await page('Protection'); await text('compared with'); await tab('Startup items'); await text('It downloads or unpacks code'); await picture('13-startup'); await tab('Security settings'); await text('Disk encryption'); await picture('14-security'); });
    await step('speed', async () => { await page('Speed'); await text('Apps that are open'); await sleep(3500); await picture('15-memory'); await tab('Health'); await text('This Mac'); await picture('16-health'); await tab('Fixes'); await text('Thumbnails are blank'); });
    await step('settings', async () => { await page('Settings'); await text('Leave these alone'); await picture('17-settings'); });
    const mac = navigator.userAgent.includes('Macintosh');
    const shown = (label, want) => until(`the ${label} window to ${want ? 'open' : 'close'}`, () => shown.is === want || (app('window', label).then((w) => { shown.at = w; shown.is = !!w; }), false), 12000);
    const press = async (x, y) => { shown.is = undefined; await app('click', x, y); await sleep(700); };
    await step('a click in the window', async () => {
      if (!mac) return;
      const w = await app('window', 'main'), r = [...document.querySelectorAll('#side button')].find((b) => b.textContent.startsWith('Files')).getBoundingClientRect();
      await press(w[0] + r.left + r.width / 2, w[1] + r.top + r.height / 2);
      await until('the Files page after a real click', () => document.body.dataset.page === 'files', 8000);
    });
    await step('menu bar', async () => {
      if (!mac) { await app('panel'); await sleep(3500); await picture('18-panel'); await app('panel'); return; }
      const icon = await app('icon');
      await press(...icon); await shown('panel', true); await sleep(3000); await picture('18-panel');
      await press(...icon); await shown('panel', false);
      await press(...icon); await shown('panel', true);
      const m = await app('window', 'main'); await press(m[0] + m[2] / 2, m[1] + m[3] - 30); await shown('panel', false);
    });
    await step('an app in the Trash', async () => {
      await app('trash', 'Applications/Chat.app'); await sleep(9000); await picture('19-notice');
      if (!mac) return;
      shown.is = undefined; await shown('notice', true);
      const [x, y] = shown.at;
      await press(x + 137, y + 83); await shown('notice', false); await text('Chat is in the Trash'); await picture('20-after-the-app');
    });
    await app('end', errors.length ? `errors on the page: ${errors.slice(0, 5).join(' | ')}` : '');
  } catch (e) {
    try { await app('picture', 'failed'); } catch { /* the message matters more */ }
    await app('end', `failed at "${at}": ${e.message}. Page errors: ${errors.slice(0, 5).join(' | ') || 'none'}`);
  }
})();
