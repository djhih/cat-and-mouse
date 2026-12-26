// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// As much of the DevTools protocol as the tests need, without any package.
import { spawn } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';

export const sleep = ms => new Promise(done => setTimeout(done, ms));
export async function until(what, test, ms = 8000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(25)) {
    const result = await test();
    if (result) return result;
  }
  throw Error(`waited in vain for ${what}`);
}

const KEYS = { Tab: 9, Enter: 13, ' ': 32, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 };

export async function browser(profile, ...options) {
  const name = ['google-chrome-stable', 'chromium', 'google-chrome'].find(name => existsSync(`/usr/bin/${name}`));
  const child = spawn(name, ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--disable-gpu',
    '--disable-dev-shm-usage', ...options, 'about:blank'], { stdio: 'ignore' });
  const file = `${profile}/DevToolsActivePort`;
  const [port, path] = await until('Chrome', () => existsSync(file) && /(\d+)\n(\S+)/.exec(readFileSync(file, 'utf8'))?.slice(1), 20000);
  const socket = new WebSocket(`ws://127.0.0.1:${port}${path}`), waiting = new Map(), logs = new Map();
  await new Promise(done => socket.onopen = done);
  socket.onmessage = ({ data }) => {
    const { id, result, error, sessionId, method, params } = JSON.parse(data);
    if (id) {
      const [done, failed] = waiting.get(id);
      waiting.delete(id);
      error ? failed(Error(error.message)) : done(result);
    } else if (method === 'Runtime.exceptionThrown') {
      logs.get(sessionId)?.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    } else if (method === 'Log.entryAdded') {
      logs.get(sessionId)?.push(params.entry.text);
    }
  };
  let count = 0;
  const call = (method, params = {}, sessionId) => new Promise((...way) => {
    waiting.set(++count, way);
    socket.send(JSON.stringify({ id: count, method, params, sessionId }));
  });

  async function page(url, { width = 930, height = 620, scale = 1, dark = false, language = 'en-US', before = '' } = {}) {
    const { targetId } = await call('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
    const own = (method, params) => call(method, params, sessionId), log = [];
    logs.set(sessionId, log);
    const media = (dark, still) => own('Emulation.setEmulatedMedia', { features: [
      { name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }, { name: 'prefers-reduced-motion', value: still ? 'reduce' : 'no-preference' }] });
    for (const domain of ['Page', 'Runtime', 'Log']) await own(`${domain}.enable`);
    await media(dark, false);
    await own('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false });
    await own('Emulation.setUserAgentOverride', { userAgent: 'test', acceptLanguage: language });
    await own('Page.addScriptToEvaluateOnNewDocument', { source: before });
    await own('Page.navigate', { url });

    const run = async expression => {
      const { result, exceptionDetails } = await own('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
      if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      return result.value;
    };
    const mouse = (type, x, y) => own('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
    /** From the middle of an element to another part of its width. */
    const drag = async (selector, part) => {
      const [x, y, w, h] = await run(`(r => [r.x, r.y, r.width, r.height])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
      await mouse('mousePressed', x + w / 2, y + h / 2);
      for (let i = 1; i <= 8 && part !== .5; i++) await mouse('mouseMoved', x + w / 2 + (part - .5) * w * i / 8, y + h / 2);
      await mouse('mouseReleased', x + part * w, y + h / 2);
    };
    const key = async key => {
      const text = { ' ': ' ', Enter: '\r' }[key];
      for (const type of ['keyDown', 'keyUp']) await own('Input.dispatchKeyEvent', { type, key, windowsVirtualKeyCode: KEYS[key], text: type === 'keyDown' ? text : undefined });
    };
    return {
      targetId, call: own, log, run, media, drag, key, click: selector => drag(selector, .5), type: text => own('Input.insertText', { text }),
      ready: () => until('the page', () => run("!!document.querySelector('main:not([hidden])')")),
      shot: async file => writeFileSync(file, Buffer.from((await own('Page.captureScreenshot')).data, 'base64')),
      close: () => call('Target.closeTarget', { targetId }),
    };
  }
  return { call, page, stop: () => child.kill() };
}
