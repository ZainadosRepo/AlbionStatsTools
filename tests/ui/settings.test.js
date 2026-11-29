import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../ui/settings.js";

test("normalizeSettings returns defaults on null or invalid root", () => {
  assert.deepEqual(normalizeSettings(null), DEFAULT_SETTINGS);
  assert.deepEqual(normalizeSettings([1, 2, 3]), DEFAULT_SETTINGS);
});

test("normalizeSettings clamps autoRefreshMs, migrates compactMode, and strips legacy overlay keys", () => {
  const normalized = normalizeSettings({
    region: "west",
    meterMode: "hps",
    copyStyle: "full",
    alwaysOnTop: 1,
    compactOverlay: true,
    overlayOpacity: 15,
    autoRefreshMs: 120,
    selectedCities: ["Caerleon", "Atlantis", "Caerleon", "Brecilien"],
    trackedItems: [" t8_bag ", "T8_BAG", "invalid item!", "T6_ORE_LEVEL1@1"],
  });

  assert.equal(normalized.region, "west");
  assert.equal(normalized.meterMode, "hps");
  assert.equal(normalized.copyStyle, "full");
  assert.equal(normalized.compactMode, true);
  assert.equal("alwaysOnTop" in normalized, false);
  assert.equal("overlayOpacity" in normalized, false);
  assert.equal("compactOverlay" in normalized, false);
  assert.equal(normalized.autoRefreshMs, 500);
  assert.deepEqual(normalized.selectedCities, ["Caerleon", "Brecilien"]);
  assert.deepEqual(normalized.trackedItems, ["T8_BAG", "T6_ORE_LEVEL1@1"]);

  const explicitCompact = normalizeSettings({ compactMode: false, compactOverlay: true, trackedItems: [] });
  assert.equal(explicitCompact.compactMode, false);
  assert.deepEqual(explicitCompact.trackedItems, DEFAULT_SETTINGS.trackedItems);
});

test("normalizeSettings keeps every tracked item the player added", () => {
  const trackedItems = ["T8_BAG_INSIGHT", "T8_2H_BOW_AVALON@2"];
  assert.deepEqual(normalizeSettings({ trackedItems }).trackedItems, trackedItems);
});
