// Session tab: the session in progress and the archived ones, with their details.

import { html } from "./vendor/preact.js";
import { isKnown } from "./capture.js";
import { Button, Empty, Figures, Icon, Live, Panel, Table, Tabs, classes, plural } from "./controls.js";
import { confirmErase } from "./dialogs.js";
import { ItemImage } from "./images.js";
import { formatDuration, formatExactInt, formatNumber, normalizeSessionRecord } from "./meter.js";
import { change, pick, redraw, toast, ui, update } from "./store.js";
import { City, DungeonTable, GatheringTable, LootTable, SpellTable, gatheringFigures, silver } from "./tables.js";

const ZONES = {
  city: "Cité",
  safe: "Zone bleue",
  yellow: "Zone jaune",
  red: "Zone rouge",
  black: "Zone noire",
  openworld: "Monde ouvert",
  mists: "Brumes",
  avalon: "Routes d'Avalon",
  dungeon: "Donjon",
  solodungeon: "Donjon solo",
  groupdungeon: "Donjon de groupe",
  avaloniandungeon: "Donjon avalonien",
  corrupteddungeon: "Donjon corrompu",
  corrupted: "Donjon corrompu",
  expedition: "Expédition",
  hellgate: "Hellgate",
  island: "Île",
};

const zoneKind = ({ kind, tier }) => `${ZONES[String(kind).toLowerCase()] ?? "Zone"}${tier > 0 ? ` T${tier}` : ""}`;

const date = (ms) => (ms > 0 ? new Date(ms).toLocaleString("fr-FR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" }) : "—");
const time = (ms) => (ms > 0 ? new Date(ms).toLocaleTimeString("fr-FR") : "—");
const perHour = (value) => `${formatNumber(value)} / h`;
const wasPlayed = (f) => f.coins > 0 || f.rankPoints > 0 || f.flagPoints > 0;

const ZONE_COLUMNS = [
  { title: "Zone", cell: (z) => html`<strong>${z.nameFr || z.clusterIndex || "Zone inconnue"}</strong>` },
  { title: "Type", cell: zoneKind },
  { title: "Durée", num: true, cell: (z) => formatDuration(z.durationSeconds) },
  { title: "Renommée", num: true, cell: (z) => formatNumber(z.fame) },
  { title: "Silver", num: true, cell: (z) => formatNumber(z.silver) },
  { title: "Récolte", num: true, minor: true, cell: (z) => formatExactInt(z.gatheringResources) },
  { title: "Éliminations", num: true, minor: true, cell: (z) => z.kills },
  { title: "Morts", num: true, minor: true, cell: (z) => z.deaths },
];

const FACTION_COLUMNS = [
  { title: "Cité", cell: (f) => html`<${City} name=${f.city} />` },
  { title: "Jetons", num: true, cell: (f) => formatExactInt(f.coins) },
  { title: "Points de rang", num: true, cell: (f) => formatExactInt(f.rankPoints) },
  { title: "Points de drapeau", num: true, minor: true, cell: (f) => formatExactInt(f.flagPoints) },
];

const TRADE_COLUMNS = [
  { title: "Heure", cell: (t) => time(t.timestampMs) },
  { title: "Silver joueur 1", num: true, cell: (t) => formatExactInt(t.player1Silver) },
  { title: "Silver joueur 2", num: true, cell: (t) => formatExactInt(t.player2Silver) },
  { title: "Taxe", num: true, minor: true, cell: (t) => formatExactInt(t.salesTax) },
  { title: "Objets", num: true, cell: (t) => t.itemCount },
];

