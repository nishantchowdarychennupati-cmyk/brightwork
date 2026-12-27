// What uses memory, the health of the hardware, and one-off fixes.

import { S, h, btn, size, count, sum, call, job, busy, working, top, foot, render, empty, face, state, app, say, level, clearFoot } from './lib.js';
import { parts } from './charts.js';

export function memory() {
  const L = S.live, a = S.data.activity;
  if (!a) { call('activity').then((v) => { S.data.activity = v; render(); }).catch(() => {}); }
  const m = L && L.mem, words = { normal: ['ok', 'Your Mac has enough memory for what you are doing.'], high: ['warn', 'Memory is getting short. Quitting one of the apps below helps.'], critical: ['bad', 'Memory is used up. Quit an app you do not need right now.'] };
  const by = S.sort.memory || 'memory';
  const list = (a || []).slice().sort((x, y) => y[by] - x[by]).slice(0, 25), max = Math.max(...list.map((x) => x[by]), 1e-6);
  return [
    top('Memory', 'Full memory is normal: macOS uses what is left to open files faster. Only the pressure tells whether you need more.', btn('Activity Monitor', () => app('launch', '/System/Applications/Utilities/Activity Monitor.app'))),
    h('div', { class: 'body stack' },
      m && h('div', null, parts([{ name: 'Apps', size: m.apps, color: '#338ced' }, { name: 'macOS', size: m.system, color: '#e76624' }, { name: 'Compressed', size: m.compressed, color: '#00a888' }, { name: 'Files kept for speed and free', size: Math.max(0, m.total - m.used), color: 'color-mix(in srgb, var(--dim) 30%, var(--well))' }], m.total),
        h('div', { css: { 'margin-top': '12px', display: 'flex', gap: '18px', 'flex-wrap': 'wrap' } }, words[m.pressure] && state(...words[m.pressure]), m.swap > 1e9 && h('span', { class: 'aside' }, `${size(m.swap)} moved to the disk`))),
      h('div', { class: 'chips' }, h('h2', { class: 'grow' }, 'Apps that are open'), btn('Memory', () => { S.sort.memory = 'memory'; render(); }, 'small', { 'aria-pressed': String(by === 'memory'), css: { opacity: by === 'memory' ? 1 : 0.6 } }), btn('Processor', () => { S.sort.memory = 'cpu'; render(); }, 'small', { 'aria-pressed': String(by === 'cpu'), css: { opacity: by === 'cpu' ? 1 : 0.6 } })),
      a ? h('div', { class: 'list' }, list.map((x) => h('div', { class: 'row' }, face(x.file, x.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, x.name), h('div', { css: { 'max-width': '260px', 'margin-top': '4px' } }, level(x[by] / max))), h('span', { class: 'aside' }, x.count > 1 ? count(x.count, 'process', 'processes') : ''), h('span', { class: 'aside num' }, `${Math.round(x.cpu * 100)}% CPU`), h('span', { class: 'num' }, size(x.memory)),
        x.quit && x.bundle ? btn('Quit', async () => { try { await call('quit', x.bundle); say(`${x.name} is closed. ${size(x.memory)} of memory is free again.`); } catch (e) { say(e.message); } S.data.activity = await call('activity'); render(); }, 'small', { 'aria-label': `Quit ${x.name}` }) : h('span', { css: { width: '44px' } })))) : h('p', null, 'Reading…')),
  ];
}

export function maintenance() {
  if (busy('speed/maintenance')) return working('speed');
  if (!S.tasks) { call('tasks').then((v) => { S.tasks = v; render(); }); return top('Fixes'); }
  const on = S.todo || (S.todo = new Set());
  const go = () => job('Working', async () => {
    const r = await call('runTasks', [...on]);
    const bad = r.filter((x) => !x.ok);
    say(bad.length ? `${bad[0].name}: ${bad[0].why}` : `${count(r.length, 'fix', 'fixes')} done.`);
    if (!bad.length) on.clear();
  });
  return [
    top('Fixes', 'Each one solves a certain problem. A healthy Mac needs none of them, so there is no reason to run them regularly.'),
    h('div', { class: 'body' }, h('div', { class: 'list' }, S.tasks.map((t) => h('label', { class: 'row' }, h('input', { type: 'checkbox', checked: on.has(t.id), 'aria-label': `Choose ${t.name}`, onchange: (e) => { if (e.target.checked) on.add(t.id); else on.delete(t.id); render(); } }), h('div', { class: 'grow' }, h('div', null, h('b', null, t.when)), h('div', { class: 'sub' }, `${t.name}: ${t.what}`)), t.admin && h('span', { class: 'aside' }, 'Asks for your password'))))),
    foot(() => h('div', { class: 'foot' }, h('span', { class: 'grow' }, on.size ? `${count(on.size, 'fix', 'fixes')} chosen` : 'Choose what describes your problem'), btn('Run', go, 'go', { disabled: !on.size }))),
  ];
}

