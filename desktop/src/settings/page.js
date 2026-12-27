// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// The settings page. The server (mod.rs) tells the settings with their limits and saves every change at once; the core,
// as WebAssembly, draws the same cats as in the program.
import { CANVAS, Core, Pose } from './core.js';

const CHINESE = navigator.language.toLowerCase().startsWith('zh');
const TEXTS = {
  zh: {
    title: '貓與滑鼠設定', stage: '預覽', realSize: '實際大小', drag: '左右拖曳，讓貓咪轉身', turntable: '轉動貓咪', acts: '動作',
    facings: ['朝左', '朝左上', '朝上', '朝右上', '朝右', '朝右下', '朝下', '朝左下'],
    actNames: ['走路', '跑步', '揮掌', '拖曳', '打滾', '等待', '伸懶腰', '呼嚕', '頭暈', '喵', '坐下', '睡覺'],
    tabs: '設定分類', looks: '外觀', reactions: '互動', compatibility: '相容性',
    Style: '畫風', styleNames: ['貼紙', '插畫', '無白點', '無鼻子'],
    Palette: '毛色', coatNames: ['三花', '黑貓', '橘貓', '灰貓', '暹羅貓', '白貓', '自訂'],
    FurColor: '毛色', PatchColor: '花紋', EyeColor: '眼睛', Size: '大小',
    ShowDot: ['中間點', '標出實際會點到的位置'], DotSize: '中間點大小', DotColor: '中間點顏色', DotColorShort: '顏色',
    ShowShapes: ['跟著換形狀', '移到文字、連結或視窗邊緣時，換成對應的游標'],
    ReactClicks: ['點擊與拖曳', '按一下就揮掌，按住就抓著一起走'], ReactScroll: ['捲動', '朝捲動的方向打滾'],
    ReactShake: ['用力甩動', '甩得太大力，貓咪會頭暈跌倒'], ReactPurr: ['輕輕撫摸', '慢慢來回移動，貓咪會呼嚕'],
    ReactVolume: ['調整音量', '冒出 MEOW 對話框，音量越大框越大'], ReactBusy: ['等待程式', '程式忙碌時，坐著陪你等'],
    SleepAfter: ['睡覺', '停著不動這麼久，就會睡著'], less: '減少', more: '增加',
    PauseInFullscreen: ['全螢幕時休息', '看影片、玩遊戲時，換回一般游標'],
    HidePointer: ['隱藏一般游標', '游標會閃爍或自己跑出來時可以關掉，貓咪會陪在旁邊'],
    pixels: n => `${n} 像素`, seconds: n => n ? `${n} 秒` : '不睡覺',
    ready: '變更會立即生效', restored: '已還原預設值', failed: '無法儲存，會再試一次', restore: '還原預設值', undo: '復原',
    ended: '設定頁已經關閉。要再調整時，請從貓咪的圖示重新開啟。', moved: '設定已經在另一個視窗開啟。', here: '改在這裡設定',
  },
  en: {
    title: 'Cat and Mouse settings', stage: 'Preview', realSize: 'Real size', drag: 'Drag to turn the cat', turntable: 'Turn the cat', acts: 'Poses',
    facings: ['left', 'up left', 'up', 'up right', 'right', 'down right', 'down', 'down left'],
    actNames: ['Walk', 'Run', 'Swat', 'Drag', 'Roll', 'Wait', 'Stretch', 'Purr', 'Dizzy', 'Meow', 'Sit', 'Sleep'],
    tabs: 'Kinds of settings', looks: 'Looks', reactions: 'Reactions', compatibility: 'Compatibility',
    Style: 'Style', styleNames: ['Sticker', 'Inked', 'No glint', 'No nose'],
    Palette: 'Coat', coatNames: ['Calico', 'Black', 'Orange', 'Gray', 'Siamese', 'White', 'Custom'],
    FurColor: 'Fur', PatchColor: 'Pattern', EyeColor: 'Eyes', Size: 'Size',
    ShowDot: ['Dot', 'Marks the spot that you really click'], DotSize: 'Size of the dot', DotColor: 'Color of the dot', DotColorShort: 'Color',
    ShowShapes: ['Special pointers', 'Take the place of the dot over text, links and window edges'],
    ReactClicks: ['Clicking and dragging', 'Swats at every click and holds on while you drag'], ReactScroll: ['Scrolling', 'Rolls over in the same direction'],
    ReactShake: ['Shaking', 'Gets dizzy and falls over if you shake hard'], ReactPurr: ['Petting', 'Purrs when you move slowly back and forth'],
    ReactVolume: ['Volume', 'Shows a MEOW bubble, larger when it is louder'], ReactBusy: ['Waiting', 'Sits with you while a program is busy'],
    SleepAfter: ['Sleeping', 'Falls asleep after resting for this long'], less: 'Less', more: 'More',
    PauseInFullscreen: ['Rest in full screen', 'Brings back the ordinary pointer for films and games'],
    HidePointer: ['Hide the ordinary pointer', 'Switch this off if it flickers or keeps coming back; the cat then stays beside it'],
    pixels: n => `${n} px`, seconds: n => n ? `${n} s` : 'Never',
    ready: 'Changes take effect at once', restored: 'Defaults restored', failed: 'Could not save, trying again', restore: 'Restore defaults', undo: 'Undo',
    ended: 'The settings page has ended. To change something else, open it again from the icon of the cat.', moved: 'The settings are open in another window.', here: 'Continue here',
  },
}[CHINESE ? 'zh' : 'en'];

