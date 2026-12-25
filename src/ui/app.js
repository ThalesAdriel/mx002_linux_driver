'use strict';
// The configuration stays a text file: the page edits its lines and the driver
// validates the result, so comments and hand-made changes survive.

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const fields = new Map(); // setting -> { get, set, box, input }
let keyNames = new Set();
let saved = {};
let defaults = {};
let undo = null;
let screens = [];

const ALIASES = {
  CTRL: 'LEFTCTRL', CONTROL: 'LEFTCTRL', SHIFT: 'LEFTSHIFT', ALT: 'LEFTALT', ALTGR: 'RIGHTALT',
  SUPER: 'LEFTMETA', META: 'LEFTMETA', WIN: 'LEFTMETA', ESCAPE: 'ESC', RETURN: 'ENTER', DEL: 'DELETE',
};
const CODES = {
  ControlLeft: 'LEFTCTRL', ControlRight: 'RIGHTCTRL', ShiftLeft: 'LEFTSHIFT', ShiftRight: 'RIGHTSHIFT',
  AltLeft: 'LEFTALT', AltRight: 'RIGHTALT', MetaLeft: 'LEFTMETA', MetaRight: 'RIGHTMETA',
  Escape: 'ESC', ArrowUp: 'UP', ArrowDown: 'DOWN', ArrowLeft: 'LEFT', ArrowRight: 'RIGHT',
  BracketLeft: 'LEFTBRACE', BracketRight: 'RIGHTBRACE', Backquote: 'GRAVE', Quote: 'APOSTROPHE',
  Period: 'DOT', Equal: 'EQUAL', IntlBackslash: '102ND', IntlRo: 'RO', ContextMenu: 'COMPOSE',
  PrintScreen: 'SYSRQ', NumpadAdd: 'KPPLUS', NumpadSubtract: 'KPMINUS', NumpadMultiply: 'KPASTERISK',
  NumpadDivide: 'KPSLASH', NumpadDecimal: 'KPDOT', NumpadEnter: 'KPENTER', NumpadComma: 'KPCOMMA',
};

/* ---- configuration text ---- */

