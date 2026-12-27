// The small window in the corner: one thing to know, and one button that does something about it.

import { h, app, btn, onEvent } from './lib.js';
import { emblem } from './art.js';

let timer;
const wait = () => { clearTimeout(timer); timer = setTimeout(() => app('answer', false), 25000); };

async function draw() {
  const n = await app('notice');
  if (!n || !n.title) return;
  const el = document.getElementById('panel');
  el.replaceChildren(h('div', { class: 'notice' }, emblem('checkup', 46), h('div', { class: 'grow' }, h('h2', null, n.title), h('p', null, n.text),
    h('div', { class: 'chips', css: { 'margin-top': '10px' } }, btn(n.yes, () => app('answer', true), 'go'), btn('Not now', () => app('answer', false))))));
  app('fit', Math.ceil(el.getBoundingClientRect().height));
  wait();
}
document.addEventListener('pointerenter', () => clearTimeout(timer));
document.addEventListener('pointerleave', wait);
onEvent((m) => { if (m.event === 'notice') draw(); });
draw();
