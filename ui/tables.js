// Tables shown both in a tab and in the details of a session.

import { html } from "./vendor/preact.js";
import { Live, Table } from "./controls.js";
import { ItemImage, SpellImage } from "./images.js";
import { formatDuration, formatExactInt, formatNumber, formatPercent, getCityBadgeInfo } from "./meter.js";

export const silver = (value) => `${formatExactInt(value)} silver`;

export const tierLabel = (tier, enchantment = 0) => `T${tier}${enchantment > 0 ? `.${enchantment}` : ""}`;

export function ItemName({ id, name, slot, note }) {
  return html`
    <span class="item" title=${id}>
      <${ItemImage} id=${id} slot=${slot} />
      <span class="item-text"><strong>${name}</strong>${note && html`<span class="muted">${note}</span>`}</span>
    </span>`;
}

export function City({ name }) {
  const city = getCityBadgeInfo(name);
  return city ? html`<span class="city city-${city.key}"><span class="dot"></span>${city.label}</span>` : "—";
}

const SPELL_COLUMNS = [
  { title: "Sort", cell: (s) => html`<span class="item" title=${s.uniqueName}><${SpellImage} spell=${s} /><strong>${s.nameFr}</strong></span>` },
  { title: "Coups", num: true, cell: (s) => formatExactInt(s.ticks) },
  { title: "Dégâts", num: true, cell: (s) => formatExactInt(s.damage) },
  { title: "Soins", num: true, minor: true, cell: (s) => formatExactInt(s.heal) },
  { title: "En excès", num: true, minor: true, hint: "Soins donnés à un joueur déjà au maximum", cell: (s) => formatExactInt(s.overhealed) },
  { title: "Part", num: true, cell: (s) => formatPercent(s.sharePercent) },
];

export const SpellTable = ({ player }) => html`<${Table} label="Sorts : ${player.name}" columns=${SPELL_COLUMNS} rows=${player.spells} rowKey=${(s) => s.spellIndex} />`;

const TIER = { title: "Tier", cell: (row) => (row.tier > 0 ? tierLabel(row.tier, row.enchantment) : "—") };

const DUNGEON_COLUMNS = [
  { title: "Instance", cell: (d) => html`<span class="item"><strong>${d.nameFr}</strong>${d.isActive && html`<${Live} />`}</span>` },
  TIER,
  { title: "Durée", num: true, cell: (d) => formatDuration(d.durationSeconds) },
  { title: "Renommée", num: true, cell: (d) => formatNumber(d.fame) },
  { title: "Renommée / h", num: true, minor: true, cell: (d) => formatNumber(d.famePerHour) },
  { title: "Silver", num: true, cell: (d) => formatNumber(d.silver) },
  { title: "Puissance", num: true, minor: true, cell: (d) => formatNumber(d.might) },
  { title: "Faveur", num: true, minor: true, cell: (d) => formatNumber(d.favor) },
  { title: "Coffres", num: true, minor: true, cell: (d) => d.chestsOpened },
  { title: "Feux follets", num: true, minor: true, cell: (d) => d.cagedWispsOpened },
];

export const DungeonTable = ({ runs }) => html`<${Table} label="Donjons" columns=${DUNGEON_COLUMNS} rows=${runs} rowKey=${(d) => d.id} />`;

const GATHERING_COLUMNS = [
  { title: "Ressource", cell: (g) => html`<${ItemName} id=${g.uniqueName} name=${g.nameFr} slot="resource" />` },
  TIER,
  { title: "Base", num: true, minor: true, cell: (g) => formatExactInt(g.standardAmount) },
  { title: "Récolteur", num: true, minor: true, cell: (g) => `+${formatExactInt(g.collectorBonus)}` },
  { title: "Premium", num: true, minor: true, cell: (g) => `+${formatExactInt(g.premiumBonus)}` },
  { title: "Total", num: true, cell: (g) => html`<strong>${formatExactInt(g.totalAmount)}</strong>` },
];

export const GatheringTable = ({ log }) => html`<${Table} label="Ressources récoltées" columns=${GATHERING_COLUMNS} rows=${log} rowKey=${(g) => g.id} />`;

export const gatheringFigures = (totals) =>
  [
    ["Bois", "wood"],
    ["Minerai", "ore"],
    ["Fibre", "fiber"],
    ["Peau", "hide"],
    ["Pierre", "rock"],
    ["Poisson", "fish"],
  ].map(([label, kind]) => ({ label, icon: kind, value: formatExactInt(totals[kind]) }));

const LOOT_COLUMNS = [
  { title: "Joueur", cell: (l) => html`<strong>${l.lootedBy}</strong>` },
  { title: "Pris sur", minor: true, cell: (l) => l.lootedFrom },
  { title: "Objet", cell: (l) => html`<${ItemName} id=${l.uniqueName} name=${l.nameFr} />` },
  { title: "Quantité", num: true, cell: (l) => formatExactInt(l.quantity) },
];

export const LootTable = ({ log }) => html`<${Table} label="Butin" columns=${LOOT_COLUMNS} rows=${log} rowKey=${(l) => l.id} />`;
