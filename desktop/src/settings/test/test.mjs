// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// To be started by run.sh, in its closed box.
import { spawn } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { browser, sleep, until } from './chrome.mjs';

let good = 0, bad = 0, count = 0;
function check(what, result, wanted = true) {
  if (JSON.stringify(result) === JSON.stringify(wanted)) return good++;
  console.log(`  FAILED ${what}: ${JSON.stringify(result)} instead of ${JSON.stringify(wanted)}`);
  bad++;
}

/** Starts the program with these settings, or with those that another one uses. */
function start(text, folder = `/tmp/config${++count}`) {
  if (text !== undefined) mkdirSync(`${folder}/catandmouse`, { recursive: true });
  const file = `${folder}/catandmouse/settings.txt`, note = `${folder}/catandmouse/settings-page.txt`;
  if (text) writeFileSync(file, text);
  const child = spawn('/run/catandmouse', ['--settings'], { env: { ...process.env, XDG_CONFIG_HOME: folder } });
  const program = {
    folder, file, note, child, said: '', ended: new Promise(done => child.on('exit', code => done([code, Date.now()]))),
    get running() { return child.exitCode === null && child.signalCode === null; },
    get text() { return existsSync(file) ? readFileSync(file, 'utf8') : ''; },
    setting: name => new RegExp(`^${name}=(.*)$`, 'm').exec(program.text)?.[1],
    saved: (name, value) => until('', () => program.setting(name) === value, 3000).catch(() => {}).then(() => check(name, program.setting(name), value)),
    address: () => until('the address', () => existsSync(note) && readFileSync(note, 'utf8')),
    kill: () => (child.kill('SIGKILL'), program.ended),
  };
  child.stderr.on('data', data => program.said += data);
  return program;
}

/** Sends any bytes. With `drip`, one after the other, for ever. */
const ask = (port, text, drip = 0) => new Promise(done => {
  const socket = net.connect(port, '127.0.0.1'), begin = Date.now();
  let answer = '', timer, sent = 0;
  socket.on('connect', () => drip ? timer = setInterval(() => socket.write(text[sent++ % text.length]), drip) : socket.write(text));
  socket.on('data', data => answer += data.toString('latin1'));
  socket.on('error', () => {});
  socket.on('close', () => (clearInterval(timer), done({ answer, status: +answer.split(' ')[1] || 0, ms: Date.now() - begin })));
  setTimeout(() => socket.destroy(), 9000).unref();
});
const request = (method, host, path, more = '', body = '') => `${method} ${path} HTTP/1.1\r\nHost: ${host}\r\n${more}${body && `Content-Length: ${body.length}\r\n`}\r\n${body}`;
const status = (program, line) => new RegExp(`${line}:\\s+(\\d+)`).exec(readFileSync(`/proc/${program.child.pid}/status`, 'utf8'))[1];

