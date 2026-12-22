'use strict';
const get = async (n) => { const r = await window.bw[n](); return r.error ? null : r.value; };
const size = (n) => { const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1000 && i < 4) { n /= 1000; i++; } return `${n.toFixed(i > 2 ? 1 : 0)} ${u[i]}`; };
function line(title, value, note, part) {
  const el = document.createElement('section');
  for (const [tag, t] of [['span', title], ['b', value], ['small', note]]) if (t) { const x = document.createElement(tag); x.textContent = t; el.append(x); }
  if (part !== undefined) { const b = document.createElement('div'); b.className = 'bar'; const i = document.createElement('i'); i.style.width = `${Math.min(100, part * 100)}%`; b.append(i); el.append(b); }
  return el;
}
let health;
async function tick() {
  if (document.hidden) return;
  const [s, n] = await Promise.all([get('stats'), get('network')]);
  if (health === undefined) health = await get('battery');
  if (!s) return;
  document.getElementById('pop').replaceChildren(...[
    line('Disk', `${size(s.disk.free)} free`, `of ${size(s.disk.total)}`, 1 - s.disk.free / s.disk.total),
    line('Memory', `${Math.round(s.mem.used / s.mem.total * 100)}%`, `${size(s.mem.used)} of ${size(s.mem.total)}`, s.mem.used / s.mem.total),
    line('Processor', s.cpu === null ? '…' : `${Math.round(s.cpu * 100)}%`, '', s.cpu || 0),
    s.battery && line('Battery', `${s.battery.percent}%`, health ? `${health.condition || ''}, ${health.cycles} cycles` : s.battery.state, s.battery.percent / 100),
    n && line('Network', `${size(n.down)}/s down`, `${size(n.up)}/s up`)].filter(Boolean));
}
document.getElementById('open').onclick = () => window.bw.openMain();
document.addEventListener('visibilitychange', tick);
tick(); setInterval(tick, 3000);