function Fighter({ session, player }) {
  const key = `${session}::${player.name}`;
  const open = ui.unfolded.has(key);
  const toggle = () => {
    if (open) ui.unfolded.delete(key);
    else ui.unfolded.add(key);
    redraw();
  };
  return html`
    <li class="fighter">
      <button type="button" aria-expanded=${open} onClick=${toggle}>
        <${Icon} name="chevron" />
        <${ItemImage} id=${player.weaponUniqueName} slot="mainHand" />
        <span class="meter-who">
          <strong>${player.name}${player.isSelf && html` <span class="you">vous</span>`}</strong>
          <span class="muted">${player.weaponNameFr || "Arme inconnue"}</span>
        </span>
        <span class="fighter-values">
          <span>${formatNumber(player.damage)} dégâts</span>
          ${player.heal > 0 && html`<span class="heal">${formatNumber(player.heal)} soins</span>`}
          <span class="minor">${formatNumber(player.takenDamage)} subis</span>
        </span>
      </button>
      ${open && (player.spells.length ? html`<${SpellTable} player=${player} />` : html`<${Empty}>Aucun sort enregistré.<//>`)}
    </li>`;
}

// `count` goes on the tab. In the overview, only the sections holding something are shown.
const SECTIONS = [
  {
    id: "zones",
    label: "Zones",
    count: (rec) => rec.zones.length,
    empty: "Aucune zone traversée pendant cette session.",
    View: ({ rec }) => html`<${Table} label="Zones traversées" columns=${ZONE_COLUMNS} rows=${rec.zones} />`,
  },
  {
    id: "gathering",
    label: "Récolte",
    count: (rec) => rec.gatheringTotals.totalNodes,
    empty: "Aucune ressource récoltée pendant cette session.",
    View: ({ rec }) => html`<${Figures} items=${gatheringFigures(rec.gatheringTotals)} />${rec.gatheringLog.length > 0 && html`<${GatheringTable} log=${rec.gatheringLog} />`}`,
  },
  {
    id: "combat",
    label: "Combats",
    count: (rec) => rec.combatPlayers.length,
    empty: "Aucun combat pendant cette session.",
    View: ({ rec }) => {
      const players = [...rec.combatPlayers].sort((a, b) => b.damage + b.heal - a.damage - a.heal);
      return html`<ul class="fighters">${players.map((p) => html`<${Fighter} key=${p.name} session=${rec.id} player=${p} />`)}</ul>`;
    },
  },
  {
    id: "dungeons",
    label: "Donjons",
    count: (rec) => rec.dungeons.length,
    empty: "Aucun donjon pendant cette session.",
    View: ({ rec }) => html`<${DungeonTable} runs=${rec.dungeons} />`,
  },
  {
    id: "loot",
    label: "Butin",
    count: (rec) => rec.lootLog.length,
    empty: "Aucun butin ramassé pendant cette session.",
    View: ({ rec }) => html`<${LootTable} log=${rec.lootLog} />`,
  },
  {
    id: "trades",
    label: "Échanges",
    count: (rec) => rec.trades.length,
    empty: "Aucun échange direct pendant cette session.",
    View: ({ rec }) => html`<${Table} label="Échanges directs" columns=${TRADE_COLUMNS} rows=${rec.trades} rowKey=${(t) => t.id} />`,
  },
  {
    id: "factions",
    label: "Factions",
    count: (rec) => rec.factions.filter(wasPlayed).length,
    empty: "Aucune activité de faction pendant cette session.",
    View: ({ rec }) => html`<${Table} label="Factions" columns=${FACTION_COLUMNS} rows=${rec.factions.filter(wasPlayed)} rowKey=${(f) => f.city} />`,
  },
];

function Details({ rec }) {
  const shown = ui.section === "all" ? SECTIONS.filter((s) => s.count(rec) > 0) : SECTIONS.filter((s) => s.id === ui.section);
  return html`
    <${Tabs}
      name="section"
      kind="small"
      label="Détails de la session"
      value=${ui.section}
      tabs=${[{ id: "all", label: "Tout" }, ...SECTIONS.map((s) => ({ id: s.id, label: s.label, count: s.count(rec) }))]}
      onPick=${(section) => update({ section })}
    />
    <div id="section-panel" class="stack" role="tabpanel" aria-labelledby="section-${ui.section}">
      ${shown.map((s) => html`<${Panel} key=${s.id} title=${s.label}>${s.count(rec) ? html`<${s.View} rec=${rec} />` : html`<${Empty}>${s.empty}<//>`}<//>`)}
      ${!shown.length && html`<${Empty}>Zones, combats, récolte, donjons et butin de la session s'ajoutent ici.<//>`}
    </div>`;
}

async function archive() {
  const archived = await change("archive_session", { label: null });
  if (archived) {
    update({ session: archived });
    toast(`Session enregistrée : ${archived.label}`);
  } else if (archived === null) toast("Rien à enregistrer pour le moment.");
}

async function reset() {
  const sure = await confirmErase(
    "Remettre la session à zéro ?",
    "Renommée, silver, donjons, récolte, butin et ordres captés sont effacés sans être archivés. Pour les garder, choisissez plutôt « Terminer et enregistrer ».",
    "Remettre à zéro",
  );
  if (sure && (await change("reset_session"))) {
    ui.unfolded.clear();
    toast("Session remise à zéro.");
  }
}

async function remove(rec) {
  const sure = await confirmErase("Supprimer cette session ?", `« ${rec.label} » et tous ses détails sont supprimés.`, "Supprimer");
  if (sure && (await change("delete_archived_session", { id: rec.id }))) {
    update({ session: null });
    toast("Session supprimée.");
  }
}

function SessionEntry({ rec, selected }) {
  return html`
    <li>
      <button type="button" class="session-entry" aria-pressed=${selected} onClick=${() => pick("session", "get_archived_session", rec.id)}>
        <span class="session-name"><strong>${rec.label}</strong>${rec.isLive && html`<${Live} />`}</span>
        <span class="muted">${rec.isLive ? "" : `${date(rec.endedAtMs)}, `}${formatDuration(rec.durationSeconds)}</span>
        <span>${formatNumber(rec.fame)} renommée, ${formatNumber(rec.silver)} silver</span>
      </button>
    </li>`;
}

export function Session({ snapshot }) {
  const live = normalizeSessionRecord(snapshot);
  const rec = ui.session ? normalizeSessionRecord(snapshot, ui.session) : live;
  const player = snapshot.localPlayer;
  const archived = snapshot.archivedSessions;
  const when = rec.isLive
    ? `Depuis ${formatDuration(rec.durationSeconds)}${isKnown(rec.mapNameFr) ? `, zone actuelle : ${rec.mapNameFr}` : ""}`
    : `Du ${date(rec.startedAtMs)} au ${date(rec.endedAtMs)} (${formatDuration(rec.durationSeconds)}), dernière zone : ${rec.mapNameFr}`;
  const details = [
    ["Renommée de zone", formatNumber(rec.zoneFame)],
    ["Renommée des sacoches", formatNumber(rec.satchelFame)],
    ["Taxe de guilde", silver(rec.guildTaxPaid)],
    ["Réparations", silver(rec.repairCosts)],
    ["Respécialisation", silver(rec.respecPaidSilver)],
    ["Éliminations", rec.kills],
    ["Morts", rec.deaths],
    ["Points de saison", formatExactInt(rec.seasonPoints)],
    ...(rec.isLive
      ? [
          ["Focus", `${formatExactInt(player.focusPoints)} / ${formatExactInt(player.maxFocusPoints)}`],
          ["Points d'apprentissage", formatExactInt(player.learningPoints)],
        ]
      : []),
  ];

  return html`
    <div class="columns session">
      <${Panel} title="Sessions" note="${archived.length} ${plural(archived.length, "archivée")} sur 30">
        <ul class="session-list">
          ${[live, ...archived].map((entry) => html`<${SessionEntry} key=${entry.id} rec=${entry} selected=${entry.id === rec.id} />`)}
        </ul>
      <//>
      <div class="stack">
        <${Panel}
          title=${rec.label}
          note=${when}
          actions=${rec.isLive
            ? html`
                <${Button} icon="archive" label="Terminer et enregistrer" kind="primary" title="Archiver cette session et en commencer une nouvelle" onClick=${archive} />
                <${Button} icon="reset" label="Remettre à zéro" kind="erase" onClick=${reset} />`
            : html`<${Button} icon="trash" label="Supprimer" kind="erase" onClick=${() => remove(rec)} />`}
        >
          ${rec.isLegacySummaryOnly && html`<p class="muted">Session enregistrée par une ancienne version : seuls les totaux existent.</p>`}
          <${Figures}
            items=${[
              { label: "Renommée", value: formatNumber(rec.fame), sub: perHour(rec.famePerHour) },
              { label: "Silver net", value: formatNumber(rec.silver), sub: perHour(rec.silverPerHour) },
              { label: "Respécialisation", value: formatNumber(rec.respecPoints), sub: perHour(rec.respecPerHour) },
              { label: "Puissance", value: formatNumber(rec.might), sub: perHour(rec.mightPerHour) },
              { label: "Faveur", value: formatNumber(rec.favor), sub: perHour(rec.favorPerHour) },
            ]}
          />
          <dl class="details">${details.map(([label, value]) => html`<div key=${label}><dt>${label}</dt><dd>${value}</dd></div>`)}</dl>
        <//>
        <${Details} rec=${rec} />
      </div>
    </div>`;
}
