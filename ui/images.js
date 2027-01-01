// Pictures of items and spells, served by the publisher of the game.

import { html, useState } from "./vendor/preact.js";
import { Icon, classes } from "./controls.js";
import { buildAlbionItemIconCandidates, buildAlbionSpellIconCandidates } from "./meter.js";

const ARMOR = /_(HEAD|ARMOR|SHOES)_|_CAPE/;
const CONSUMABLE = /_(POTION|MEAL)_/;
const RESOURCE = /_(WOOD|ORE|FIBER|HIDE|ROCK|PLANKS|METALBAR|CLOTH|LEATHER|STONEBLOCK|ARTEFACT|FISH|RUNE|SOUL|RELIC)/;

const SLOT_GLYPHS = {
  head: "slot-armor",
  chest: "slot-armor",
  shoes: "slot-armor",
  cape: "slot-armor",
  mount: "slot-mount",
  bag: "slot-bag",
  potion: "slot-potion",
  food: "slot-potion",
  resource: "slot-resource",
  material: "slot-resource",
};

function itemGlyph(id, slot) {
  if (id === "SILVER") return "slot-silver";
  if (SLOT_GLYPHS[slot]) return SLOT_GLYPHS[slot];
  if (ARMOR.test(id)) return "slot-armor";
  if (id.includes("_BAG")) return "slot-bag";
  if (CONSUMABLE.test(id)) return "slot-potion";
  if (RESOURCE.test(id)) return "slot-resource";
  return "slot-weapon";
}

const loaded = new Set();
const failed = new Set();

// Shows the glyph until a picture arrives, and tries the next address when one has none.
function GameImage({ urls, glyph, kind }) {
  const [, redraw] = useState(0);
  const url = urls.find((u) => !failed.has(u));
  const settle = (set) => () => {
    set.add(url);
    redraw((n) => n + 1);
  };
  const ready = url && loaded.has(url);
  return html`
    <span class=${classes("thumb", kind, ready && "ready")} aria-hidden="true">
      ${!ready && html`<${Icon} name=${glyph} />`}
      ${url && html`<img key=${url} src=${url} alt="" decoding="async" onLoad=${settle(loaded)} onError=${settle(failed)} />`}
    </span>`;
}

export function ItemImage({ id, slot, kind }) {
  const clean = String(id ?? "").trim();
  return html`<${GameImage} urls=${buildAlbionItemIconCandidates(clean, 128)} glyph=${itemGlyph(clean.toUpperCase(), slot)} kind=${kind} />`;
}

const SPELL_GLYPHS = { attack: "spell-attack", heal: "spell-heal", buff: "spell-buff" };

export function SpellImage({ spell }) {
  const category = spell.uniqueName === "AUTO_ATTACK" ? "attack" : String(spell.category || "damage").toLowerCase();
  return html`<${GameImage} urls=${buildAlbionSpellIconCandidates(spell, 64)} glyph=${SPELL_GLYPHS[category] ?? "spell-damage"} kind="spell-${category}" />`;
}
