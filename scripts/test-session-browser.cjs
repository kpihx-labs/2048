/* Browser session regression with a temporary database and Chrome profile. */
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const { once } = require('node:events');
const { setTimeout: delay } = require('node:timers/promises');

(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), '2048-session-'));
  const server = spawn('python3', ['scripts/serve-web.py', '--data-dir', tmp]);
  let chrome;
  try {
    const [chunk] = await once(server.stdout, 'data');
    const base = chunk.toString().trim();
    assert.match(base, /^http:\/\/127\.0\.0\.1:/);
    const profile = path.join(tmp, 'chrome');
    chrome = spawn('/usr/bin/google-chrome', ['--headless=new', '--no-sandbox', '--disable-gpu',
      '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });
    const portFile = path.join(profile, 'DevToolsActivePort');
    for (let i = 0; i < 200 && !fs.existsSync(portFile); i++) await delay(50);
    const port = fs.readFileSync(portFile, 'utf8').split('\n')[0];
    const target = await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(base)}`, {method:'PUT'}).then(r => r.json());
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await once(socket, 'open');
    let sequence = 0;
    const pending = new Map();
    socket.addEventListener('message', event => {
      const message = JSON.parse(event.data);
      if (message.id && pending.has(message.id)) {
        const {resolve, reject} = pending.get(message.id);
        pending.delete(message.id);
        message.error ? reject(new Error(message.error.message)) : resolve(message.result);
      }
    });
    const call = (method, params = {}) => new Promise((resolve, reject) => {
      const id = ++sequence;
      pending.set(id, {resolve, reject});
      socket.send(JSON.stringify({id, method, params}));
    });
    const evaluate = async expression => {
      const result = await call('Runtime.evaluate', {expression, awaitPromise:true, returnByValue:true});
      if (result.exceptionDetails) throw new Error(result.exceptionDetails.text);
      return result.result.value;
    };
    const wait = async expression => {
      for (let i = 0; i < 150; i++) {
        if (await evaluate(expression)) return;
        await delay(100);
      }
      throw new Error(`Timed out: ${expression}`);
    };
    await wait('document.querySelectorAll("#board .tile").length === 16');
    const getParty = () => evaluate('fetch("/api/parties/" + localStorage.getItem("2048.currentPartyId")).then(r => r.json())');
    assert.deepEqual(await evaluate('fetch("/api/parties/resumable").then(r=>r.json())'), []);
    for (const key of ['ArrowLeft', 'ArrowDown', 'ArrowRight', 'ArrowUp']) {
      await evaluate(`window.dispatchEvent(new KeyboardEvent("keydown", {key:"${key}"}))`);
      await delay(100);
    }
    assert.deepEqual(await evaluate('fetch("/api/parties/resumable").then(r=>r.json())'), []);
    assert.equal(await evaluate('localStorage.getItem("2048.currentPartyId")'), null);
    await evaluate('window.dispatchEvent(new KeyboardEvent("keydown", {key:"q"}))');
    await wait('document.querySelector("#status").textContent.includes("without saving")');
    assert.deepEqual(await evaluate('fetch("/api/parties/resumable").then(r=>r.json())'), []);
    await evaluate('document.querySelector("#restart").click()');
    for (const key of ['ArrowLeft', 'ArrowDown', 'ArrowRight', 'ArrowUp']) {
      await evaluate(`window.dispatchEvent(new KeyboardEvent("keydown", {key:"${key}"}))`);
      await delay(100);
    }
    await evaluate('document.querySelector("#save").click()');
    await wait('document.querySelector("#name-dialog").open');
    await evaluate('document.querySelector("#name-input").value="Alice"; document.querySelector("#name-confirm").click()');
    await wait('document.querySelector("#status").textContent.includes("Alice") && localStorage.getItem("2048.currentPartyId")');
    let party = await getParty();
    assert.ok(party.history.length >= 2);
    const original = party.id;
    const savedBoard = party.board_state;
    await evaluate('document.querySelector("#restart").click()');
    await wait(`Number(localStorage.getItem("2048.currentPartyId")) !== ${original}`);
    assert.equal(await evaluate('localStorage.getItem("2048.currentPartyId")'), null);
    await evaluate('document.querySelector("#resume").click()');
    await wait('document.querySelector("#parties-dialog").open && document.querySelector("#parties-list li .party-preview")');
    await evaluate('document.querySelector("#parties-list li").click()');
    await wait(`Number(localStorage.getItem("2048.currentPartyId")) === ${original}`);
    assert.equal((await getParty()).board_state, savedBoard);
    assert.deepEqual(await evaluate('[...document.querySelectorAll("#board .tile")].map(e => Number(e.textContent || 0))'), JSON.parse(savedBoard).flat());
    await evaluate('location.reload()');
    await wait('document.querySelectorAll("#board .tile").length === 16 && !document.querySelector("#undo").disabled');
    const beforeUndo = await getParty();
    await evaluate('document.querySelector("#undo").click()');
    await wait(`fetch('/api/parties/${original}').then(r=>r.json()).then(p=>p.moves < ${beforeUndo.moves})`);
    await evaluate('document.querySelector("#undo").click()');
    await wait(`fetch('/api/parties/${original}').then(r=>r.json()).then(p=>p.moves <= ${beforeUndo.moves - 2})`);
    party = await getParty();
    assert.equal(party.history.length, beforeUndo.history.length - 2);
    const fixture = {player_name:null, status:'in_progress', score:0, max_tile:256, moves:1,
      duration_seconds:0, save_requested:true, board_state:[[2,2,8,16],[8,16,32,64],[16,32,64,128],[32,64,128,256]]};
    const seeded = await fetch(base + 'api/parties', {method:'POST', headers:{'Content-Type':'application/json', Origin:base.slice(0,-1)}, body:JSON.stringify(fixture)}).then(r=>r.json());
    await evaluate(`localStorage.setItem("2048.currentPartyId", "${seeded.id}"); location.reload()`);
    await wait('document.querySelectorAll("#board .tile").length === 16 && document.querySelector("#score").textContent === "0"');
    await evaluate('window.dispatchEvent(new KeyboardEvent("keydown", {key:"ArrowLeft"}))');
    await wait('document.querySelector("#name-dialog").open');
    await evaluate('document.querySelector("#name-input").value="Bob"; document.querySelector("#name-confirm").click()');
    await wait('document.querySelector("#leaderboard").textContent.includes("Bob")');
    party = await getParty();
    assert.equal(party.status, 'finished');
    assert.equal(party.player_name, 'Bob');
    await evaluate('location.reload()');
    await wait('document.querySelectorAll("#board .tile").length === 16 && !document.querySelector("#undo").disabled');
    await evaluate('document.querySelector("#undo").click()');
    await wait(`fetch('/api/parties/${seeded.id}').then(r=>r.json()).then(p=>p.status === 'in_progress')`);
    socket.close();
    console.log('browser unsaved, manual save, resume, multi-undo, reload and game-over scenarios passed');
  } finally {
    if (chrome) { chrome.kill('SIGTERM'); await once(chrome, 'exit').catch(() => {}); }
    server.kill('SIGTERM');
    await once(server, 'exit').catch(() => {});
    fs.rmSync(tmp, {recursive:true, force:true});
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
