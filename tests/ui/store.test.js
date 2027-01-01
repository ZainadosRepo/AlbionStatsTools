import assert from "node:assert/strict";
import test from "node:test";

// Each call waits until the test answers it.
const calls = [];
const invoke = (command) => new Promise((resolve, reject) => calls.push({ command, resolve, reject }));
globalThis.window = { __TAURI__: { core: { invoke } } };
const { change, refresh, ui } = await import("../../ui/store.js");

const state = (name) => ({ snapshot: { name } });
const shown = () => ui.state?.snapshot.name;
const answer = (command, value) => calls.splice(calls.findIndex((c) => c.command === command), 1)[0].resolve(value);

test("a state asked before a change is dropped when it arrives after it", async () => {
  const poll = refresh();
  const reset = change("reset_meter");
  answer("reset_meter", state("after"));
  await reset;
  assert.equal(shown(), "after");
  answer("get_state", state("before"));
  await poll;
  assert.equal(shown(), "after");
});

test("a state asked while a change runs is dropped too", async () => {
  const reset = change("reset_meter");
  const poll = refresh();
  answer("reset_meter", state("reset"));
  await reset;
  answer("get_state", state("too early"));
  await poll;
  assert.equal(shown(), "reset");
});

test("a command that returns no state asks for a new one", async () => {
  const deleted = change("delete_snapshot", { id: "1" });
  answer("delete_snapshot", true);
  await new Promise(setImmediate);
  answer("get_state", state("fresh"));
  assert.equal(await deleted, true);
  assert.equal(shown(), "fresh");
});

test("a failed command says why and changes nothing", async () => {
  const failed = change("reset_session");
  calls.pop().reject("verrou moteur indisponible");
  assert.equal(await failed, undefined);
  assert.equal(ui.error, "verrou moteur indisponible");
  assert.equal(shown(), "fresh");
});
