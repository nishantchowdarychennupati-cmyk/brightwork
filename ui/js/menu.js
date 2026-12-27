// The panel under the menu bar icon.

import { h, call, app, size, rate, btn, level, face, count } from './lib.js';
import { spark } from './charts.js';

const past = { cpu: [], down: [] };
const keep = (k, v) => { past[k].push(v || 0); if (past[k].length > 40) past[k].shift(); };
let apps = [], can = null;

async function draw() {
  if (document.hidden) return;
  let L;
  try { L = await call('live'); } catch { return; }
  if (L.cpu !== null) keep('cpu', L.cpu);
  if (L.net) keep('down', L.net.down);
  const words = { normal: '', high: ', getting short', critical: ', used up' };
  document.getElementById('panel').replaceChildren(
    h('section', null, h('h3', null, 'Disk'), h('div', { class: 'big' }, `${size(L.disk.free)} free`), h('div', { css: { margin: '6px 0 2px' } }, level(1 - L.disk.free / L.disk.total))),
    h('div', { class: 'pair' },
      h('section', null, h('h3', null, 'Processor'), h('div', { class: 'big' }, L.cpu === null ? '…' : `${Math.round(L.cpu * 100)}%`), spark(past.cpu, 1)),
      L.mem && h('section', null, h('h3', null, `Memory${words[L.mem.pressure] || ''}`), h('div', { class: 'big' }, `${Math.round((L.mem.used / L.mem.total) * 100)}%`), h('div', { css: { 'margin-top': '14px' } }, level(L.mem.used / L.mem.total)))),
    h('div', { class: 'pair' },
      L.net && h('section', null, h('h3', null, 'Network'), h('div', { class: 'big' }, rate(L.net.down)), spark(past.down)),
      L.battery && h('section', null, h('h3', null, L.battery.charging ? 'Plugged in' : 'Battery'), h('div', { class: 'big' }, `${L.battery.percent}%`), h('div', { css: { 'margin-top': '14px' } }, level(L.battery.percent / 100)))),
    apps.length > 0 && h('section', null, h('h3', null, 'Most memory'), apps.slice(0, 4).map((a) => h('div', { class: 'app' }, face(a.file, a.name), h('span', { class: 'grow cut' }, a.name), h('span', { class: 'num' }, size(a.memory))))),
    h('footer', null, btn('Open Brightwork', () => app('window'), 'go'), btn('Quit', () => app('exit'))));
  const tall = Math.ceil(document.getElementById('panel').getBoundingClientRect().height);
  if (tall !== draw.tall) { draw.tall = tall; app('fit', tall); }
}
const slow = async () => { if (!document.hidden) { try { apps = await call('activity'); } catch { /* next time */ } } };
document.addEventListener('visibilitychange', () => { slow().then(draw); });
slow().then(draw);
setInterval(draw, 2000);
setInterval(slow, 6000);