export function health() {
  if (busy('speed/health')) return working('speed');
  const d = S.data.health;
  if (!d) { if (!S.job) job('Asking macOS about your hardware', async () => { S.data.health = await call('health'); }, 'speed/health'); return working('speed'); }
  const b = d.battery, w = d.disk.wear, L = S.live, y = d.system, heat = ['Normal', 'Warm', 'Hot, so macOS slows down', 'Too hot, macOS slows down a lot'];
  const facts = (rows) => h('dl', { class: 'facts' }, rows.filter((r) => r && r[1] !== null && r[1] !== undefined && r[1] !== '').flatMap(([k, v]) => [h('dt', null, k), h('dd', null, v)]));
  return [
    top('Health', 'These are the numbers macOS and the parts report themselves. Nothing is estimated.', btn('Read again', () => job('Asking macOS about your hardware', async () => { S.data.health = await call('health'); }))),
    h('div', { class: 'body halves' },
      h('section', null, h('h2', null, 'Battery'), b ? [b.capacity && h('div', { css: { 'margin-bottom': '14px' } }, h('div', { class: 'figure', css: { 'font-size': '38px', 'margin-bottom': '8px' } }, `${b.capacity}%`), level(b.capacity / 100), h('p', { css: { 'margin-top': '6px' } }, 'of the charge it could hold when it was new')),
        facts([['Condition', b.condition === 'Normal' ? state('ok', 'Normal') : b.condition && state('warn', b.condition)], ['Charge cycles', b.cycles !== null && `${b.cycles} of 1000`], ['Charge now', L && L.battery && `${L.battery.percent}%${L.battery.charging ? ', plugged in' : L.battery.left ? `, ${L.battery.left} hours left` : ''}`]])] : h('p', null, 'This Mac has no battery.')),
      h('section', null, h('h2', null, 'Built-in disk'), w ? [h('div', { css: { 'margin-bottom': '14px' } }, h('div', { class: 'figure', css: { 'font-size': '38px', 'margin-bottom': '8px' } }, `${w.used}%`), level(w.used / 100), h('p', { css: { 'margin-top': '6px' } }, 'of its planned lifetime used')),
        facts([['Status', d.disk.verdict === 'Verified' && !w.warning ? state('ok', 'Healthy') : state('bad', d.disk.verdict || 'Reports a problem')], ['Written so far', size(w.written)], ['Spare blocks left', `${w.spare}%`], ['Errors', String(w.errors)], ['Temperature', `${w.heat} °C`], ['Hours in use', w.hours.toLocaleString('en')], ['Model', d.disk.model]])] : facts([['Status', d.disk.verdict ? (d.disk.verdict === 'Verified' ? state('ok', 'Healthy') : state('bad', d.disk.verdict)) : 'macOS gives no answer'], ['Model', d.disk.model]])),
      h('section', null, h('h2', null, 'This Mac'), facts([['Model', y.model], ['Chip', y.chip], ['Memory', y.memory && size(y.memory * (1000 / 1024) ** 3).replace('.0', '')], ['macOS', y.macos && `${y.macos} (${y.build})`], ['Temperature', L && L.thermal !== undefined ? state(L.thermal > 1 ? 'warn' : 'ok', heat[L.thermal]) : null], ['Running for', L && L.uptime ? (L.uptime > 172800 ? count(Math.floor(L.uptime / 86400), 'day') : count(Math.max(1, Math.round(L.uptime / 3600)), 'hour')) : null]]),
        L && L.uptime > 30 * 86400 && h('p', { css: { 'margin-top': '12px' } }, 'A restart now and then clears up many small problems.'))),
  ];
}