const UNITS = { Size: TEXTS.pixels, DotSize: TEXTS.pixels, SleepAfter: TEXTS.seconds };
const CUSTOM = 6;

// What the buttons below the stage play, again and again, and what the cat does by itself.
const ACTS = [
  [Pose.WALK], [Pose.RUN], [Pose.SWAT_LEFT, Pose.SWAT_RIGHT, Pose.BOTH_PAWS], [Pose.DRAG], [Pose.ROLL], [Pose.LOAD],
  [Pose.STRETCH], [Pose.PURR], [Pose.SPIN_FALL], [Pose.MEOW], [Pose.SIT], [Pose.LIE_DOWN, Pose.SLEEP, Pose.SLEEP, Pose.WAKE_UP],
];
const QUIET = [Pose.IDLE, Pose.STRETCH, Pose.IDLE, Pose.WALK, Pose.SIT, Pose.PURR];
const TELLING = { [Pose.ROLL]: 1, [Pose.SWAT_LEFT]: 2, [Pose.SPIN_FALL]: 16 };   // the frame that shows best what a pose is about; 3 for others

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const pause = ms => new Promise(done => setTimeout(done, ms));
const form = $('#settings');
const lessMotion = matchMedia('(prefers-reduced-motion: reduce)');

// ---- Drawing

// Some browsers can be told to do without WebAssembly. Then there are no pictures, but all settings.
const core = await (async () => new Core((await WebAssembly.instantiateStreaming(fetch('catcore.wasm'))).instance.exports))().catch(() => null);
const LARGEST = 1300;   // the core does not draw larger pictures

/** From premultiplied B, G, R, A, as the core draws, to R, G, B, A, not premultiplied, as a canvas wants it. */
function toImage(pixels, size) {
  const image = new ImageData(size, size), { data } = image;
  for (let i = 0; i < pixels.length; i += 4) {
    const alpha = pixels[i + 3];
    if (!alpha) continue;   // most of them
    data[i] = pixels[i + 2] * 255 / alpha;
    data[i + 1] = pixels[i + 1] * 255 / alpha;
    data[i + 2] = pixels[i] * 255 / alpha;
    data[i + 3] = alpha;
  }
  return image;
}

/** In the chosen look, or partly in another one: `other` names a Style or a Palette. */
function draw(pose, frame, facing, size, other) {
  const { Style: style, Palette: coat } = { ...settings, ...other }, colors = +coat === CUSTOM ? [settings.FurColor, settings.PatchColor, settings.EyeColor] : undefined;
  return toImage(core.render({ pose, frame, facing }, { style, coat, colors }, size), size);
}
function drawDot(size) { return toImage(core.renderDot(settings.DotColor, size), size); }

/** Puts a picture, or only a part of it, in the middle of a square canvas. Everything in pixels of the screen. */
function put(canvas, image, side = image.width, part = [0, 0, image.width, image.height]) {
  canvas.width = canvas.height = side;
  canvas.getContext('2d').putImageData(image, (side - part[2] >> 1) - part[0], (side - part[3] >> 1) - part[1], ...part);
  return canvas;
}

/** x, y, width and height of what is clearly visible in a picture. */
function outline({ data, width: size }, top = 0) {
  let [left, right, first, last] = [size, 0, size, 0];
  for (let y = top; y < size; y++) for (let x = 0; x < size; x++) if (data[(y * size + x) * 4 + 3] > 127) {
    [left, right, first, last] = [Math.min(left, x), Math.max(right, x), Math.min(first, y), y];
  }
  return [left, first, right - left + 1, last - first + 1];
}