const tests = {
  async 'attacks on the server'() {
    const program = start('Size=90\n'), { port, host, pathname: path } = new URL(await program.address());
    const get = async (path, more, name = host) => (await ask(port, request('GET', name, path, more))).status;
    const post = async (more, body = 'Size=41\n') => (await ask(port, request('POST', host, `${path}settings`, more, body))).status;
    const own = `Origin: http://${host}\r\n`, token = path.slice(1, -1);
    check('the note is private', statSync(program.note).mode & 0o777, 0o600);
    check('the path', /^[0-9a-f]{32}$/.test(token));
    const { answer } = await ask(port, request('GET', host, path));
    for (const header of ["default-src 'none'", "frame-ancestors 'none'", 'nosniff', 'Cross-Origin-Resource-Policy: same-origin', 'no-store']) check(header, answer.includes(header));
    check('CORS', /access-control/i.test(answer), false);
    for (const name of ['', 'page.css', 'page.js', 'core.js', 'catcore.wasm', 'settings']) check(`"${name}"`, await get(path + name), 200);

    const other = token.replace(/.$/, last => last === '0' ? '1' : '0');
    for (const wrong of ['/', '/favicon.ico', '/settings', '//settings', `/${token}`, `/${other}/`, `/${other}/settings`, `/${token.slice(1)}/`, `/${token}0/`,
      `/x/${token}/`, `${path}../settings`, `${path}settings.txt`, `${path}settings?`, `${path}/settings`, `http://${host}${path}`, `/%2e/${token}/`]) check(wrong, await get(wrong), 404);
    for (const name of [`localhost:${port}`, '127.0.0.1', `evil.example:${port}`, `127.0.0.1:${port}.evil.example`, `127.0.0.1:${+port + 1}`, `127.1:${port}`, `x@${host}`, '']) check(`host ${name}`, await get(path, '', name), 404);
    for (const [name, text] of Object.entries({
      'no host': `GET ${path} HTTP/1.1\r\n\r\n`, 'two hosts': request('GET', host, path, `Host: ${host}\r\n`), 'HTTP 1.0': request('GET', host, path).replace('1.1', '1.0'),
      chunked: request('POST', host, `${path}settings`, `${own}Transfer-Encoding: chunked\r\n`), 'long header': request('GET', host, path, `X: ${'x'.repeat(1e6)}\r\n`),
      'long line': 'x'.repeat(2e6), 'huge body': request('POST', host, `${path}settings`, own, 'Size=40\n'.repeat(1e5)), noise: '\0\xff\r\n\r\n',
    })) {
      const { status, ms } = await ask(port, text);
      check(`${name} is refused at once`, [0, 400].includes(status) && ms < 2000);   // 0: the connection has ended before everything was sent
    }
    for (const origin of ['', 'Origin: http://evil.example\r\n', 'Origin: null\r\n', `Origin: http://127.0.0.1:${+port + 1}\r\n`, `Origin: https://${host}\r\n`]) check(`change, ${origin}`, await post(origin), 404);
    check('two origins', await post(own + own), 400);
    check('reading with a foreign origin', await get(`${path}settings`, 'Origin: http://evil.example\r\n'), 404);
    for (const method of ['PUT', 'DELETE', 'OPTIONS', 'HEAD', 'get']) check(method, (await ask(port, request(method, host, `${path}settings`, own, 'Size=41\n'))).status, 404);
    check('the file', program.text, 'Size=90\n');

    const slow = Array.from({ length: 60 }, (_, i) => ask(port, i % 2 ? 'GET / HTTP/1.1\r\nX: ' : 'x', 400));   // more than there is room for
    await sleep(300);
    console.log(`  with 60 slow connections: ${status(program, 'Threads')} threads, ${status(program, 'VmRSS')} kB`);
    check('slow ones are cut off', Math.max(...(await Promise.all(slow)).map(({ ms }) => ms)) < 5600);
    check('afterwards', await get(path), 200);
    check('a proper change', await post(own, 'Size=95\nNonsense=1\nSize\n[x]\nDotColor=#010203\n'), 200);
    check('its result', ['Size', 'DotColor', 'Nonsense'].map(program.setting), ['95', String(0x010203), undefined]);
    await program.kill();
  },

  async 'several starts'() {
    const first = start('Size=90\n'), old = await first.address();
    await until('its page', () => existsSync('/tmp/opened') && readFileSync('/tmp/opened', 'utf8').includes(old));   // or it would show up later
    await first.kill();
    check('a killed one leaves its note', existsSync(first.note));
    rmSync('/tmp/opened', { force: true });
    const many = [1, 2, 3, 4, 5].map(() => start(undefined, first.folder));
    await sleep(1500);
    check('only one stays', many.filter(program => program.running).length, 1);
    const opened = readFileSync('/tmp/opened', 'utf8').trim().split('\n');
    check('all show the same new page', [opened.length, new Set(opened).size, opened.includes(old)], [5, 1, false]);
    many.forEach(program => program.kill());
    mkdirSync('/tmp/closed', { mode: 0o500 });
    const program = start(undefined, '/tmp/closed');
    check('no place for the settings', (await program.ended)[0], 1);
    console.log('  message:', program.said.trim());
  },

  async 'every control'(chrome) {
    const program = start(''), page = await chrome.page(await program.address(), { language: 'zh-TW' }), { run, click, drag, key } = page, { saved } = program;
    const shown = name => run(`document.querySelector('[name=${name}]').value`), text = selector => run(`document.querySelector('${selector}')?.textContent`);
    await page.ready();
    check('looking does not write', program.text, '');
    check('language', await run('document.documentElement.lang'), 'zh-Hant-TW');
    for (const [name, value] of [['Style', 1], ['Style', 2], ['Style', 3], ['Style', 0], ['Palette', 0], ['Palette', 2], ['Palette', 3], ['Palette', 4], ['Palette', 5], ['Palette', 1], ['Palette', 6]]) {
      await click(`label:has(> [name=${name}][value="${value}"])`);
      await saved(name, String(value));
    }
    for (const [name, color] of [['FurColor', '#102030'], ['PatchColor', '#ffffff'], ['EyeColor', '#000000'], ['DotColor', '#ff0001']]) {
      // The dialog for colours belongs to the browser, so this only does what it would do in the end.
      await run(`(field => { field.value = '${color}'; field.dispatchEvent(new Event('input', { bubbles: true })); })(document.querySelector('[name=${name}]'))`);
      await saved(name, String(parseInt(color.slice(1), 16)));
    }
    for (const [name, part, value] of [['Size', 1.2, '160'], ['Size', -.2, '40'], ['DotSize', 1.2, '40']]) await drag(`[name=${name}]`, part), await saved(name, value);
    await key('Home'), await saved('DotSize', '4');
    await key('ArrowRight'), await saved('DotSize', '5');
    await click('label:has([name=ShowDot])'), await saved('ShowDot', 'false');
    check('no dot, no size', await run("['DotSize', 'DotColor'].every(name => document.querySelector(`[name=${name}]`).matches(':disabled'))"));
    await key(' '), await saved('ShowDot', 'true');
    await click('[name=ShowShapes]'), await saved('ShowShapes', 'false');

    await click('#tab1');
    for (const name of ['ReactClicks', 'ReactScroll', 'ReactShake', 'ReactPurr', 'ReactVolume', 'ReactBusy']) await click(`[name=${name}]`), await saved(name, 'false');
    await click('[name=ReactPurr]'), await saved('ReactPurr', 'true');
    check('switching on shows it', await text('#acts [aria-pressed=true]'), '呼嚕');
    await click('.stepper button:last-child'), await saved('SleepAfter', '20');
    await click('.stepper button:first-child'), await saved('SleepAfter', '15');
    for (const [typed, value, label] of [['605', '600', '600 秒'], ['x', '600', '600 秒'], ['0', '0', '不睡覺']]) {
      await click('.stepper input'), await page.type(typed), await key('Enter'), await sleep(300), await saved('SleepAfter', value);
      check(`${typed} is shown as`, await run("document.querySelector('.stepper input').value"), label);
    }
    await click('.stepper input'), await key('ArrowUp'), await saved('SleepAfter', '5');

    await click('#tab2');
    for (const name of ['PauseInFullscreen', 'HidePointer']) await click(`[name=${name}]`), await saved(name, 'false');
    check('nothing is missing', await run("[...new Set([...document.querySelectorAll('#settings [name]')].map(field => field.name))].sort()"), program.text.trim().split('\n').map(line => line.split('=')[0]).sort());

    const before = program.text;
    await click('#restore'), await saved('Size', '72');
    const usual = program.text;
    check('defaults', [...['Palette', 'ReactClicks', 'HidePointer'].map(program.setting), await shown('Size')], ['1', 'true', 'true', '72']);
    check('undo is offered', await text('#restore'), '復原');
    await click('#restore'), await saved('Size', '40');
    check('undo', [program.text === before, await text('#restore')], [true, '還原預設值']);
    await click('#restore'), await saved('Size', '72'), await click('[name=HidePointer]'), await saved('HidePointer', 'false');
    check('a change ends the offer', await text('#restore'), '還原預設值');
    writeFileSync(program.file, usual.replace('Size=72', 'Size=111'));
    await click('[name=PauseInFullscreen]'), await saved('PauseInFullscreen', 'false');
    await until('what others have changed', async () => await shown('Size') === '111');
    check('and it stays', program.setting('Size'), '111');

    await run("(field => { for (const size of [50, 60, 123]) { field.value = size; field.dispatchEvent(new Event('input', { bubbles: true })); } })(document.querySelector('[name=Size]'))");
    const closed = Date.now();
    await page.close(), await saved('Size', '123');
    const [code, end] = await program.ended;
    check('ends with the page', [code, end - closed > 4500 && end - closed < 6500, existsSync(program.note)], [0, true, false]);
    check('messages of the browser', page.log, []);
  },

  async trouble(chrome) {
    const program = start('Size=9999\nPalette=-4\n\xff\0garbage\nDotSize=abc\nShowShapes=1\nEyeColor=#12345\nSleepAfter=1e9\n=\n');
    const page = await chrome.page(await program.address()), folder = `${program.folder}/catandmouse`, { run } = page;
    await page.ready();
    check('a damaged file is repaired', await run("['Size', 'Palette', 'DotSize', 'SleepAfter'].map(name => document.querySelector('#settings').elements[name].value)"), ['160', '0', '9', '15 s']);
    chmodSync(folder, 0o500);
    await page.click('#tab2'), await page.click('[name=HidePointer]');
    await until('the message', () => run("document.querySelector('footer').className === 'bad'"));
    console.log('  message:', await run("document.querySelector('footer p').textContent"));
    chmodSync(folder, 0o700);
    await sleep(2000), await program.saved('HidePointer', 'false');
    await until('the end of the message', () => run("document.querySelector('footer').className === ''"));

    await page.call('Page.reload'), await sleep(500), await page.ready(), await sleep(5500);
    check('survives loading again', [program.running, await run("document.querySelector('dialog').open")], [true, false]);
    const second = start(undefined, program.folder);
    check('a second start ends at once', [(await second.ended)[0], program.running], [0, true]);
    const next = await chrome.page(await program.address());
    await next.ready(), await sleep(500);
    const { targetInfos } = await chrome.call('Target.getTargets'), left = targetInfos.some(({ targetId }) => targetId === page.targetId);
    if (left) check('the first page is no longer in use', await run("document.querySelector('dialog').open"));
    if (left) await page.shot('moved.png'), await page.close();
    await sleep(5500);
    check('still there for the second page', program.running);
    await program.kill(), await until('the dialog', () => next.run("document.querySelector('dialog').open")), await next.shot('ended.png'), await next.close();
  },

  async 'other web pages'(chrome) {
    const program = start('Size=90\n'), address = await program.address(), { port, pathname } = new URL(address);
    const evil = http.createServer((_, answer) => answer.setHeader('Content-Type', 'text/html').end('<!doctype html><title>evil</title>')).listen(0, '127.0.0.1');
    await until('the evil server', () => evil.address());
    for (const name of ['127.0.0.1', 'evil.example']) {   // even if they knew the secret path
      const page = await chrome.page(`http://${name}:${evil.address().port}/`);
      await until('the evil page', () => page.run("document.title === 'evil'"));
      const result = await page.run(`(async () => {
        const settings = '${address}settings', result = {}, body = 'Size=41\\n', method = 'POST';
        const attempt = async (name, work) => result[name] = await work().then(() => 'done', () => 'blocked');
        const load = element => new Promise((done, failed) => { [element.onload, element.onerror] = [done, failed]; document.body.append(element); });
        await attempt('read', () => fetch(settings));
        await attempt('write', () => fetch(settings, { method, body }));
        await fetch(settings, { method, body, mode: 'no-cors' }).catch(() => {});
        navigator.sendBeacon(settings, body);
        await attempt('script', () => load(Object.assign(document.createElement('script'), { src: '${address}page.js' })));
        const frame = Object.assign(document.createElement('iframe'), { name: 'frame', src: '${address}' });
        await load(frame);
        try { result.frame = frame.contentDocument ? 'readable' : 'closed'; } catch { result.frame = 'closed'; }
        const form = Object.assign(document.createElement('form'), { target: 'frame', action: settings, method, enctype: 'text/plain', innerHTML: '<input name=Size value=44>' });
        document.body.append(form);
        form.submit();
        await new Promise(done => setTimeout(done, 500));
        return result; })()`);
      check(`from ${name}`, [result, program.text], [{ read: 'blocked', write: 'blocked', script: 'blocked', frame: 'closed' }, 'Size=90\n']);
      await page.close();
    }
    const page = await chrome.page(`http://evil.example:${port}${pathname}`);
    await sleep(500);
    check('DNS rebinding', await page.run("!!document.querySelector('main')"), false);
    await page.close(), evil.close(), await program.kill();
  },

  async 'keyboard, screen readers and rest'(chrome) {
    const before = 'window.drawn = 0; const clear = CanvasRenderingContext2D.prototype.clearRect; CanvasRenderingContext2D.prototype.clearRect = function (...where) { drawn++; clear.apply(this, where); };';
    const program = start('Palette=6\n'), page = await chrome.page(await program.address(), { before }), { run, key } = page;
    const drawn = async (ms = 2000) => (await run('drawn = 0'), await sleep(ms), run('drawn'));
    await page.ready();
    const stops = [];
    for (let i = 0; i < 30; i++) {
      await key('Tab');
      const stop = await run("(e => e === document.body ? '' : e.ariaLabel || document.getElementById(e.getAttribute('aria-labelledby'))?.textContent || (e.closest('label') ?? e).textContent.trim())(document.activeElement)");
      if (!stop || stop === stops[0]) break;
      stops.push(stop);
    }
    console.log('  Tab leads to:', stops.join(', '));
    const { nodes } = await page.call('Accessibility.getFullAXTree');
    const nameless = nodes.filter(node => !node.ignored && /slider|button|radio|switch|tab|region|toolbar|ColorWell/.test(node.role?.value) && !node.name?.value);
    check('everything has a name', nameless.map(node => node.role.value), []);
    const turned = () => run("document.querySelector('#stage canvas').ariaValueText");
    await run("document.querySelector('#stage canvas').focus()");
    await key('ArrowLeft'), check('turning', await turned(), 'left');
    await key('ArrowRight'), await key('ArrowRight'), check('turning back', await turned(), 'down');
    await sleep(400), await page.drag('#stage canvas', .1), await sleep(400), check('turning by hand', await turned(), 'left');
    await run("document.querySelector('#tab0').focus()");
    for (const [name, panel] of [['ArrowRight', 'panel1'], ['End', 'panel2'], ['ArrowRight', 'panel0']]) await key(name), check(name, await run("document.querySelector('[role=tabpanel]:not([hidden])').id"), panel);

    console.log('  pictures in 2 s:', await drawn());
    await page.media(false, true), await sleep(300);
    check('no motion if not wanted', await drawn(), 0);
    await run('drawn = 0'), await run("document.querySelectorAll('#acts button')[11].click()"), await sleep(300);
    check('one picture for a pose', await run('drawn'), 1);
    await page.media(false, false), await sleep(300);
    const other = await chrome.page('about:blank');
    await chrome.call('Target.activateTarget', { targetId: other.targetId }), await sleep(500);
    check('nothing is drawn unseen', [await run('document.hidden'), await drawn()], [true, 0]);
    const tasks = `/proc/${program.child.pid}/task`, wakeups = () => readdirSync(tasks).map(task => /^voluntary.*/m.exec(readFileSync(`${tasks}/${task}/status`, 'utf8'))[0]);
    const asleep = wakeups();
    await sleep(3000);
    check('no thread of the program wakes up', wakeups(), asleep);
    console.log(`  memory of the program: ${status(program, 'VmRSS')} kB, ${status(program, 'RssAnon')} kB of its own`);
    await other.close(), await page.close(), await program.kill();
  },

  async looks(chrome) {
    const program = start('Palette=2\n'), address = await program.address();
    const plain = await chrome.page(address, { before: 'delete globalThis.WebAssembly' });
    await plain.ready(), await plain.click('[name=ShowShapes]'), await program.saved('ShowShapes', 'false');
    check('no pictures, but no errors without WebAssembly', plain.log, []);
    await plain.shot('plain.png'), await plain.close();
    for (const [name, tab, act, options] of [
      ['looks', 0, 0, { scale: 2, language: 'zh-TW' }], ['reactions', 1, 7, { scale: 2, language: 'zh-TW' }], ['compatibility', 2, 9, { scale: 2, language: 'zh-TW' }],
      ['dark', 0, 2, { scale: 1.25, dark: true }], ['narrow', 0, 4, { width: 760, height: 620 }], ['zoomed', 0, 2, { scale: 5 }], ['largest', 0, 2, { width: 420, height: 300, scale: 12.5 }], ['narrowest', 1, 11, { width: 420, height: 1080, dark: true, language: 'zh-TW' }],
    ]) {
      const page = await chrome.page(address, options);
      await page.ready(), await page.run(`document.querySelector('#tab${tab}').click()`), await page.run(`document.querySelectorAll('#acts button')[${act}].click()`), await sleep(500);
      check(`${name} fits`, [await page.run('document.documentElement.scrollWidth <= innerWidth'), page.log], [true, []]);
      await page.shot(`${name}.png`), await page.close();
    }
    await program.kill();
  },
};

const chrome = await browser('/tmp/profile', '--host-resolver-rules=MAP evil.example 127.0.0.1');
for (const [name, test] of Object.entries(tests)) {
  if (!name.includes(process.argv[2] ?? '')) continue;
  console.log(name);
  await test(chrome).catch(error => (bad++, console.log('  FAILED', error.stack)));
}
chrome.stop();
console.log(`${good} checks passed, ${bad} failed`);
process.exit(bad ? 1 : 0);
