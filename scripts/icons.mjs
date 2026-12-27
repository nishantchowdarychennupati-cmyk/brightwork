// Draws the app icon and the menu bar icon from the porthole in ui/js/art.js.
//   node scripts/icons.mjs
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const out = fileURLToPath(new URL('../app/icons/', import.meta.url));
const art = readFileSync(new URL('../ui/js/art.js', import.meta.url), 'utf8').replace(/^export /gm, '');
const css = `body{margin:0} .porthole .air{fill:#06191d}.rim{stroke:#5e3f0b;opacity:.7}.water{fill:#2f8c88}.deep{fill:#1f6163;opacity:.8}.foam{fill:#d8f3ec}.d{fill:#7a5316}.wo{stroke:#fff;fill:none}.marks{display:none}`;

const icon = (px) => `<!doctype html><style>${css}
  .tile{position:absolute;left:${px * 0.0977}px;top:${px * 0.0977}px;width:${px * 0.8046}px;height:${px * 0.8046}px;border-radius:${px * 0.181}px;background:linear-gradient(160deg,#2b8a93,#0f4c57 55%,#0a3640);box-shadow:0 ${px * 0.01}px ${px * 0.02}px rgb(0 0 0/.35),inset 0 ${px * 0.004}px 0 rgb(255 255 255/.28)}
  .tile svg{position:absolute;inset:9%;width:82%;height:82%;filter:drop-shadow(0 ${px * 0.008}px ${px * 0.012}px rgb(0 0 0/.4))}</style>
  <div class="tile"></div><script>${art}
  const p = porthole(); p.querySelector('.sea').setAttribute('transform','translate(0 168)'); p.querySelector('.keep').setAttribute('transform','translate(30 196)');
  document.querySelector('.tile').append(p);</script>`;
// Black on nothing: macOS colours it itself, light or dark.
const tray = `<!doctype html><style>body{margin:0}</style><svg width="36" height="36" viewBox="0 0 36 36"><circle cx="18" cy="18" r="14.2" fill="none" stroke="#000" stroke-width="3.6"/><path d="M7.6 18.6c3.4-2.5 6.9-2.5 10.4 0s7 2.5 10.4 0a10.5 10.5 0 0 1-20.8 0z" fill="#000"/></svg>`;

const b = await chromium.launch();
const shot = async (html, px) => {
  const p = await b.newPage({ viewport: { width: px, height: px } });
  await p.setContent(html);
  const r = await p.screenshot({ omitBackground: true });
  await p.close();
  return r;
};
// An .icns file is a list of PNGs, each with a four-letter name for its size.
const parts = [];
for (const [name, px] of [['ic11', 32], ['ic12', 64], ['ic07', 128], ['ic13', 256], ['ic08', 256], ['ic14', 512], ['ic09', 512], ['ic10', 1024]]) {
  const png = await shot(icon(px), px), head = Buffer.alloc(8);
  head.write(name, 'ascii');
  head.writeUInt32BE(png.length + 8, 4);
  parts.push(head, png);
  if (px === 512) writeFileSync(`${out}icon.png`, png);
}
const body = Buffer.concat(parts), head = Buffer.alloc(8);
head.write('icns', 'ascii');
head.writeUInt32BE(body.length + 8, 4);
writeFileSync(`${out}icon.icns`, Buffer.concat([head, body]));
writeFileSync(`${out}tray.png`, await shot(tray, 36));
await b.close();