/**
 * One still cat, cut to its outline, in the middle of a canvas `side` pixels wide. As large as `room` allows, but a curled
 * up one must not look larger than a standing one.
 */
function portrait(canvas, pose, room, side, other) {
  const picture = size => draw(pose, TELLING[pose] ?? 3, 0, size, other), [, , width, height] = outline(picture(CANVAS));
  const image = picture(Math.round(CANVAS * room * devicePixelRatio / Math.max(74, width, height)));
  return put(canvas, image, Math.round(side * devicePixelRatio), outline(image));
}

/** The face of a sitting cat, which is where the drawing styles differ. The same part of the canvas as in windows/icon.rs. */
function closeUp(canvas, side, other) {
  const pixels = Math.min(Math.round(side * devicePixelRatio), Math.floor(LARGEST * 40 / CANVAS)), scale = pixels / 40;
  return put(canvas, draw(Pose.SIT, 0, 6, Math.round(CANVAS * scale), other), pixels, [Math.round(28 * scale), Math.round(9.5 * scale), pixels, pixels]);
}

const scratch = document.createElement('canvas');
const stage = {
  canvas: $('#stage canvas'),
  act: -1, step: 0, frame: 0, timer: 0, queued: 0,
  angle: -45, target: -45, turning: 0,   // of the turntable in degrees, 45 for each direction

  get poses() { return ACTS[this.act] ?? QUIET; },
  get pose() { return this.poses[this.step]; },
  get facing() { return (Math.round(this.angle / 45) % 8 + 8) % 8; },

  perform(act) {
    this.act = act;
    this.step = this.frame = 0;
    if (lessMotion.matches) {   // one picture says it all
      this.step = Math.max(0, this.poses.indexOf(Pose.SLEEP));
      this.frame = TELLING[this.pose] ?? 3;
    }
    $$('#acts button').forEach((button, i) => button.ariaPressed = i === act);
    this.start();
    this.paint();
  },
  play(pose) { this.perform(ACTS.findIndex(act => act.includes(pose))); },

  start() {
    clearInterval(this.timer);
    if (core && !document.hidden && !lessMotion.matches) this.timer = setInterval(() => this.tick(), core.timing(this.pose).ms);
  },
  tick() {
    const { pose } = this, { frames, ms, loops } = core.timing(pose);
    this.frame++;
    if (this.frame * ms >= (loops ? 2600 : frames * ms + 700)) {   // the last frame of the others stays a little
      this.step = (this.step + 1) % this.poses.length;
      if (this.pose !== pose || !loops) this.frame = 0;   // otherwise it would stumble
      this.start();
    } else if (!loops && this.frame >= frames) {
      return;
    }
    this.paint();
  },

  /** `settle`: glides to the nearest of the eight directions. */
  turn(degrees, settle) {
    cancelAnimationFrame(this.turning);
    this.target = settle ? Math.round(degrees / 45) * 45 : degrees;
    this.canvas.ariaValueNow = (this.target / 45 % 8 + 8) % 8 | 0;
    this.canvas.ariaValueText = TEXTS.facings[this.canvas.ariaValueNow];
    const from = this.angle, start = performance.now(), length = settle && !lessMotion.matches ? 200 : 0;
    const glide = now => {
      const left = length ? Math.max(0, 1 - (now - start) / length) ** 3 : 0;
      this.angle = this.target + (from - this.target) * left;
      this.paint();
      if (left) this.turning = requestAnimationFrame(glide);
    };
    glide(start);
  },

  /** The cat and the dot next to it, with the same rounding as in the program. */
  drawCat(g, x, y, size) {
    const ratio = devicePixelRatio, pixels = Math.round(size * ratio);
    [x, y] = [Math.round(x * ratio), Math.round(y * ratio)];
    g.drawImage(put(scratch, draw(this.pose, this.frame, this.facing, Math.min(pixels, LARGEST))), x, y, pixels, pixels);
    if (settings.ShowDot !== 'true') return;
    const across = Math.round(settings.DotSize * size / settings.Size * ratio) | 1;
    const [left, top] = core.anchor(this.facing).map(at => Math.round(at * pixels / CANVAS) - (across >> 1));
    g.drawImage(put(scratch, drawDot(across)), x + left, y + top);
  },

  /** Draws at the next occasion, once for any number of reasons; not at all as long as nobody can see the page. */
  paint() {
    if (core) this.queued ||= requestAnimationFrame(() => this.render(this.queued = 0));
  },
  render() {
    const { canvas } = this, { clientWidth: width, clientHeight: height } = canvas, ratio = devicePixelRatio, style = getComputedStyle(canvas);
    const [wide, high] = [Math.round(width * ratio), Math.round(height * ratio)];
    if (canvas.width !== wide || canvas.height !== high) [canvas.width, canvas.height] = [wide, high];
    const g = canvas.getContext('2d'), zoom = Math.min(1, width / 396, height / 400), x = width / 2, y = height - 74 * zoom, rx = 134 * zoom, ry = 44 * zoom;
    const disc = (color, x, y, rx, ry) => {
      g.fillStyle = style.getPropertyValue(color);
      g.beginPath();
      g.ellipse(x, y, rx, ry, 0, 0, 7);
      g.fill();
    };
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    g.clearRect(0, 0, width, height);
    disc('--edge', x, y + 7, rx, ry);
    g.fillRect(x - rx, y, 2 * rx, 7);
    disc('--card', x, y, rx, ry);
    for (let i = 0; i < 8; i++) {   // a mark for each direction; they turn with the table
      const angle = (180 + this.angle + 45 * i) * Math.PI / 180;
      disc('--mark', x + Math.cos(angle) * rx * .88, y + Math.sin(angle) * ry * .88, 4, 1.6);
    }
    g.setTransform(1, 0, 0, 1, 0, 0);
    // The large cat also grows a little with the size, so that the slider can be seen to work here too.
    const large = Math.min((260 + .4 * settings.Size) * zoom, CANVAS * settings.Size / settings.DotSize), foot = footing(this.facing);
    this.drawCat(g, x - foot[0] * large / CANVAS, y - foot[1] * large / CANVAS, large);
    this.drawCat(g, 16 - .1 * settings.Size, 6, +settings.Size);   // below its name; most pictures are empty at the left edge
  },
};

