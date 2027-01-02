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

async function serve(directory, extra = []) {
  const child = spawn('python3', ['scripts/serve-web.py', '--data-dir', directory, ...extra], {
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

const board = page => page.locator('#board .tile').evaluateAll(cells => cells.map(cell => Number(cell.dataset.tier)));
const text = (page, id) => page.locator(`#${id}`).innerText();
const wait = (page, id, exact) => page.waitForFunction(([id, exact]) =>
  document.getElementById(id).textContent === exact, [id, exact]);

async function capture(page, name) {
  if (proofDir) await page.screenshot({path: path.join(proofDir, `${name}.png`), fullPage:true, animations:'disabled'});
}

function legal(tiles, direction) {
  for (let line = 0; line < 4; line++) {
    const offsets = Array.from({length:4}, (_, i) => {
      if (direction === 'ArrowLeft') return line * 4 + i;
      if (direction === 'ArrowRight') return line * 4 + 3 - i;
      if (direction === 'ArrowUp') return i * 4 + line;
      return (3 - i) * 4 + line;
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

async function namePage(page, name) {
  await page.locator('#name-dialog').waitFor({state: 'visible'});
  await page.locator('#name-input').fill(name);
  await page.locator('#name-confirm').click();
  await page.waitForFunction(() => !document.getElementById('name-dialog').open);
}

async function main() {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), '2048-web-'));
  const browser = await chromium.launch(process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH
    ? {executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH}
    : {});
  const errors = [];
  try {
    const first = await serve(directory);
    const second = await serve(directory);
    assert.notEqual(first.url, second.url, 'Concurrent servers must get different ports.');
    const page = await browser.newPage({viewport:{width:1440,height:1000}});
    page.on('pageerror', error => errors.push(error.message));
    page.on('dialog', dialog => dialog.accept());
    await page.goto(first.url);
    await wait(page, 'moves', '0 moves');
    await page.locator('#board .tile').first().waitFor();
    assert.equal((await board(page)).filter(Boolean).length, 2);
    await capture(page, '2048-desktop-dark');
    const original = await board(page);
    const firstKey = keys.find(key => legal(original, key));
    await page.keyboard.press(firstKey);
    await wait(page, 'moves', '1 move');
    await page.keyboard.press('Backspace');
    assert.deepEqual(await board(page), original);
    await wait(page, 'moves', '0 moves');

    await page.keyboard.press('s');
    await page.locator('#name-dialog').waitFor({state: 'visible'});
    await page.locator('#name-cancel').click();
    await page.keyboard.press('p');
    await page.locator('#name-dialog').waitFor({state: 'visible'});
    await page.locator('#name-cancel').click();
    await page.keyboard.press('l');
    await page.locator('#leaderboard').waitFor();

    let previousMoves = 1;
    for (let i = 0; i < 60 && await text(page, 'score') === '0'; i++) {
      const tiles = await board(page);
      const key = keys.find(key => legal(tiles, key));
      assert.ok(key);
      await page.keyboard.press(key);
      await page.waitForFunction(prev => document.getElementById('moves').textContent !== prev, `${previousMoves} ${previousMoves === 1 ? 'move' : 'moves'}`);
      previousMoves += 1;
    }
    const score = Number((await text(page, 'score')).replaceAll(',', ''));
    assert.notEqual(score, 0);
    await page.waitForFunction(async expected => {
      const response = await fetch('/api/parties/active');
      if (!response.ok) return false;
      const rows = await response.json();
      return rows.some(row => row.status === 'in_progress' && row.score === expected);
    }, score);

    await page.getByRole('button', {name:'Save', exact:true}).click();
    const active = await page.evaluate(async () => (await (await fetch('/api/parties/active')).json())[0]);
    assert.equal(active.player_name, null);
    await stop(first.child, 'SIGINT');
    await page.goto(second.url);
    await page.waitForFunction(expected => {
      const moves = document.getElementById('moves').textContent;
      return moves === `${expected} ${expected === 1 ? 'move' : 'moves'}`;
    }, active.moves);
    const beforeTheme = await page.locator('html').getAttribute('data-theme');
    await page.locator('#theme').click();
    const afterTheme = beforeTheme === 'dark' ? 'light' : 'dark';
    await page.waitForFunction(expected => document.documentElement.dataset.theme === expected, afterTheme, {timeout: 5000});
    await capture(page, '2048-desktop-light');
    await page.evaluate(() => localStorage.removeItem('pi-ui-theme'));

    await page.getByRole('button', {name:'Resume', exact:true}).click();
    await namePage(page, 'Tester');
    await page.locator('#parties-dialog').waitFor({state: 'visible'});
    assert.equal(await page.locator('#parties-list .party-preview').count(), 0);
    await page.locator('#parties-close').click();

    await page.getByRole('button', {name:'Save', exact:true}).click();
    await page.waitForFunction(async () => {
      const rows = await (await fetch('/api/parties/active')).json();
      return rows.some(row => row.player_name === 'Tester');
    });
    await page.waitForTimeout(100);
    await page.getByRole('button', {name:'Resume', exact:true}).click();
    await namePage(page, 'Tester');
    await page.locator('#parties-dialog').waitFor({state: 'visible'});
    assert.equal(await page.locator('#parties-list .party-preview').count(), 1);
    await page.locator('#parties-list li').first().click();
    await page.waitForFunction(() => !document.getElementById('parties-dialog').open);
    await wait(page, 'moves', `${active.moves} ${active.moves === 1 ? 'move' : 'moves'}`);

    const mobile = await browser.newPage({...devices['Pixel 7'], defaultBrowserType:'chromium'});
    mobile.on('pageerror', error => errors.push(error.message));
    mobile.on('dialog', dialog => dialog.accept());
    await mobile.goto(second.url);
    await mobile.locator('#board .tile').first().waitFor();
    await mobile.getByRole('button', {name:'Undo', exact:true}).waitFor({state: 'visible'});
    await mobile.getByRole('button', {name:'New game', exact:true}).click();
    await mobile.locator('#board .tile').first().waitFor();
    const mobileBefore = await board(mobile);
    const move = keys.find(key => legal(mobileBefore, key));
    await mobile.getByRole('button', {name:`Move ${move.slice(5).toLowerCase()}`}).tap();
    await wait(mobile, 'moves', '1 move');
    await mobile.locator('#board').evaluate(element => element.scrollIntoView({block:'center'}));
    const box = await mobile.locator('#board').boundingBox();
    const cdp = await mobile.context().newCDPSession(mobile);
    const point = {x:Math.round(box.x + box.width / 3), y:Math.round(box.y + 45)};
    await cdp.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
    await cdp.send('Input.dispatchTouchEvent', {type:'touchMove', touchPoints:[{...point, x:point.x + 100}]});
    await cdp.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
    await mobile.waitForTimeout(200);
    assert.equal(await mobile.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
    await capture(mobile, '2048-mobile-dark');

    const port = new URL(second.url).port;
    await stop(second.child, 'SIGTERM');
    const restarted = await serve(directory, ['--port', port]);
    await page.goto(restarted.url);
    await page.waitForFunction(() => !document.getElementById('name-dialog').open);
    await stop(restarted.child, 'SIGTERM');
    assert.deepEqual(errors, []);
    console.log(`Chromium ${browser.version()}: auto-save, autoswitch, name-scoped resume with preview, undo, WASM, touch, themes and clean shutdown passed.`);
  } finally {
    await browser.close();
    for (const child of children) child.kill('SIGTERM');
    await fs.rm(directory, {recursive:true, force:true});
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
