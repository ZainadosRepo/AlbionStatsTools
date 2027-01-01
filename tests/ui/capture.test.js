import assert from "node:assert/strict";
import test from "node:test";
import { captureStatus } from "../../ui/capture.js";

const WAITING = "En attente de connexion…";
const network = (datagramsSeen, telemetryEventsProcessed) => ({ datagramsSeen, telemetryEventsProcessed });
const capture = (mode, needsElevation = false) => ({ mode, needsElevation, detail: "détail", bindAddress: "192.168.1.20:5056" });

test("a stopped capture says how to start it", () => {
  const status = captureStatus(capture("standby", true), network(0, 0), WAITING);
  assert.equal(status.tone, "off");
  assert.ok(status.elevate);
  assert.match(status.advice, /Npcap/);
  assert.equal(captureStatus(capture("standby"), network(0, 0), WAITING).advice, "détail");
});

test("each step before the character is known has its own advice", () => {
  const titles = [network(0, 0), network(40, 0), network(40, 12)].map((n) => captureStatus(capture("npcap"), n, WAITING).title);
  assert.equal(new Set(titles).size, 3);
  assert.match(captureStatus(capture("rawSocket"), network(0, 0), WAITING).advice, /Npcap/);
});

test("nothing is left to do once the character is known", () => {
  assert.deepEqual(captureStatus(capture("npcap"), network(40, 12), "Ysolde"), { tone: "live", label: "Capture active" });
});

test("the address of the computer is never shown", () => {
  for (const mode of ["initializing", "standby", "rawSocket", "npcap"]) {
    assert.doesNotMatch(JSON.stringify(captureStatus(capture(mode, true), network(0, 0), WAITING)), /192\.168/);
  }
});