/**
 * Where the paws stand on the canvas of the core. It depends on the direction, because the cat makes room for the pointer.
 * Measured with the same look for all, so that the cat does not move when another one is chosen.
 */
function footing(facing) {
  return footing[facing] ??= (() => {
    const image = toImage(core.render({ pose: Pose.IDLE, facing }, { style: 0, coat: 1 }, CANVAS), CANVAS);
    const [, first, , height] = outline(image), bottom = first + height - 1;
    const [left, , width] = outline(image, bottom - 13);
    return [left + width / 2, bottom - 6];
  })();
}

// ---- The page

const row = name => `<span class="text"><b id="${name}">${TEXTS[name][0]}</b><small id="${name}-note">${TEXTS[name][1]}</small></span>`;
const described = name => `name="${name}" aria-labelledby="${name}" aria-describedby="${name}-note"`;
const radios = (name, texts, picture = '') => texts.map((text, i) => `<label>${picture}<input type="radio" name="${name}" value="${i}"><span>${text}</span></label>`).join('');
const still = '<canvas aria-hidden="true"></canvas>';

function build() {
  document.documentElement.lang = CHINESE ? 'zh-Hant-TW' : 'en';
  document.title = TEXTS.title;
  for (const element of $$('[data-text]')) element.textContent = TEXTS[element.dataset.text];
  for (const element of $$('[data-label]')) element.ariaLabel = TEXTS[element.dataset.label];
  for (const element of $$('.row')) {
    const name = element.dataset.switch ?? element.dataset.stepper;
    element.innerHTML = `<span class="well">${element.dataset.pose ? still : element.innerHTML}</span>${row(name)}` + (element.dataset.switch
      ? `<input type="checkbox" role="switch" ${described(name)}>`
      : `<span class="stepper"><button type="button" tabindex="-1" value="-1" aria-label="${TEXTS.less}">−</button><input role="spinbutton" inputmode="numeric" ${described(name)}>` +
        `<button type="button" tabindex="-1" value="1" aria-label="${TEXTS.more}">+</button></span>`);
  }
  $('#styles').innerHTML = radios('Style', TEXTS.styleNames, still);
  $('#coats').insertAdjacentHTML('afterbegin', radios('Palette', TEXTS.coatNames, still));
  $('#acts').innerHTML = TEXTS.actNames.map(name => `<button type="button" aria-pressed="false">${name}</button>`).join('');
  for (const [name, high] of Object.entries(highest)) {
    const field = form.elements[name];
    if (field?.type === 'range') [field.min, field.max] = [lowest[name], high];
    if (field?.role === 'spinbutton') [field.ariaValueMin, field.ariaValueMax] = [lowest[name], high];
  }
}

