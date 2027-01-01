// What the window shows, and the calls to the app.

import { DEFAULT_SETTINGS, normalizeSettings } from "./settings.js";

const { invoke } = window.__TAURI__.core;

export const ui = {
  // The last reply of `get_state`; null until the app answers.
  state: null,
  settings: DEFAULT_SETTINGS,
  tab: "combat",
  // Saved fight and session on display, or "live".
  fight: "live",
  session: "live",
  section: "all",
  // Name of the player whose spells are on display.
  player: null,
  // Players unfolded in the session, as "session::name".
  unfolded: new Set(),
  dialog: null,
  toast: null,
  error: null,
  maximized: false,
  catalogLater: false,
  downloadingCatalog: false,
};

let draw = () => {};
let queued = false;

// Draws are grouped: several changes made in a row are shown once.
export function redraw() {
  if (queued) return;
  queued = true;
  queueMicrotask(() => {
    queued = false;
    draw();
  });
}

export function onDraw(render) {
  draw = render;
}

export function update(changes) {
  Object.assign(ui, changes);
  redraw();
}

// Resolves with undefined when the command fails: the error is then on screen.
export async function call(command, args) {
  try {
    return await invoke(command, args);
  } catch (error) {
    reportError(String(error));
    return undefined;
  }
}

export function reportError(message) {
  update({ error: message });
}

let toastTimer;

export function toast(message) {
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => update({ toast: null }), 3500);
  update({ toast: message });
}

// Commands run side by side: a state asked before a reset can arrive after it. Every change
// starts a new epoch, and a state from an older one is dropped.
let epoch = 0;

export async function refresh() {
  const asked = epoch;
  const state = await call("get_state");
  if (state && asked === epoch) update({ state });
}

// Runs a command that changes the state, then shows the new one.
export async function change(command, args) {
  const started = ++epoch;
  const result = await call(command, args);
  if (result === undefined) return undefined;
  const latest = started === epoch;
  epoch++;
  if (result?.snapshot && latest) update({ state: result });
  else await refresh();
  return result;
}

// Waits for each answer before the next wait, so the delay can change and calls never pile up.
export async function keepRefreshing() {
  await refresh();
  setTimeout(keepRefreshing, ui.settings.autoRefreshMs);
}

export function saveSettings(changes) {
  const settings = normalizeSettings({ ...ui.settings, ...changes });
  update({ settings });
  return call("save_settings", { settings });
}

export async function loadSettings() {
  const loaded = await call("load_settings");
  if (loaded?.settings) update({ settings: normalizeSettings(loaded.settings) });
  if (loaded?.warning) reportError(loaded.warning);
}

export async function copyText(text, done) {
  try {
    await navigator.clipboard.writeText(text);
    toast(done);
  } catch (error) {
    reportError(`Copie impossible : ${error.message ?? error}`);
  }
}
