/* Run make web first. Requires Playwright and its Chromium build. */
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const readline = require('node:readline');
const {chromium, devices} = require(process.env.PLAYWRIGHT_MODULE || 'playwright');

const root = path.join(__dirname, '..');
const proofDir = process.env.PROOF_DIR;
const children = new Set();

async function serve(data, extra = []) {
  const child = spawn('python3', ['scripts/serve-web.py', '--data-dir', data, ...extra], {
    cwd: root, stdio: ['ignore', 'pipe', 'pipe']
  });
  const reader = readline.createInterface({input: child.stdout});
  let errors = '';
  child.stderr.on('data', chunk => { errors += chunk; });
  children.add(child);
  const [url] = await Promise.race([
    once(reader, 'line'),
    once(child, 'exit').then(([code]) => { throw new Error(`Server exited (${code}): ${errors}`); })
  ]);
  assert.match(url, /^http:\/\/127\.0\.0\.1:\d+\/$/);
  return {child, url};
}

async function stop(child, signal) {
  const ended = once(child, 'exit');
  child.kill(signal);
  const [code] = await ended;
  assert.equal(code, 0, `Server must exit cleanly on ${signal}.`);
  children.delete(child);
}

const board = page => page.locator('.tile').evaluateAll(cells => cells.map(cell => Number(cell.dataset.value)));
const text = (page, id) => page.locator(`#${id}`).innerText();
const wait = (page, id, exact) => page.waitForFunction(([id, exact]) =>
  document.getElementById(id).textContent === exact, [id, exact]);

async function capture(page, name) {
  if (proofDir) await page.screenshot({path: path.join(proofDir, `${name}.png`), fullPage:true, animations:'disabled'});
}

async function edit(page, modify) {
  await page.getByRole('button', {name:'Settings', exact:true}).click();
  const json = page.getByLabel('Configuration JSON');
  const current = JSON.parse(await json.inputValue());
  modify(current);
  await json.fill(JSON.stringify(current, null, 2));
  await page.getByRole('button', {name:'Apply & start game'}).click();
  return current;
}

// A changed board is sufficient to choose a legal slide and avoids assuming
// where the randomly placed starting tiles are.
function legal(tiles, size, direction) {
  for (let line = 0; line < size; line++) {
    const offsets = Array.from({length:size}, (_, i) => {
      if (direction === 'ArrowLeft') return line * size + i;
      if (direction === 'ArrowRight') return line * size + size - 1 - i;
      if (direction === 'ArrowUp') return i * size + line;
      return (size - 1 - i) * size + line;
    });
    let empty = false;
    let previous = 0;
    for (const index of offsets) {
      const tile = tiles[index];
      if (!tile) empty = true;
      else {
        if (empty || tile === previous) return true;
        previous = tile;
      }
    }
  }
  return false;
}
const keys = ['ArrowLeft', 'ArrowUp', 'ArrowRight', 'ArrowDown'];

