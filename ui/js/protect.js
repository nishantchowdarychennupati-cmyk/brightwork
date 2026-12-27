// Malware, startup items, traces, browser extensions, permissions and security settings.

import { S, h, btn, size, count, sum, call, job, busy, working, intro, top, take, prune, tick, foot, render, empty, face, ago, state, app, say, show, ask } from './lib.js';
import { line } from './art.js';

export function malware() {
  const scan = (deep) => job(deep ? 'Reading every file' : 'Looking for malware', async () => { S.data.malware = await call('malware', deep); });
  if (busy('protection/malware')) return working('protection');
  const d = S.data.malware;
  if (!d) return intro('protection', 'Malware', 'Compares programs, downloads and startup items with the malware rules Apple keeps on every Mac. macOS itself only does this when a program is opened for the first time.', btn('Quick scan', () => scan(false), 'go big'), btn('Full scan', () => scan(true)));
  const go = async () => { const r = await take(d.items.map((i) => i.id), { verb: 'Move to Trash', title: 'Malware' }); if (r) { d.items = prune(d.items, r.done); render(); } };
  return [
    top(d.items.length ? `${count(d.items.length, 'harmful file')} found` : 'No known malware', `${count(d.checked, 'file')} compared with ${count(d.rules, 'rule')} from Apple, version ${d.version}, from ${ago(d.updated).toLowerCase()}.`, btn('Quick scan', () => scan(false)), btn('Full scan', () => scan(true))),
    h('div', { class: 'body stack' },
      d.stopped && h('div', { class: 'note' }, h('p', null, 'You stopped the scan, so this is only part of the answer.')),
      d.items.length > 0 && h('div', { class: 'list' }, d.items.map((i) => h('div', { class: 'row' }, state('bad', ''), h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut' }, i.path)), h('span', { class: 'aside' }, `${i.what}, found by ${i.by}`), show(i.file, i.name)))),
      d.items.length > 0 && btn(`Move ${d.items.length === 1 ? 'it' : 'all'} to the Trash`, go, 'go'),
      d.items.length > 0 && h('p', null, 'Afterwards restart your Mac, change important passwords from another device, and look at Startup items.'),
      d.left > 0 && h('p', null, `${count(d.left, 'file')} could not be read or ${d.left === 1 ? 'is' : 'are'} too large for any rule.`),
      d.unused > 0 && h('p', null, `${count(d.unused, 'rule')} of Apple's list could not be used.`),
      d.clamav && d.clamav !== 'ok' && h('p', null, d.clamav),
      h('p', null, 'No scan finds everything. This one knows what Apple knows. For a second opinion, install the free ClamAV with Homebrew; the full scan then uses it too.')),
  ];
}

export function startup() {
  const scan = () => job('Checking what starts by itself', async () => { S.data.startup = await call('startup'); S.data.meddling = await call('meddling'); });
  if (busy('protection/startup')) return working('protection');
  const d = S.data.startup;
  if (!d) return intro('protection', 'Startup items', 'Lists programs that start by themselves, who made them, and signs of adware.', btn('Check', scan, 'go big'));
  if (!S.data.meddling) call('meddling').then((v) => { S.data.meddling = v; render(); });
  const flip = async (i) => { try { i.on = await call('startupSwitch', i.id, !i.on); } catch (e) { say(e.message); } render(); };
  const kinds = { you: 'For you', everyone: 'For every account', system: 'For the whole system' };
  return [
    top('Startup items', 'Turning one off stops it now and at every start. Its app may do less.', btn('Check again', scan)),
    h('div', { class: 'body stack' },
      d.length ? h('div', { class: 'list' }, d.map((i) => { const open = S.open.has(i.label); return h('div', { class: 'group' }, h('div', { class: 'row' }, face(i.app, i.name),
        h('button', { type: 'button', class: 'fold', 'aria-expanded': String(open), onclick: () => { if (open) S.open.delete(i.label); else S.open.add(i.label); render(); } }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub' }, i.level === 'ok' ? (i.signer ? `Made by ${i.signer}` : i.label) : state(i.level, i.why))), line('chevron', 13)),
        h('span', { class: 'aside' }, i.running ? 'Running' : ''), h('span', { class: 'aside' }, kinds[i.kind]),
        h('input', { type: 'checkbox', class: 'switch', checked: i.on, 'aria-label': `${i.name} starts by itself`, onclick: (e) => { e.preventDefault(); flip(i); } })),
      open && h('div', { class: 'more' }, h('dl', { class: 'facts', css: { margin: '4px 8px 10px' } }, h('dt', null, 'Name'), h('dd', null, i.label), h('dt', null, 'Starts'), h('dd', null, i.command || i.program || 'Nothing'), h('dt', null, 'File'), h('dd', null, i.path), h('dt', null, 'Made by'), h('dd', null, i.signer || 'Not signed')),
        h('div', { css: { display: 'flex', gap: '8px', padding: '0 8px 6px' } }, show(i.file, i.name), btn('Remove', async () => { const r = await take([i.id], { verb: 'Remove', title: `Startup item ${i.name}` }); if (r) { S.data.startup = prune(d, r.done); render(); } }, 'small')))); })) : empty('Nothing starts by itself'),
      h('section', null, h('div', { css: { display: 'flex', 'align-items': 'center', gap: '12px', margin: '8px 0' } }, h('div', { class: 'grow' }, h('h2', null, 'Apps that open when you log in'), !S.data.login && h('p', null, 'macOS first asks whether Brightwork may see them.')), !S.data.login && btn('Show them', () => job('Asking macOS', async () => { S.data.login = await call('loginItems'); }))),
        S.data.login && (S.data.login.length ? h('div', { class: 'list' }, S.data.login.map((i) => h('div', { class: 'row' }, face(i.file, i.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, i.name), h('div', { class: 'sub cut' }, i.missing ? state('warn', 'Its app no longer exists') : i.path)), btn('Remove', async () => { try { await call('loginItemRemove', i.name); S.data.login = S.data.login.filter((x) => x !== i); say(`${i.name} no longer opens when you log in.`); } catch (e) { say(e.message); } render(); }, 'small', { 'aria-label': `Remove ${i.name} from the login items` })))) : h('p', null, 'No app opens when you log in.'))),
      S.data.meddling && h('section', null, h('h2', { css: { margin: '8px 0' } }, 'Places adware likes to change'), h('div', { class: 'list' }, S.data.meddling.map((c) => h('div', { class: 'row' }, state(c.state, ''), h('div', { class: 'grow' }, h('div', null, c.title), h('div', { class: 'sub' }, c.text)), c.open && btn('Open', () => app('open', c.open), 'small', { 'aria-label': `Open settings: ${c.title}` })))))),
  ];
}

export function privacy() {
  const scan = () => job('Looking for traces', async () => { S.data.privacy = await call('privacy'); });
  if (busy('protection/privacy')) return working('protection');
  const d = S.data.privacy;
  if (!d) return intro('protection', 'Traces', 'Clears browsing history, cookies, open tabs, recent items and typed commands. Bookmarks and saved passwords are never listed.', btn('Look for traces', scan, 'go big'));
  if (!d.length) return [top('Traces', null, btn('Look again', scan)), empty('No traces', 'There is nothing to clear.')];
  const all = d.flatMap((g) => g.items), picked = () => all.filter((i) => S.picked.has(i.id));
  const go = async () => { const r = await take(picked().map((i) => i.id), { verb: 'Clear', title: 'Traces' }); if (r) { S.data.privacy = prune(d, r.done); render(); } };
  return [
    top('Traces', 'Nothing is ticked for you, because only you know what you still need.', btn('Look again', scan)),
    h('div', { class: 'body stack' }, d.map((g) => h('div', { class: 'list' }, h('div', { class: 'row lead' }, face(g.icon, g.name), h('div', { class: 'grow' }, h('h3', null, g.name), g.note && h('div', { class: 'sub' }, g.open ? state('warn', 'It is open. Quit it first.') : g.note)), g.open && btn('Quit', async () => { try { await call('quit', g.bundle); g.open = false; } catch (e) { say(e.message); } render(); }, 'small', { 'aria-label': `Quit ${g.name}` })),
      g.items.map((i) => h('label', { class: 'row' }, tick(i.id, `${g.name}: ${i.name}`), h('div', { class: 'grow' }, h('div', null, i.name), h('div', { class: 'sub' }, i.what)), h('span', { class: 'num' }, size(i.size))))))),
    foot(() => { const c = picked(); return h('div', { class: 'foot' }, h('span', { class: 'grow' }, c.length ? `${count(c.length, 'item')} chosen` : 'Nothing chosen'), btn('Clear', go, 'go', { disabled: !c.length })); }),
  ];
}

export function browsers() {
  const scan = () => job('Listing browser extensions', async () => { S.data.browser = await call('browserExtensions'); try { S.data.wifi = await call('wifi'); } catch { S.data.wifi = []; } });
  if (busy('protection/browsers')) return working('protection');
  const d = S.data.browser;
  if (!d) return intro('protection', 'Extensions and Wi-Fi', 'Shows every browser extension and which of them can read all your websites, plus the Wi-Fi networks this Mac joins by itself.', btn('List them', scan, 'go big'));
  const wifi = S.data.wifi || [], names = S.wifi || (S.wifi = new Set());
  const forget = async () => {
    const ok = await ask([h('h1', { id: 'sheet-title' }, `Forget ${count(names.size, 'network')}?`), h('p', null, 'This Mac no longer joins them by itself, and you have to type their passwords again. macOS asks for your administrator password.')], (done) => [btn('Cancel', () => done(null)), btn('Forget', () => done(true), 'go')]);
    if (ok) await job('Forgetting networks', async () => { S.data.wifi = await call('wifiForget', [...names]); names.clear(); }, 'protection/browsers');
  };
  return [
    top('Extensions and Wi-Fi', 'An extension that can read every website also sees what you type there.', btn('List again', scan)),
    h('div', { class: 'body stack' },
      d.length ? h('div', { class: 'list' }, d.map((x) => h('div', { class: 'row' }, h('div', { class: 'grow' }, h('div', { class: 'cut' }, x.name || 'No name'), h('div', { class: 'sub cut' }, x.about || x.id)), x.all ? state('warn', 'Reads every website') : h('span', { class: 'aside' }, 'Reads some websites'), h('span', { class: 'aside' }, `${x.browser}${x.profile && x.profile !== 'Default' ? `, ${x.profile}` : ''}`), btn('Manage', () => app('extensions', x.bundle), 'small', { 'aria-label': `Manage ${x.name} in ${x.browser}` })))) : empty('No browser extensions'),
      wifi.length > 0 && h('section', null, h('div', { css: { display: 'flex', 'align-items': 'center', margin: '8px 0' } }, h('h2', { class: 'grow' }, 'Known Wi-Fi networks'), btn('Forget the ticked ones', forget, 'small', { disabled: !names.size })),
        h('div', { class: 'list' }, wifi.map((n) => h('label', { class: 'row', css: { 'min-height': '36px' } }, h('input', { type: 'checkbox', checked: names.has(n), 'aria-label': `Choose ${n}`, onchange: (e) => { if (e.target.checked) names.add(n); else names.delete(n); render(); } }), h('div', { class: 'grow cut' }, n)))))),
  ];
}

export function permissions() {
  const scan = () => job('Reading permissions', async () => { S.data.permissions = await call('permissions'); });
  if (busy('protection/permissions')) return working('protection');
  const d = S.data.permissions;
  if (!d) return intro('protection', 'Permissions', 'Shows for each app what it may use: camera, microphone, screen, files and more. System Settings only shows this the other way round.', btn('Show permissions', scan, 'go big'));
  if (!d.length) return [top('Permissions', null, btn('Read again', scan)), empty('No app asked for anything')];
  const back = async (a, g) => { try { await call('revoke', g.service, a.client); a.grants = a.grants.filter((x) => x !== g); say(`${a.name} has to ask again before it may use: ${g.title.toLowerCase()}.`); } catch (e) { say(e.message); } render(); };
  return [
    top('Permissions', 'Taking one back does no harm. The app asks again when it needs it.', btn('Read again', scan)),
    h('div', { class: 'body' }, h('div', { class: 'list' }, d.filter((a) => a.grants.length).map((a) => h('div', { class: 'row' }, face(a.file, a.name), h('div', { class: 'grow' }, h('div', { class: 'cut' }, a.name), a.gone && h('div', { class: 'sub' }, 'No longer installed')), h('div', { class: 'chips', css: { 'justify-content': 'flex-end', 'max-width': '62%' } }, a.grants.map((g) => h('button', { type: 'button', class: 'chip', title: `Take back: ${g.title}`, 'aria-label': `${a.name}: take back ${g.title}`, onclick: () => back(a, g), css: { display: 'inline-flex', gap: '5px', 'align-items': 'center', background: 'var(--plate)', color: 'var(--ink)' } }, g.title, line('close', 10)))))))),
  ];
}

export function security() {
  const scan = () => job('Checking your security settings', async () => { S.data.security = await call('security'); });
  if (busy('protection/security')) return working('protection');
  const d = S.data.security;
  if (!d) return intro('protection', 'Security settings', 'Checks what macOS offers to protect you, and opens the right page if something is off.', btn('Check', scan, 'go big'));
  return [
    top('Security settings', null, btn('Check again', scan)),
    h('div', { class: 'body' }, h('div', { class: 'list' }, d.map((c) => h('div', { class: 'row' }, state(c.state, ''), h('div', { class: 'grow' }, h('div', null, c.title), h('div', { class: 'sub' }, c.text)), c.open && btn('Open', () => app('open', c.open), 'small', { 'aria-label': `Open settings: ${c.title}` }))))),
  ];
}
