import {showPiDialog} from "./pi-shell.js";
import { gamepad, keyboard, section, select, slider, title, toggle, transfer } from './settings.js';
import { themeControl } from './theme.js';
import init, { WebGame } from './engine.js';

const $ = id => document.getElementById(id);
const board = $('board');
const dialog = $('dialog');
const shell = themeControl($('theme'));
const directions = ['up', 'down', 'left', 'right'];
const actions = [...directions, 'undo', 'restart', 'rescue'];
const ruleFields = ['grid_size', 'target_tile', 'unlimited_undo', 'god_mode'];
const defaultPads = {
  deadzone: 0.55,
  bindings: {
    up: ['button:12', 'axis:1:-'], down: ['button:13', 'axis:1:+'],
    left: ['button:14', 'axis:0:-'], right: ['button:15', 'axis:0:+'],
    undo: ['button:1'], restart: ['button:9'], rescue: []
  }
};
const controlPattern = /^(button:\d{1,2}|axis:\d{1,2}:[+-])$/;
const arrows = { ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→' };
const number = new Intl.NumberFormat();
const format = value => number.format(value);
const compact = new Intl.NumberFormat(undefined, {notation:'compact', maximumFractionDigits:1});
const emptyRecords = { score: 0, tile: 0, moves: null, milliseconds: null };
let config, game, state, scope, keys;
let cells = [];
let records = {...emptyRecords};
let startedAt = null;
let reachedTarget = false;
let gesture;
let heldControls = new Set();
let writes = Promise.resolve();

function shape(value, fields, label) {
  if (!value || Array.isArray(value) || typeof value !== 'object'
      || Object.keys(value).length !== fields.length || !fields.every(key => Object.hasOwn(value, key))) {
    throw new Error(`${label} requires ${fields.join(', ')}.`);
  }
}

function keyName(key) {
  return key.length === 1 ? key.toLowerCase() : key;
}

function prepare(candidate) {
  if (candidate && !Array.isArray(candidate) && typeof candidate === 'object') {
    candidate.gamepad ??= structuredClone(defaultPads);
    if (candidate.touch && typeof candidate.touch === 'object' && !Array.isArray(candidate.touch)) {
      candidate.touch.pad ??= Object.fromEntries(directions.map(direction => [direction, direction]));
    }
  }
  shape(candidate, ['rules', 'keyboard', 'gamepad', 'touch', 'storage', 'appearance'], 'Configuration');
  shape(candidate.keyboard, actions, 'Keyboard');
  const keyBindings = new Map();
  for (const action of actions) {
    const binding = candidate.keyboard[action];
    if (!Array.isArray(binding) || binding.some(key => typeof key !== 'string' || !key || key.length > 32)) {
      throw new Error(`Keyboard binding "${action}" must be an array of key names.`);
    }
    for (const key of binding.map(keyName)) {
      if (keyBindings.has(key)) throw new Error(`Key "${key}" is assigned more than once.`);
      keyBindings.set(key, action);
    }
  }
  const {gamepad, touch, storage, appearance} = candidate;
  shape(gamepad, ['deadzone', 'bindings'], 'Gamepad');
  shape(gamepad.bindings, actions, 'Gamepad bindings');
  const controls = Object.values(gamepad.bindings).flat();
  if (!Number.isFinite(gamepad.deadzone) || gamepad.deadzone <= 0 || gamepad.deadzone >= 1
      || Object.values(gamepad.bindings).some(binding => !Array.isArray(binding))
      || controls.some(control => typeof control !== 'string' || !controlPattern.test(control))
      || new Set(controls).size !== controls.length) {
    throw new Error('Use unique gamepad inputs (button:0, axis:1:-) and a deadzone between 0 and 1.');
  }
  shape(touch, ['buttons', 'swipe_threshold', 'swipes', 'pad'], 'Touch');
  shape(touch.swipes, directions, 'Swipes');
  shape(touch.pad, directions, 'Touch pad');
  if (typeof touch.buttons !== 'boolean'
      || !Number.isInteger(touch.swipe_threshold) || touch.swipe_threshold < 8 || touch.swipe_threshold > 150
      || [...Object.values(touch.swipes), ...Object.values(touch.pad)].some(action => action !== null && !actions.includes(action))) {
    throw new Error('Use a swipe threshold of 8–150 pixels and a valid action or null per direction.');
  }
  shape(storage, ['mode', 'namespace'], 'Storage');
  if (!['server', 'browser', 'off'].includes(storage.mode)
      || typeof storage.namespace !== 'string' || !/^[a-zA-Z0-9_-]{1,48}$/.test(storage.namespace)) {
    throw new Error('Storage requires server, browser or off and a 1–48 character namespace.');
  }
  shape(appearance, ['theme', 'motion'], 'Appearance');
  if (!['dark', 'light', 'system'].includes(appearance.theme) || typeof appearance.motion !== 'boolean') {
    throw new Error('Appearance requires a dark, light or system theme and a boolean motion setting.');
  }
  return { next: new WebGame(JSON.stringify(candidate.rules)), keyBindings };
}

function merge(a, b) {
  const minimum = (x, y) => x === null ? y : y === null ? x : Math.min(x, y);
  return {
    score: Math.max(a.score, b.score),
    tile: Math.max(a.tile, b.tile),
    moves: minimum(a.moves, b.moves),
    milliseconds: minimum(a.milliseconds, b.milliseconds)
  };
}

function parseRecords(source) {
  shape(source, Object.keys(emptyRecords), 'Records');
  for (const [key, value] of Object.entries(source)) {
    if (value === null && ['moves', 'milliseconds'].includes(key)) continue;
    if (!Number.isSafeInteger(value) || value < 0) throw new Error('Invalid records.');
  }
  return source;
}

async function remoteRecords(id, stats) {
  const options = stats && {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify(stats),
    keepalive: true
  };
  const response = await fetch(`./records/${encodeURIComponent(id)}`, options);
  if (!response.ok) throw new Error(`Record storage returned ${response.status}.`);
  return parseRecords(await response.json());
}

function renderRecords() {
  $('best-score').textContent = format(records.score);
  $('best-tile').textContent = records.tile ? format(records.tile) : '–';
  $('best-moves').textContent = records.moves === null ? '–' : format(records.moves);
  $('best-time').textContent = records.milliseconds === null ? '–' : `${(records.milliseconds / 1000).toFixed(1)} s`;
}

function storageNotice() {
  $('storage-status').textContent = {
    server: 'Saved on this computer',
    browser: 'Saved in this browser',
    off: 'Session only'
  }[config.storage.mode];
}

function queueRecords(value) {
  const id = scope;
  const mode = config.storage.mode;
  if (mode === 'off') return;
  writes = writes.then(async () => {
    try {
      let saved;
      if (mode === 'browser') {
        const name = `2048.records.${id}`;
        const stored = localStorage.getItem(name);
        saved = stored ? parseRecords(JSON.parse(stored)) : emptyRecords;
        if (value) {
          saved = merge(saved, value);
          localStorage.setItem(name, JSON.stringify(saved));
        }
      } else {
        saved = await remoteRecords(id, value);
      }
      if (scope === id && config.storage.mode === mode) {
        records = merge(records, saved);
        renderRecords();
        storageNotice();
      }
    } catch {
      if (scope === id && config.storage.mode === mode) {
        $('storage-status').textContent = 'Storage unavailable. Records kept for this session.';
      }
    }
  });
}

function track() {
  const tile = Math.max(...state.board);
  const win = state.won && !reachedTarget;
  reachedTarget ||= win;
  const attempt = {
    score: state.score,
    tile,
    moves: win ? state.moves : null,
    milliseconds: win ? (startedAt === null ? 0 : Math.round(performance.now() - startedAt)) : null
  };
  const next = merge(records, attempt);
  if (Object.keys(next).some(key => next[key] !== records[key])) {
    records = next;
    renderRecords();
    queueRecords(attempt);
  }
}

function createBoard() {
  const size = config.rules.grid_size;
  board.style.setProperty('--n', size);
  board.dataset.dense = String(size >= 7);
  board.setAttribute('aria-rowcount', size);
  board.setAttribute('aria-colcount', size);
  cells = [];
  const rows = Array.from({length: size}, () => {
    const row = document.createElement('div');
    row.className = 'board-row';
    row.setAttribute('role', 'row');
    for (let x = 0; x < size; x++) {
      const tile = document.createElement('div');
      tile.className = 'tile';
      tile.setAttribute('role', 'cell');
      row.append(tile);
      cells.push(tile);
    }
    return row;
  });
  board.replaceChildren(...rows);
}

function render(previous, notice = '') {
  const target = config.rules.target_tile;
  const peak = Math.max(...state.board);
  $('objective').textContent = $('target').textContent = format(target);
  $('score').textContent = format(state.score);
  $('peak').textContent = format(peak);
  $('moves').textContent = `${format(state.moves)} ${state.moves === 1 ? 'move' : 'moves'}`;
  $('grid-size').textContent = `${config.rules.grid_size} × ${config.rules.grid_size} grid`;
  $('progress').value = peak ? Math.min(1, Math.log2(peak) / Math.log2(target)) : 0;
  $('undo').disabled = state.undo_count === 0;
  $('undo').hidden = !config.rules.unlimited_undo && !config.rules.god_mode;
  $('rescue').hidden = !config.rules.god_mode;
  $('rescue').disabled = state.board.filter(Boolean).length < 2;
  $('restart').disabled = false;
  $('status').textContent = notice || (state.stuck
    ? (config.rules.god_mode ? 'No moves left. Clear the smallest tile to continue.' : 'No moves left.')
    : state.won ? 'Target reached. Keep merging!' : '');
  cells.forEach((element, index) => {
    const value = state.board[index];
    const changed = previous && value !== previous.board[index];
    element.classList.toggle('changed', Boolean(value && changed && config.appearance.motion));
    if (element.dataset.value === String(value)) return;
    element.dataset.value = String(value);
    const label = value ? (config.rules.grid_size >= 7 && value >= 10000 ? compact.format(value) : String(value)) : '';
    element.textContent = label;
    element.setAttribute('aria-label', value ? format(value) : 'Empty');
    if (value) {
      element.dataset.tier = String(Math.min(value, 4096));
      element.style.setProperty('--shrink', Math.max(1, label.length * .29));
    } else {
      delete element.dataset.tier;
      element.style.removeProperty('--shrink');
    }
  });
}

function begin(next) {
  game?.free();
  game = next;
  state = JSON.parse(game.view());
  startedAt = null;
  reachedTarget = false;
  gesture = null;
  render(null);
  track();
}

function load(candidate) {
  const {next, keyBindings} = prepare(candidate);
  const {grid_size, target_tile, unlimited_undo, god_mode} = candidate.rules;
  const id = `${candidate.storage.namespace}-${grid_size}x${grid_size}-${target_tile}-${+unlimited_undo}${+god_mode}`;
  const sameRules = config && ruleFields.every(key => candidate.rules[key] === config.rules[key]);
  if (scope !== id || config?.storage.mode !== candidate.storage.mode) records = {...emptyRecords};
  scope = id;
  config = candidate;
  keys = keyBindings;
  if (!sameRules) createBoard();
  board.dataset.swipe = String(Object.values(config.touch.swipes).some(Boolean));
  $('direction-pad').hidden = !config.touch.buttons;
  for (const button of $('direction-pad').querySelectorAll('button')) {
    const action = config.touch.pad[button.dataset.direction];
    button.disabled = !action;
    button.setAttribute('aria-label', action ?? 'Unassigned');
    button.textContent = arrows[`Arrow${action?.[0].toUpperCase() ?? ''}${action?.slice(1) ?? ''}`] ?? action ?? '·';
  }
  $('bindings').textContent = actions.filter(action => config.keyboard[action].length > 0)
    .map(action => `${action[0].toUpperCase()}${action.slice(1)} ${config.keyboard[action].map(key => arrows[key] ?? key.toUpperCase()).join('/')}`)
    .join(' · ');
  renderRecords();
  storageNotice();
  queueRecords();
  if (sameRules) {
    next.free();
    render(null);
    track();
  } else begin(next);
}

function act(action) {
  if (!game || !action || dialog.open) return;
  if (action === 'restart') {
    begin(new WebGame(JSON.stringify(config.rules)));
    board.focus({preventScroll: true});
    return;
  }
  const previous = state;
  if (directions.includes(action)) {
    if (!game.play(JSON.stringify(action))) return;
    startedAt ??= performance.now();
  } else if (action === 'undo') {
    if (!game.undo()) return;
  } else if (action === 'rescue' && !game.clear_smallest()) {
    return;
  }
  state = JSON.parse(game.view());
  render(previous, action === 'undo' ? 'Move undone.' : action === 'rescue' ? 'Smallest tile cleared.' : '');
  track();
}

document.addEventListener('keydown', event => {
  if (!keys || dialog.open || event.altKey || event.ctrlKey || event.metaKey
      || (event.key === ' ' && event.target instanceof HTMLButtonElement)) return;
  const action = keys.get(`code:${event.code}`) ?? keys.get(keyName(event.key));
  if (!action) return;
  event.preventDefault();
  if (!event.repeat || directions.includes(action)) act(action);
});
function pollGamepads() {
  const pressed = new Set();
  if (config && navigator.getGamepads && document.hasFocus()) {
    const {bindings, deadzone} = config.gamepad;
    for (const pad of navigator.getGamepads()) {
      if (!pad?.connected) continue;
      for (const [action, controls] of Object.entries(bindings)) {
        for (const control of controls) {
          const [device, index, sign] = control.split(':');
          const active = device === 'button' ? pad.buttons[index]?.pressed
            : (pad.axes[index] ?? 0) * (sign === '-' ? -1 : 1) >= deadzone;
          if (!active) continue;
          const id = `${pad.index}/${control}`;
          pressed.add(id);
          if (!heldControls.has(id)) act(action);
        }
      }
    }
  }
  heldControls = pressed;
  requestAnimationFrame(pollGamepads);
}
window.addEventListener('gamepadconnected', () => {
  if (!gamepadPolling) {
    gamepadPolling = true;
    requestAnimationFrame(pollGamepads);
  }
});
let gamepadPolling = false;
if (navigator.getGamepads && Array.from(navigator.getGamepads()).some(Boolean)) {
  gamepadPolling = true;
  requestAnimationFrame(pollGamepads);
}

board.addEventListener('pointerdown', event => {
  if (board.dataset.swipe !== 'true' || !event.isPrimary || event.pointerType === 'mouse') return;
  gesture = {id:event.pointerId, x:event.clientX, y:event.clientY};
  board.setPointerCapture(event.pointerId);
});
board.addEventListener('pointerup', event => {
  if (gesture?.id !== event.pointerId) return;
  const x = event.clientX - gesture.x;
  const y = event.clientY - gesture.y;
  gesture = null;
  if (Math.max(Math.abs(x), Math.abs(y)) < config.touch.swipe_threshold) return;
  const direction = Math.abs(x) >= Math.abs(y) ? (x < 0 ? 'left' : 'right') : (y < 0 ? 'up' : 'down');
  act(config.touch.swipes[direction]);
});
board.addEventListener('lostpointercapture', event => { if (gesture?.id === event.pointerId) gesture = null; });
for (const button of $('direction-pad').querySelectorAll('button')) button.onclick = () => act(config?.touch.pad[button.dataset.direction]);
for (const action of ['undo', 'restart', 'rescue']) $(action).onclick = () => act(action);
let draft;
const report = message => { $('settings-status').textContent = message; };

function showSettings(candidate) {
  draft = candidate;
  const fields = $('settings-fields');
  const { rules, appearance, touch, storage } = draft;
  fields.replaceChildren();
  select(fields, 'Grid size', Array.from({length: 11}, (_, i) => [i + 2, `${i + 2} × ${i + 2}`]),
    rules.grid_size, value => { rules.grid_size = Number(value); });
  select(fields, 'Target tile', Array.from({length: 30}, (_, i) => [2 ** (i + 1), format(2 ** (i + 1))]),
    rules.target_tile, value => { rules.target_tile = Number(value); });
  toggle(fields, 'Unlimited undo', rules.unlimited_undo, value => { rules.unlimited_undo = value; });
  toggle(fields, 'God Mode', rules.god_mode, value => { rules.god_mode = value; });
  select(fields, 'Theme', [['system', 'System'], ['dark', 'Obsidienne'], ['light', 'Brume']],
    appearance.theme, value => { appearance.theme = value; });
  toggle(fields, 'Tile animations', appearance.motion, value => { appearance.motion = value; });
  keyboard(section(fields, 'Keyboard'), draft.keyboard, report);
  gamepad(section(fields, 'Gamepad'), draft.gamepad);
  const touchFields = section(fields, 'Touch');
  toggle(touchFields, 'Direction pad', touch.buttons, value => { touch.buttons = value; });
  slider(touchFields, 'Swipe distance (px)', touch.swipe_threshold, 8, 150, 1, value => { touch.swipe_threshold = value; });
  const choices = [['', 'Unassigned'], ...actions.map(action => [action, title(action)])];
  for (const direction of directions) {
    select(touchFields, `Swipe ${direction}`, choices, touch.swipes[direction] ?? '',
      value => { touch.swipes[direction] = value || null; });
    select(touchFields, `Pad ${direction}`, choices, touch.pad[direction] ?? '',
      value => { touch.pad[direction] = value || null; });
  }
  select(section(fields, 'Records'), 'Save records', [['server', 'On this computer'], ['browser', 'In this browser'], ['off', 'Session only']],
    storage.mode, value => { storage.mode = value; });
  report('');
}
$('settings').onclick = () => {
  if (!config) return;
  const candidate = structuredClone(config);
  candidate.appearance.theme = shell.get();
  showSettings(candidate);
  void showPiDialog(dialog, "shape:merge");
};
$('apply').onclick = () => {
  try {
    load(draft);
    shell.set(draft.appearance.theme);
    dialog.close();
    board.focus({preventScroll: true});
  } catch (error) { report(String(error.message ?? error)); }
};
transfer($('settings-transfer'), candidate => {
  if (!dialog.open) return;
  prepare(candidate).next.free();
  showSettings(candidate);
  report('Review imported settings and apply.');
}, () => draft, '2048-config.json', report);

try {
  const [, response] = await Promise.all([init(), fetch('./config.json')]);
  if (!response.ok) throw new Error('Could not load configuration.');
  const startup = await response.json();
  load(startup);
  if (shell.get() === 'system' && startup.appearance.theme !== 'system') shell.set(startup.appearance.theme);
} catch (error) {
  $('status').textContent = String(error.message ?? error);
}