const LINE = /^\s*([^#=\s]+)\s*=([^#]*)/;

function parse(text) {
  const values = {};
  for (const line of text.split('\n')) {
    const match = LINE.exec(line);
    if (match) values[match[1]] = normalize(match[1], match[2].trim());
  }
  return values;
}

/** One spelling per value, so that equal settings compare equal. */
function normalize(key, value) {
  value = value.replace(/\s+/g, '');
  if (/^(swap_axes|invert_[xy]|strip\.enabled)$/.test(key)) {
    return String(/^(true|yes|on|1)$/.test(value));
  }
  if (key === 'screen' && !value.includes('+')) return `${value}+0+0`;
  if (key === 'desktop') return value.split('+')[0];
  return value;
}

/** Change only the lines whose value differs, keeping their comments. */
function merge(text, wanted) {
  const current = { ...defaults, ...parse(text) };
  const lines = text.replace(/\n+$/, '').split('\n');
  for (const [key, value] of Object.entries(wanted)) {
    if ((current[key] ?? '') === value) continue;
    const at = lines.findLastIndex((line) => LINE.exec(line)?.[1] === key);
    if (at < 0) lines.push(`${key} = ${value}`);
    else lines[at] = lines[at].replace(/=[^#]*?(\s*)(#.*)?$/, (_, gap, note) => `= ${value}${note ? gap + note : ''}`);
  }
  return `${lines.join('\n')}\n`;
}

/* ---- building the form ---- */

function make(tag, properties = {}, ...children) {
  const node = Object.assign(document.createElement(tag), properties);
  node.append(...children);
  return node;
}

function register(key, box, input, get, set) {
  fields.set(key, { box, input, get, set });
  box.addEventListener('input', changed);
  box.addEventListener('focusout', () => showError(key, problem(key)));
}

function buildCombo(box, key, label) {
  const input = make('input', { id: `field-${key}`, autocomplete: 'off', spellcheck: false });
  input.setAttribute('list', 'keys');
  const button = make('button', { type: 'button', textContent: 'Gravar' });
  button.setAttribute('aria-label', `Gravar teclas: ${label}`);
  box.append(make('label', { htmlFor: input.id, textContent: label }), make('div', { className: 'entry' }, input, button));
  register(key, box, input, () => normalize(key, input.value), (value) => { input.value = value; });
  input.addEventListener('focus', () => suggest(input));
  input.addEventListener('input', () => suggest(input));
  input.addEventListener('change', () => { input.value = canonical(input.value); changed(); });
  button.addEventListener('click', () => record(input, button));
}

function buildSlider(box) {
  const { slider: key, label, min = 0, max, limit, step = 1 } = box.dataset;
  const id = `field-${key}`;
  const number = make('input', { type: 'number', id, min, max: limit, step: 1, required: true });
  const range = make('input', { type: 'range', min, max, step });
  range.setAttribute('aria-label', label);
  const follow = () => {
    range.value = number.value;
    range.style.setProperty('--fill', (range.value - min) / (max - min));
  };
  box.className = 'slider';
  box.append(make('label', { htmlFor: id, textContent: label }), make('div', {}, range, number));
  range.addEventListener('input', () => { number.value = range.value; follow(); });
  number.addEventListener('input', follow);
  register(key, box, number, () => number.value, (value) => { number.value = value; follow(); });
}

const JOIN = {
  desktop: ([w, h]) => `${w}x${h}`,
  screen: ([w, h, x, y]) => `${w}x${h}+${x}+${y}`,
};

function buildNumbers(box) {
  const { numbers: key, labels, min = 0 } = box.dataset;
  const inputs = labels.split(',').map((label, n) => {
    const least = key === 'screen' && n < 2 ? 1 : min;
    const input = make('input', { type: 'number', min: least, max: 65535, required: true });
    box.append(make('label', {}, label, input));
    return input;
  });
  const holder = make('div');
  box.replaceWith(holder);
  holder.append(box);
  register(key, holder, inputs[0],
    () => (JOIN[key] ?? ((values) => values.join(',')))(inputs.map((input) => input.value)),
    (value) => value.split(/[x+,]/).forEach((part, n) => { if (inputs[n]) inputs[n].value = part; }));
}

function build() {
  for (const group of $$('[data-combos]')) {
    for (const id of group.dataset.ids.split(' ')) {
      const box = make('div');
      group.append(box);
      buildCombo(box, `${group.dataset.combos}.${id}`, `${group.dataset.label} ${id}`);
    }
  }
  for (const box of $$('[data-combo]')) buildCombo(box, box.dataset.combo, box.dataset.label);
  $$('[data-slider]').forEach(buildSlider);
  $$('[data-numbers]').forEach(buildNumbers);
  for (const input of $$('[data-check]')) {
    const box = make('div');
    const label = input.parentNode;
    label.replaceWith(box);
    box.append(label);
    register(input.dataset.check, box, input, () => String(input.checked), (value) => { input.checked = value === 'true'; });
  }
}

/* ---- keys ---- */

/** Accept "ctrl + z" as well as "KEY_LEFTCTRL+KEY_Z". */
function canonical(value) {
  return value.toUpperCase().split('+').map((part) => part.trim()).filter(Boolean).map((name) => {
    const options = [name, `KEY_${ALIASES[name] ?? name}`, `BTN_${name}`];
    return options.find((option) => keyNames.has(option)) ?? name;
  }).join('+');
}

function suggest(input) {
  const prefix = input.value.slice(0, input.value.lastIndexOf('+') + 1);
  const list = $('#keys');
  if (list.dataset.prefix === prefix) return;
  list.dataset.prefix = prefix;
  list.replaceChildren(...[...keyNames].map((name) => make('option', { value: prefix + name })));
}

function keyFor(code) {
  const name = CODES[code] ?? code.replace(/^(Key|Digit)/, '').replace(/^Numpad/, 'KP').toUpperCase();
  return keyNames.has(`KEY_${name}`) ? `KEY_${name}` : null;
}

/** Collect keys until all of them are released. */
function record(input, button) {
  if (button.getAttribute('aria-pressed') === 'true') return;
  const held = new Set();
  const combo = [];
  const controller = new AbortController();
  const options = { capture: true, signal: controller.signal };
  const finish = () => {
    controller.abort();
    button.setAttribute('aria-pressed', 'false');
    button.textContent = 'Gravar';
    if (!combo.length) return;
    input.value = combo.join('+');
    input.dispatchEvent(new Event('change', { bubbles: true }));
    input.dispatchEvent(new Event('focusout', { bubbles: true }));
  };
  button.setAttribute('aria-pressed', 'true');
  button.textContent = 'Aperte';
  addEventListener('keydown', (event) => {
    event.preventDefault();
    event.stopPropagation();
    held.add(event.code);
    const key = keyFor(event.code);
    if (key && !combo.includes(key) && combo.length < 4) combo.push(key);
  }, options);
  addEventListener('keyup', (event) => {
    event.preventDefault();
    event.stopPropagation();
    // The Enter or Space that started the recording is released here first.
    if (held.delete(event.code) && !held.size) finish();
  }, options);
  addEventListener('pointerdown', finish, options);
  addEventListener('blur', (event) => { if (event.target === window) finish(); }, options);
}

/* ---- checks and preview ---- */

function values() {
  return Object.fromEntries([...fields].map(([key, field]) => [key, field.get()]));
}

function problem(key) {
  const { box, get } = fields.get(key);
  const bad = $$('input[type=number]', box).find((input) => !input.checkValidity());
  if (bad) return `Use um número inteiro de ${bad.min} a ${bad.max}.`;
  const value = get();
  if (/^(button|pen|strip)\.\d/.test(key) && value) {
    const names = value.split('+');
    const unknown = names.find((name) => !keyNames.has(name));
    if (unknown !== undefined) return `"${unknown}" não é o nome de uma tecla. Escolha uma da lista ou grave o atalho.`;
    if (names.length > 4) return 'Use no máximo quatro teclas.';
  }
  if (key === 'tablet_area' || key === 'strip.area') {
    const [x0, y0, x1, y1] = value.split(',').map(Number);
    if (x1 <= x0 || y1 <= y0) return 'A direita deve ser maior que a esquerda, e a base maior que o topo.';
  }
  if (key === 'screen') {
    const [w, h, x, y] = value.split(/[x+]/).map(Number);
    const [width, height] = fields.get('desktop').get().split('x').map(Number);
    if (x + w > width || y + h > height) return `A tela precisa caber na área de trabalho de ${width} por ${height}.`;
  }
  if (key === 'strip.enabled' && value === 'true' && ![...Array(10).keys()].some((n) => fields.get(`strip.${n}`).get())) {
    return 'Defina as teclas de pelo menos uma zona ou desligue a faixa.';
  }
  return '';
}

function showError(key, message) {
  const { box, input } = fields.get(key);
  $('.error', box)?.remove();
  input.setAttribute('aria-invalid', String(Boolean(message)));
  input.removeAttribute('aria-describedby');
  if (!message) return;
  const note = make('p', { className: 'error', id: `error-${key}` });
  note.append(draw('svg', { viewBox: '0 0 16 16', 'aria-hidden': true },
    draw('path', { d: 'M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1ZM7 4h2v5H7V4Zm0 6h2v2H7v-2Z', fill: 'currentColor' })), message);
  box.append(note);
  input.setAttribute('aria-describedby', note.id);
}

function reveal(key, message) {
  showError(key, message);
  const { box, input } = fields.get(key);
  const details = box.closest('details');
  if (details) details.open = true;
  input.focus();
}

function draw(tag, attributes, ...children) {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  node.append(...children);
  return node;
}
const rect = (name, x, y, width, height) =>
  draw('rect', { class: name, x, y, width: Math.max(0, width), height: Math.max(0, height) });

function preview() {
  const now = values();
  const [x0, y0, x1, y1] = now.tablet_area.split(',').map(Number);
  const [sx0, sy0, sx1, sy1] = now['strip.area'].split(',').map(Number);
  const side = Math.max(4096, x1, y1);
  const tablet = $('#tablet-map');
  tablet.setAttribute('viewBox', `${-side * 0.03} ${-side * 0.03} ${side * 1.06} ${side * 1.06}`);
  const zones = now['strip.enabled'] !== 'true' ? [] : [...Array(10).keys()]
    .map((n) => rect('zone', sx0 + ((sx1 - sx0) * n) / 10, sy0, (sx1 - sx0) / 10, sy1 - sy0));
  tablet.replaceChildren(rect('whole', 0, 0, side, side), rect('used', x0, y0, x1 - x0, y1 - y0), ...zones);

  const [width, height] = now.desktop.split('x').map(Number);
  const [w, h, x, y] = now.screen.split(/[x+]/).map(Number);
  const desktop = $('#desktop-map');
  desktop.setAttribute('viewBox', `${-width * 0.03} ${-height * 0.03} ${width * 1.06} ${height * 1.06}`);
  const others = screens.map((s) => rect('whole', s.x, s.y, s.w, s.h));
  desktop.replaceChildren(rect('whole', 0, 0, width, height), ...others, rect('used', x, y, w, h));
  for (const button of $$('#screens button')) button.setAttribute('aria-pressed', String(button.value === `${now.desktop} ${now.screen}`));

  const base = Number(now.pressure_base);
  const threshold = Number(now.pressure_threshold);
  $('#pressure').textContent = threshold < base
    ? `A caneta desenha quando a leitura bruta fica abaixo de ${base - threshold}. O traço mais forte chega a ${base * now.pressure_scale}.`
    : `A caneta não desenha com estes valores. Deixe a pressão necessária abaixo de ${base}.`;
}

function pending() {
  const now = values();
  return Object.keys(now).filter((key) => now[key] !== (saved[key] ?? '')).length;
}

function changed() {
  preview();
  for (const [key, { input }] of fields) if (input.getAttribute('aria-invalid') === 'true') showError(key, problem(key));
  const count = pending();
  undo = null;
  $('#undo').hidden = true;
  $('#discard').hidden = !count;
  say(count ? `${count} ${count === 1 ? 'mudança não salva' : 'mudanças não salvas'}` : 'Nenhuma mudança para salvar');
}

function say(message, failed = false) {
  $('#status').textContent = failed ? `Erro: ${message}` : message;
  $('#status').classList.toggle('error', failed);
}

function fill(next) {
  for (const [key, field] of fields) {
    field.set(next[key] ?? '');
    showError(key, '');
  }
  changed();
}

/** Replace every field, but offer the way back. */
function replaceAll(next, message) {
  const before = values();
  fill(next);
  undo = before;
  $('#undo').hidden = false;
  say(message);
}

/* ---- talking to the driver ---- */

/** The parser reports in English, as it does on the terminal. */
const TRANSLATIONS = [
  [/^line (\d+): /, 'linha $1: '],
  [/unknown setting: /, 'opção desconhecida: '],
  [/unknown key: (.*) \(see --list-keys\)/, 'tecla desconhecida: $1'],
  [/expected 'key = value'/, "esperado 'opção = valor'"],
  [/invalid (?:index|number|boolean): /, 'valor inválido: '],
  [/out of range (.*)\.\.(.*)/, 'fora do intervalo de $1 a $2'],
  [/at most (\d+) keys per combination/, 'no máximo $1 teclas por combinação'],
];
const translate = (message) => TRANSLATIONS.reduce((text, [from, to]) => text.replace(from, to), message);

async function request(path, options) {
  let response;
  try {
    response = await fetch(path, options);
  } catch {
    throw new Error('A página perdeu o servidor. Rode mx002 --configure de novo.');
  }
  const text = await response.text();
  if (!response.ok) throw Object.assign(new Error(text), { invalid: response.status === 422 });
  return text;
}

async function save(event) {
  event.preventDefault();
  const wrong = [...fields.keys()].map((key) => [key, problem(key)]).filter(([, message]) => message);
  wrong.forEach(([key, message]) => showError(key, message));
  if (wrong.length) {
    say(`Corrija ${wrong.length} ${wrong.length === 1 ? 'campo' : 'campos'} antes de salvar.`, true);
    reveal(...wrong[0]);
    return;
  }
  const button = $('#save');
  button.disabled = true;
  button.textContent = 'Salvando';
  const sent = values();
  let text = '';
  try {
    // Start from the file as it is now: it may have been edited by hand.
    text = merge(await request('config'), sent);
    const message = await request('config', { method: 'POST', body: text });
    saved = sent;
    changed();
    if (!pending()) say(message);
  } catch (error) {
    say(translate(error.message), true);
    const line = /^line (\d+): (.*)/s.exec(error.message);
    const key = line && LINE.exec(text.split('\n')[line[1] - 1])?.[1];
    if (error.invalid && fields.has(key)) reveal(key, translate(line[2]));
  }
  button.disabled = false;
  button.textContent = 'Salvar';
}

async function findScreens() {
  const text = await request('screens').catch(() => '');
  const status = $('#screens-status');
  screens = [...text.matchAll(/^(\S+) connected.*?(\d+)x(\d+)\+(\d+)\+(\d+)/gm)]
    .map(([, name, ...numbers]) => ({ name, ...Object.fromEntries(numbers.map((n, i) => ['whxy'[i], Number(n)])) }));
  if (!screens.length) {
    status.textContent = 'O xrandr não encontrou telas. Digite os tamanhos em "Medidas exatas".';
    return;
  }
  const width = Math.max(...screens.map((s) => s.x + s.w));
  const height = Math.max(...screens.map((s) => s.y + s.h));
  const choices = screens.map((s) => [`${s.name}, ${s.w} por ${s.h}`, `${s.w}x${s.h}+${s.x}+${s.y}`]);
  if (screens.length > 1) choices.unshift(['Todas as telas', `${width}x${height}+0+0`]);
  $('#screens').replaceChildren(...choices.map(([label, screen]) => {
    const button = make('button', { type: 'button', textContent: label, value: `${width}x${height} ${screen}` });
    button.addEventListener('click', () => {
      fields.get('desktop').set(`${width}x${height}`);
      fields.get('screen').set(screen);
      showError('screen', '');
      showError('desktop', '');
      changed();
    });
    return button;
  }));
  status.hidden = true;
  preview();
}

/* ---- installing and removing ---- */

async function showDriver(message) {
  const [installed, own] = (await request('driver')).split('\n');
  $('#install').textContent = !installed ? 'Instalar' : installed === own ? 'Reinstalar' : `Trocar pela versão ${own}`;
  $('#uninstall').hidden = !installed;
  $('#purge-choice').hidden = !installed;
  $('#driver-status').textContent = message
    ?? (installed ? `A versão ${installed} está instalada.` : 'O driver não está instalado neste computador.');
  $('#driver').hidden = false;
}

async function manage(action) {
  const status = $('#driver-status');
  const buttons = $$('#driver button');
  buttons.forEach((button) => { button.disabled = true; });
  status.classList.remove('error');
  status.textContent = 'Aguardando a autorização do sistema';
  try {
    await showDriver(await request(action, { method: 'POST' }));
    $('#purge').checked = false;
  } catch (error) {
    status.classList.add('error');
    status.textContent = `Erro: ${error.message}`;
  }
  buttons.forEach((button) => { button.disabled = false; });
}

/* ---- theme ---- */

function chooseTheme(name) {
  if (name) document.documentElement.dataset.theme = name;
  else document.documentElement.removeAttribute('data-theme');
  document.cookie = `mx002-theme=${name}; path=/; max-age=${name ? 34560000 : 0}; SameSite=Strict`;
  for (const button of $$('#themes button')) button.setAttribute('aria-pressed', String(button.value === name));
}

async function start() {
  chooseTheme(document.documentElement.dataset.theme ?? '');
  for (const button of $$('#themes button')) button.addEventListener('click', () => chooseTheme(button.value));
  // The server closes by itself once no page holds this connection.
  window.alive = new EventSource('alive');
  $('#install').addEventListener('click', () => manage('install'));
  $('#uninstall').addEventListener('click', () => {
    if (!$('#purge').checked) manage('uninstall');
    else if (confirm('Apagar o driver e todas as suas configurações?')) manage('purge');
  });
  showDriver().catch(() => {});
  try {
    const [names, base, text, path] = await Promise.all(['keys', 'defaults', 'config', 'path'].map((name) => request(name)));
    keyNames = new Set(names.trim().split('\n'));
    defaults = parse(base);
    saved = { ...defaults, ...parse(text) };
    $('#path').textContent = path;
  } catch (error) {
    $('#loading').textContent = `Não foi possível carregar as configurações. ${error.message}`;
    return;
  }
  build();
  fill(saved);
  $('#loading').hidden = true;
  $('#form').hidden = false;
  $('#form').addEventListener('submit', save);
  $('#discard').addEventListener('click', () => replaceAll(saved, 'Mudanças descartadas.'));
  $('#defaults').addEventListener('click', () => replaceAll(defaults, 'Padrões preenchidos. Salve para mantê-los.'));
  $('#undo').addEventListener('click', () => fill(undo));
  addEventListener('beforeunload', (event) => { if (pending()) event.preventDefault(); });
  findScreens();
}

start();
