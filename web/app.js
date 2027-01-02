import init, { WebGame } from "./engine.js";
import { themeControl } from "./theme.js";

const SIZE = 4;
const TARGET = 2048;

const el = (id) => document.getElementById(id);
const boardEl = el("board");
const statusEl = el("status");
const scoreEl = el("score");
const bestEl = el("best-score");
const peakEl = el("peak");
const progressEl = el("progress");
const movesEl = el("moves");
const leaderboardEl = el("leaderboard");
const storageEl = el("storage-status");
const restartBtn = el("restart");
const saveBtn = el("save");
const resumeBtn = el("resume");
const undoBtn = el("undo");
const partiesDialog = el("parties-dialog");
const partiesList = el("parties-list");
const nameDialog = el("name-dialog");
const nameHint = el("name-hint");
const nameInput = el("name-input");
const boardDialog = el("board-dialog");
const boardView = el("board-view");
const boardMeta = el("board-meta");

let wasm = null;
let game = null;
let leaderboard = [];
let pendingName = null;
let touchStart = null;
let stopped = false;
const currentPartyKey = "2048.currentPartyId";

function nowSeconds() {
  return performance.now() / 1000;
}

function parseBoard(value) {
  // The local Python server stores board_state as JSON text, while other
  // adapters may already decode it. Accept both forms so resume previews
  // always render the saved position instead of silently falling back empty.
  let parsed;
  try {
    parsed = typeof value === "string" ? JSON.parse(value) : value;
  } catch {
    parsed = null;
  }
  if (!Array.isArray(parsed) || parsed.length !== SIZE || parsed.some((row) => !Array.isArray(row) || row.length !== SIZE)) {
    return Array.from({ length: SIZE }, () => Array(SIZE).fill(0));
  }
  return parsed.map((row) => row.map((tile) => Number.isInteger(tile) && tile >= 0 ? tile : 0));
}

function state() {
  return JSON.parse(game.view());
}

function snapshot() {
  return JSON.parse(game.snapshot(nowSeconds()));
}

async function api(path, options) {
  const response = await fetch(path, options);
  if (!response.ok) {
    const error = new Error(`HTTP ${response.status}`);
    error.status = response.status;
    throw error;
  }
  return response.json();
}