/** Among several buttons, the Tab key reaches one, and the arrow keys lead to the others. */
function rove(buttons, chosen) {
  const choose = button => buttons.forEach(other => other.tabIndex = other === button ? 0 : -1);
  choose(buttons[0]);
  buttons.forEach((button, i) => {
    button.addEventListener('click', () => (choose(button), chosen(i)));
    button.addEventListener('keydown', event => {
      const next = { ArrowLeft: i - 1, ArrowRight: i + 1, ArrowUp: i - 1, ArrowDown: i + 1, Home: 0, End: -1 }[event.key];
      if (next === undefined) return;
      event.preventDefault();
      const target = buttons.at(next % buttons.length);
      choose(target);
      target.focus();
      if (target.role === 'tab') target.click();
    });
  });
}

function openTab(chosen) {
  $$('[role=tab]').forEach((tab, i) => tab.ariaSelected = i === chosen);
  $$('[role=tabpanel]').forEach((panel, i) => panel.toggleAttribute('hidden', i !== chosen));
}

const hex = number => '#' + (+number).toString(16).padStart(6, '0');

/** Shows the settings in the fields. */
function fill() {
  for (const [name, value] of Object.entries(settings)) {
    const field = form.elements[name];
    if (field?.type === 'checkbox') field.checked = value === 'true';
    else if (field?.role === 'spinbutton') [field.value, field.ariaValueNow, field.ariaValueText] = [UNITS[name](+value), value, UNITS[name](+value)];
    else if (field) field.value = field.type === 'color' ? hex(value) : value;
  }
  refresh();
}

/** Shows everything that depends on the settings. */
let drawn = '';
function refresh() {
  for (const field of $$('input[type=range]')) {
    const text = UNITS[field.name](+settings[field.name]);
    [field.ariaValueText, $('output', field.parentElement).textContent] = [text, text];
    field.style.setProperty('--part', (field.value - field.min) / (field.max - field.min));
  }
  $('fieldset').disabled = settings.ShowDot !== 'true';
  $('#colors').hidden = +settings.Palette !== CUSTOM;
  if (!core) return;
  const look = [settings.Style, settings.Palette, settings.FurColor, settings.PatchColor, settings.EyeColor, devicePixelRatio].join();
  if (look !== drawn) {
    drawn = look;
    $$('#styles canvas').forEach((canvas, i) => closeUp(canvas, 48, { Style: i }));
    $$('#coats canvas').forEach((canvas, i) => portrait(canvas, Pose.IDLE, 60, 60, { Palette: i }));
    for (const element of $$('[data-pose]')) portrait($('canvas', element), Pose[element.dataset.pose], 48, 56);
    $('link[rel=icon]').href = portrait(scratch, Pose.IDLE, 64, 64).toDataURL();
  }
  put($('#sample'), drawDot(Math.round(settings.DotSize * devicePixelRatio) | 1), Math.round(56 * devicePixelRatio));
  stage.paint();
}

// ---- Settings: lines of "Name=value", all values as text

const parse = text => Object.fromEntries(text.trim().split('\n').map(line => line.split('=')));
const lines = settings => Object.entries(settings).map(entry => entry.join('=') + '\n').join('');
const send = changes => fetch('settings', { method: 'POST', body: lines(changes), keepalive: true });
const overview = await fetch('settings').then(answer => answer.text()).catch(() => '');
let [settings, usual, lowest, highest] = overview.split('\n\n').map(parse);

let waiting = {}, saving = false, undo = null;

function change(changes) {
  if (undo) offer(null);
  Object.assign(settings, changes);
  Object.assign(waiting, changes);
  refresh();
  save();
}

async function save() {
  if (saving || !Object.keys(waiting).length) return;
  saving = true;
  const sent = waiting;
  waiting = {};
  try {
    const answer = await send(sent), text = await answer.text();
    if (!answer.ok) throw text;
    if ($('footer').className) offer(undo);
    if (!Object.keys(waiting).length && text !== lines(settings)) {   // somebody else has changed something, too
      settings = parse(text);
      fill();
    }
  } catch (error) {
    waiting = { ...sent, ...waiting };
    say(`${TEXTS.failed}${typeof error === 'string' ? `: ${error}` : ''}`, true);
    await pause(2000);
  }
  await pause(150);   // a slider makes dozens of changes, and the cat reads every one of them
  saving = false;
  save();
}