async function main() {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), '2048-web-'));
  if (proofDir) await fs.mkdir(proofDir, {recursive:true});
  const browser = await chromium.launch();
  const errors = [];
  try {
    const first = await serve(directory);
    const second = await serve(directory);
    assert.notEqual(first.url, second.url, 'Concurrent servers must get different ports.');
    const page = await browser.newPage({viewport:{width:1440,height:1000}});
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(first.url);
    await wait(page, 'moves', '0 moves');
    await page.locator('.tile').first().waitFor();
    assert.equal((await board(page)).filter(Boolean).length, 2);
    await capture(page, '2048-desktop-dark');
    const original = await board(page);
    const firstKey = keys.find(key => legal(original, 4, key));
    await page.keyboard.press(firstKey);
    await wait(page, 'moves', '1 move');
    await page.keyboard.press('u');
    assert.deepEqual(await board(page), original);
    await wait(page, 'moves', '0 moves');

    for (let i = 0; i < 16 && await text(page, 'score') === '0'; i++) {
      const tiles = await board(page);
      const key = keys.find(key => legal(tiles, 4, key));
      assert.ok(key);
      await page.keyboard.press(key);
    }
    const best = await text(page, 'best-score');
    assert.notEqual(best, '0');
    await page.waitForFunction(async bestScore => {
      const response = await fetch('./records/2048-4x4-2048-10');
      return response.ok && (await response.json()).score === Number(bestScore.replaceAll(',', ''));
    }, best);

    await stop(first.child, 'SIGINT');
    await page.goto(second.url);
    await wait(page, 'best-score', best);
    await wait(page, 'moves', '0 moves');
    await page.getByRole('button', {name:'Switch color theme'}).click();
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
    await capture(page, '2048-desktop-light');

    await edit(page, c => { c.rules.grid_size = 99; });
    await wait(page, 'settings-status', 'Grid size must be from 2 to 12.');
    assert.equal(await page.locator('.tile').count(), 16);
    await capture(page, '2048-settings-validation');
    await page.getByRole('button', {name:'Close settings'}).click();
    const settings = await edit(page, c => {
      c.rules = {grid_size:5, target_tile:8, unlimited_undo:false, god_mode:true};
      c.keyboard.left = ['j'];
      c.storage = {mode:'browser', namespace:'proof'};
      c.touch.swipes.right = 'undo';
    });
    await wait(page, 'grid-size', '5 × 5 grid');
    await wait(page, 'target', '8');
    assert.equal(await page.locator('.tile').count(), 25);
    await page.keyboard.press('ArrowLeft');
    await wait(page, 'moves', '0 moves');
    for (let i = 0; !legal(await board(page), 5, 'ArrowLeft') && i < 10; i++) {
      await page.getByRole('button', {name:'New game'}).click();
    }
    const before = await board(page);
    assert.ok(legal(before, 5, 'ArrowLeft'));
    await page.keyboard.press('j');
    await wait(page, 'moves', '1 move');
    const after = await board(page);
    await page.getByRole('button', {name:'Clear smallest tile'}).click();
    assert.equal((await board(page)).filter(Boolean).length, after.filter(Boolean).length - 1);
    await page.keyboard.press('u');
    assert.deepEqual(await board(page), after);
    await page.keyboard.press('u');
    assert.deepEqual(await board(page), before);
    assert.notEqual(await page.evaluate(() => localStorage.getItem('2048.records.proof-5x5-8-01')), null);

    const mobile = await browser.newPage({...devices['Pixel 7'], defaultBrowserType:'chromium'});
    mobile.on('pageerror', error => errors.push(error.message));
    const mobileConfig = {...settings, storage:{mode:'off', namespace:'touch'}, appearance:{theme:'dark', motion:false}};
    await mobile.route('**/config.json', route => route.fulfill({json:mobileConfig}));
    await mobile.goto(second.url);
    await mobile.locator('.tile').first().waitFor();
    const mobileBefore = await board(mobile);
    const move = keys.find(key => legal(mobileBefore, 5, key));
    await mobile.getByRole('button', {name:`Move ${move.slice(5).toLowerCase()}`}).tap();
    await wait(mobile, 'moves', '1 move');
    await mobile.locator('#board').evaluate(element => element.scrollIntoView({block:'center'}));
    const box = await mobile.locator('#board').boundingBox();
    const cdp = await mobile.context().newCDPSession(mobile);
    const point = {x:Math.round(box.x + box.width / 3), y:Math.round(box.y + 45)};
    await cdp.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
    await cdp.send('Input.dispatchTouchEvent', {type:'touchMove', touchPoints:[{...point, x:point.x + 100}]});
    await cdp.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
    await wait(mobile, 'moves', '0 moves');
    assert.deepEqual(await board(mobile), mobileBefore);
    await wait(mobile, 'storage-status', 'Session only');
    assert.equal(await mobile.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
    await capture(mobile, '2048-mobile-dark');

    await edit(mobile, c => { c.rules.target_tile = 2; });
    await wait(mobile, 'status', 'Target reached. Keep merging!');
    await wait(mobile, 'best-moves', '0');
    await wait(mobile, 'best-time', '0.0 s');

    const port = new URL(second.url).port;
    await stop(second.child, 'SIGTERM');
    const startupConfig = path.join(directory, 'configuration.json');
    const defaults = JSON.parse(await fs.readFile(path.join(root, 'web/config.json'), 'utf8'));
    defaults.appearance.theme = 'light';
    await fs.writeFile(startupConfig, JSON.stringify(defaults));
    const restarted = await serve(directory, ['--port', port, '--config', startupConfig]);
    await page.goto(restarted.url);
    await wait(page, 'best-score', best);
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
    await stop(restarted.child, 'SIGTERM');
    assert.deepEqual(errors, []);
    console.log(`Chromium ${browser.version()}: WASM moves, remaps, undo, god mode, touch, themes, config, persistent records, ports and clean signal shutdown passed.`);
  } finally {
    await browser.close();
    for (const child of children) child.kill('SIGTERM');
    await fs.rm(directory, {recursive:true, force:true});
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