function postParty(payload, update = false) {
  return api(update ? "/api/parties/update" : "/api/parties", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

let persisting = Promise.resolve();

function persist() {
  if (!game || !game.should_persist()) return Promise.resolve();
  persisting = persisting.then(doPersist, doPersist);
  return persisting;
}

async function doPersist() {
  try {
    const saved = await saveSnapshot(snapshot());
    storageEl.textContent = "Saved to the shared database.";
    return saved;
  } catch (error) {
    storageEl.textContent = `Save failed: ${error.message}`;
  }
}

async function saveSnapshot(payload) {
  const saved = payload.id
    ? await postParty(payload, true)
    : await postParty(payload);
  game.set_saved_identity(BigInt(saved.id), saved.played_at);
  localStorage.setItem(currentPartyKey, String(saved.id));
  return saved;
}

function renderBoard(target, board) {
  target.replaceChildren();
  board.forEach((row, y) => {
    const rowEl = document.createElement("div");
    rowEl.className = "board-row";
    row.forEach((value, x) => {
      const cell = document.createElement("div");
      cell.className = "tile";
      cell.dataset.tier = String(value);
      cell.dataset.x = String(x);
      cell.dataset.y = String(y);
      cell.textContent = value ? String(value) : "";
      rowEl.append(cell);
    });
    target.append(rowEl);
  });
}

function render() {
  if (!game) return;
  const current = state();
  renderBoard(boardEl, current.board);
  scoreEl.textContent = current.score.toLocaleString("en-US");
  peakEl.textContent = Math.max(...current.board.flat()).toLocaleString("en-US");
  movesEl.textContent = `${current.moves} ${current.moves === 1 ? "move" : "moves"}`;
  progressEl.value = Math.min(1, Math.max(...current.board.flat()) / TARGET);
  bestEl.textContent = (leaderboard[0]?.score ?? current.score).toLocaleString("en-US");
  undoBtn.disabled = !game.can_undo();
  saveBtn.disabled = false;
  restartBtn.disabled = false;
  if (stopped) {
    statusEl.textContent = snapshot().id ? "Game stopped. You can close this tab or start a new game." : "Game stopped without saving.";
  } else if (current.game_over) {
    statusEl.textContent = `Game over. Final score: ${current.score.toLocaleString("en-US")}.`;
  } else if (current.won) {
    statusEl.textContent = "You reached 2,048. Keep going.";
  } else {
    const name = snapshot().player_name;
    statusEl.textContent = name ? `Playing as ${name}.` : "Use arrows or WASD to play.";
  }
}

async function refreshLeaderboard() {
  try {
    leaderboard = await api("/api/leaderboard");
    bestEl.textContent = (leaderboard[0]?.score ?? 0).toLocaleString("en-US");
    leaderboardEl.replaceChildren();
    if (!leaderboard.length) {
      const li = document.createElement("li");
      li.textContent = "No finished parties yet.";
      leaderboardEl.append(li);
      return;
    }
    leaderboard.forEach((party, index) => {
      const li = document.createElement("li");
      li.textContent = `${index + 1}. ${party.player_name || "Anonyme"} - ${party.score.toLocaleString("en-US")} pts (max ${party.max_tile}, ${party.played_at.slice(0, 10)})`;
      li.addEventListener("click", () => showPartyBoard(party));
      leaderboardEl.append(li);
    });
  } catch (error) {
    storageEl.textContent = `Leaderboard unavailable: ${error.message}`;
  }
}

function showPartyBoard(party) {
  renderBoard(boardView, parseBoard(party.board_state));
  boardMeta.textContent = `${party.player_name || "Anonyme"} - ${party.score.toLocaleString("en-US")} pts - max tile ${party.max_tile} - ${party.played_at}`;
  boardDialog.showModal();
}

function askName({ optional, confirm }) {
  nameHint.textContent = optional
    ? "New record! Enter your name (optional), or leave empty to stay anonymous."
    : "Enter your name to save and resume your games.";
  nameInput.value = game ? (snapshot().player_name || "") : "";
  pendingName = confirm;
  nameDialog.showModal();
  nameInput.focus();
}

function closeName(accepted) {
  const value = nameInput.value.trim().slice(0, 24);
  nameDialog.close();
  const confirm = pendingName;
  pendingName = null;
  if (accepted && confirm) {
    const name = value || (nameHint.textContent.includes("optional") ? null : "Anonyme");
    confirm(name);
  }
}

async function startNewGame() {
  await persisting;
  stopped = false;
  game = new WebGame(nowSeconds());
  localStorage.removeItem(currentPartyKey);
  render();
}

async function loadParty(party) {
  await persisting;
  stopped = false;
  game = WebGame.from_party(JSON.stringify(party), nowSeconds());
  localStorage.setItem(currentPartyKey, String(party.id));
  render();
  if (state().game_over && game.needs_name()) promptForFinishedName();
}

function promptForFinishedName() {
  askName({
    optional: false,
    confirm: async (name) => {
      game.set_name(name || "");
      await persist();
      await refreshLeaderboard();
      render();
    },
  });
}

async function showParties() {
  try {
    const parties = await api("/api/parties/resumable");
    partiesList.replaceChildren();
    if (!parties.length) {
      const li = document.createElement("li");
      li.textContent = "No saved parties yet.";
      partiesList.append(li);
    }
    parties.forEach((party) => {
      const li = document.createElement("li");
      li.textContent = `${party.player_name || "Anonyme"} - ${party.score.toLocaleString("en-US")} pts (max ${party.max_tile}, ${party.played_at.slice(0, 10)})`;
      li.addEventListener("click", async () => {
        partiesDialog.close();
        await loadParty(party);
      });
      partiesList.append(li);
      const preview = document.createElement("div");
      preview.className = "board party-preview";
      renderBoard(preview, parseBoard(party.board_state));
      li.append(preview);
    });
    partiesDialog.showModal();
  } catch (error) {
    storageEl.textContent = `Saved parties unavailable: ${error.message}`;
  }
}

async function move(direction) {
  if (!game || stopped || state().game_over) return;
  if (!game.play(`"${direction}"`, nowSeconds())) return;
  const current = state();
  if (current.game_over) {
    await persist();
    if (game.needs_name()) {
      promptForFinishedName();
    }
  } else {
    await persist();
  }
  render();
  if (current.game_over) await refreshLeaderboard();
}

function undo() {
  if (!game || !game.can_undo()) return;
  stopped = false;
  if (!game.undo(nowSeconds())) return;
  persist();
  render();
}

async function saveAction() {
  if (!game) return;
  if (game.needs_name()) {
    askName({
      optional: false,
      confirm: async (name) => {
        game.set_name(name || "");
        game.request_save();
        await persist();
        render();
      },
    });
    return;
  }
  game.request_save();
  await persist();
}

function resumeAction() {
  showParties();
}

async function scoreAction() {
  await refreshLeaderboard();
  leaderboardEl.scrollIntoView({ behavior: "smooth", block: "nearest" });
}

async function restartAction() {
  if (game && snapshot().id) await persist();
  await startNewGame();
}

async function quitAction() {
  if (!game) return;
  await persist();
  stopped = true;
  render();
}

function setupInput() {
  el("direction-pad").addEventListener("click", (event) => {
    const button = event.target.closest("[data-direction]");
    if (button) move(button.dataset.direction);
  });
  undoBtn.addEventListener("click", undo);
  restartBtn.addEventListener("click", restartAction);
  saveBtn.addEventListener("click", saveAction);
  resumeBtn.addEventListener("click", resumeAction);
  el("parties-close").addEventListener("click", () => partiesDialog.close());
  el("board-close").addEventListener("click", () => boardDialog.close());
  el("name-confirm").addEventListener("click", () => closeName(true));
  el("name-cancel").addEventListener("click", () => closeName(false));

  window.addEventListener("keydown", (event) => {
    if (nameDialog.open || boardDialog.open || partiesDialog.open) return;
    const keys = {
      ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
    };
    if (keys[event.key]) {
      event.preventDefault();
      move(keys[event.key]);
    } else if (event.key === "Backspace") {
      event.preventDefault();
      undo();
    } else {
      const command = event.key.toLowerCase();
      if (command === "w") {
        event.preventDefault();
        move("up");
      } else if (command === "a") {
        event.preventDefault();
        move("left");
      } else if (command === "d") {
        event.preventDefault();
        move("right");
      } else if (command === "s") {
        event.preventDefault();
        saveAction();
      } else if (command === "p") {
        event.preventDefault();
        resumeAction();
      } else if (command === "l" || command === "c" || command === "b") {
        event.preventDefault();
        scoreAction();
      } else if (command === "r") {
        event.preventDefault();
        restartAction();
      } else if (command === "q") {
        event.preventDefault();
        quitAction();
      }
    }
  });

  boardEl.addEventListener("touchstart", (event) => {
    const touch = event.changedTouches[0];
    touchStart = { x: touch.clientX, y: touch.clientY };
  }, { passive: true });
  boardEl.addEventListener("touchend", (event) => {
    if (!touchStart) return;
    const touch = event.changedTouches[0];
    const dx = touch.clientX - touchStart.x;
    const dy = touch.clientY - touchStart.y;
    touchStart = null;
    if (Math.max(Math.abs(dx), Math.abs(dy)) < 30) return;
    move(Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? "right" : "left") : (dy > 0 ? "down" : "up"));
  }, { passive: true });
}

async function main() {
  await init();
  themeControl(el("theme"));
  setupInput();
  await refreshLeaderboard();
  const id = Number(localStorage.getItem(currentPartyKey));
  if (Number.isSafeInteger(id) && id > 0) {
    try {
      const party = await api(`/api/parties/${id}`);
      await loadParty(party);
      return;
    } catch (error) {
      if (error.status === 404) {
        localStorage.removeItem(currentPartyKey);
        await startNewGame();
        return;
      }
      storageEl.textContent = `Unable to restore the current game: ${error.message}`;
      return;
    }
  }
  await startNewGame();
}

main().catch((error) => {
  statusEl.textContent = `Failed to start: ${error.message}`;
});