function say(text, bad = false) {
  $('footer').className = bad ? 'bad' : '';
  $('footer p').textContent = text;
}

/** After "restore defaults", the same button takes it back until something else is changed. */
function offer(before) {
  undo = before;
  $('#restore').textContent = undo ? TEXTS.undo : TEXTS.restore;
  say(undo ? TEXTS.restored : TEXTS.ready);
}

function restore() {
  const before = undo ? null : { ...settings };
  change({ ...(undo ?? usual) });
  offer(before);
  fill();
}

// ---- Input

function listen() {
  form.addEventListener('submit', event => event.preventDefault());
  form.addEventListener('input', ({ target }) => {
    if (target.role === 'spinbutton') return;   // half a number
    const value = target.type === 'checkbox' ? String(target.checked) : target.type === 'color' ? String(parseInt(target.value.slice(1), 16)) : target.value;
    change({ [target.name]: value });
    const { pose } = target.closest('.row')?.dataset ?? {};
    if (pose && target.checked && target.name.startsWith('React')) stage.play(Pose[pose]);
  });
  for (const field of $$('[role=spinbutton]')) {
    const set = value => {
      change({ [field.name]: String(Math.min(highest[field.name], Math.max(lowest[field.name], value))) });
      fill();
    };
    const step = by => set(+settings[field.name] + 5 * by);
    field.addEventListener('focus', () => field.select());
    field.addEventListener('change', () => set(parseInt(field.value) >= 0 ? parseInt(field.value) : settings[field.name]));
    field.addEventListener('keydown', event => {
      const by = { ArrowUp: 1, ArrowDown: -1, PageUp: 12, PageDown: -12 }[event.key];
      if (by) event.preventDefault(), step(by);
      if (event.key === 'Enter') field.blur();
    });
    for (const button of $$('button', field.parentElement)) button.addEventListener('click', () => step(+button.value));
  }
  $('#restore').addEventListener('click', restore);

  const { canvas } = stage;
  canvas.addEventListener('keydown', event => {
    const by = { ArrowLeft: 45, ArrowDown: 45, ArrowRight: -45, ArrowUp: -45 }[event.key];
    if (by) event.preventDefault(), stage.turn(stage.target + by, true);
  });
  canvas.addEventListener('pointerdown', down => {
    if (down.button) return;
    const from = stage.angle, move = event => stage.turn(from - (event.clientX - down.clientX) * 180 / 268, false);   // the front follows the hand
    canvas.setPointerCapture(down.pointerId);
    canvas.addEventListener('pointermove', move);
    canvas.addEventListener('lostpointercapture', () => {
      canvas.removeEventListener('pointermove', move);
      stage.turn(stage.angle, true);
    }, { once: true });
  });
  document.addEventListener('visibilitychange', () => stage.start());
  lessMotion.addEventListener('change', () => stage.perform(stage.act));
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => stage.paint());
  new ResizeObserver(() => stage.paint()).observe(canvas);
  addEventListener('resize', refresh);   // also comes with another resolution
  addEventListener('pagehide', () => Object.keys(waiting).length && send(waiting));
}

/** An open connection tells the server that the page is still there. */
async function stay() {
  for (let tries = 0; tries < 3; tries++) {
    try {
      const { body } = await fetch('stay');
      tries = 0;
      const { value } = await body.getReader().read();   // nothing comes before the end, except that another page took over
      if (value) return leave(TEXTS.moved, true);
    } catch {}
    await pause(300);
  }
  leave(TEXTS.ended);
}

function leave(text, back = false) {
  if (back) close();   // works in a fresh tab or window; otherwise the words have to do
  $('dialog p').textContent = text;
  $('dialog button').hidden = !back;
  $('dialog button').onclick = () => location.reload();
  $('dialog').oncancel = event => event.preventDefault();
  $('dialog').showModal();
}

if (overview) {
  build();
  listen();
  rove($$('[role=tab]'), openTab);
  rove($$('#acts button'), i => stage.perform(i === stage.act ? -1 : i));
  openTab(0);
  offer(null);
  $('#stage').hidden = !core;
  $('main').hidden = false;
  fill();
  stage.turn(-45);
  stage.perform(-1);
  stay();
} else {
  leave(TEXTS.ended);
}
