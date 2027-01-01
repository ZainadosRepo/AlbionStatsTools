// Combat tab: the ranking of the group, and the spells of one player.

import { html } from "./vendor/preact.js";
import { Button, Choice, Empty, Figures, IconButton, Panel, Select } from "./controls.js";
import { confirmErase } from "./dialogs.js";
import { ItemImage } from "./images.js";
import { formatDuration, formatMeterClipboard, formatNumber, rankMeterPlayers } from "./meter.js";
import { change, copyText, saveSettings, toast, ui, update } from "./store.js";
import { SpellTable } from "./tables.js";

const MODES = [
  ["damage", "Dégâts"],
  ["dps", "DPS"],
  ["heal", "Soins"],
  ["hps", "HPS"],
  ["overheal", "En excès"],
  ["taken", "Subis"],
];

function fightOnDisplay(snapshot) {
  const saved = snapshot.snapshots.find((s) => s.id === ui.fight);
  if (saved) return { ...saved, saved: true };
  return {
    mapNameFr: snapshot.localPlayer.currentMapNameFr,
    combatSeconds: snapshot.combatSeconds,
    totalDamage: snapshot.totalPartyDamage,
    totalHeal: snapshot.totalPartyHeal,
    totalTaken: snapshot.totalPartyTaken,
    players: snapshot.meterPlayers,
  };
}

async function saveFight() {
  const saved = await change("take_snapshot", { label: null });
  if (saved) toast(`Combat enregistré : ${saved.label}`);
  else if (saved === null) toast("Aucun combat à enregistrer.");
}

async function resetMeter(hasData) {
  const sure =
    !hasData ||
    (await confirmErase("Remettre le compteur à zéro ?", "Les chiffres du combat en direct sont effacés. Enregistrez-le d'abord pour le garder.", "Remettre à zéro"));
  if (sure && (await change("reset_meter"))) {
    update({ fight: "live" });
    toast("Compteur remis à zéro.");
  }
}

async function deleteFight(fight) {
  const sure = await confirmErase("Supprimer ce combat ?", `« ${fight.label} » est supprimé de l'historique.`, "Supprimer");
  if (sure && (await change("delete_snapshot", { id: fight.id }))) toast("Combat supprimé.");
}

function MeterRow({ player, mode, selected }) {
  return html`
    <li>
      <button type="button" class="meter-row" aria-pressed=${selected} onClick=${() => update({ player: player.name })}>
        <span class="meter-bar meter-${mode}" style=${{ width: `${player.barPercent.toFixed(1)}%` }}></span>
        <span class="meter-rank">${player.rank}</span>
        <${ItemImage} id=${player.weaponUniqueName} slot="mainHand" kind="large" />
        <span class="meter-who">
          <strong>${player.name}${player.isSelf && html` <span class="you">vous</span>`}</strong>
          <span class="muted">${player.weaponNameFr}</span>
        </span>
        <span class="meter-value">
          <strong>${player.primaryLabel}</strong>
          <span class="muted">${player.secondaryLabel}</span>
        </span>
      </button>
    </li>`;
}

export function Combat({ snapshot }) {
  const { meterMode, copyStyle } = ui.settings;
  const fight = fightOnDisplay(snapshot);
  const ranked = rankMeterPlayers(fight.players, meterMode);
  const player = ranked.find((p) => p.name === ui.player) ?? ranked[0];
  const copy = () => copyText(formatMeterClipboard(fight.players, meterMode, copyStyle, fight.mapNameFr, fight.combatSeconds), "Classement copié.");

  return html`
    <div class="toolbar">
      <${Choice} label="Classer par" options=${MODES} value=${meterMode} onPick=${(mode) => saveSettings({ meterMode: mode })} />
      <div class="actions">
        <${Button} icon="copy" label="Copier" title="Copier le classement pour le chat" disabled=${!ranked.length} onClick=${copy} />
        <${Button} icon="camera" label="Enregistrer" kind="wide-only" title="Garder le combat en direct dans l'historique" disabled=${fight.saved || !ranked.length} onClick=${saveFight} />
        <${Button} icon="reset" label="Remettre à zéro" kind="erase wide-only" title="Effacer les chiffres du combat en direct" disabled=${fight.saved} onClick=${() => resetMeter(ranked.length > 0)} />
      </div>
    </div>
    <div class="columns combat">
      <${Panel}
        title="Classement du groupe"
        kind=${!fight.saved && "ranking"}
        actions=${html`
          <${Select}
            label="Combat affiché"
            value=${fight.saved ? fight.id : "live"}
            options=${[["live", "Combat en direct"], ...snapshot.snapshots.map((s) => [s.id, s.label])]}
            onPick=${(id) => update({ fight: id })}
          />
          ${fight.saved && html`<${IconButton} icon="trash" title="Supprimer ce combat" kind="erase" onClick=${() => deleteFight(fight)} />`}`}
      >
        <${Figures}
          items=${[
            { label: "Durée", value: formatDuration(fight.combatSeconds) },
            { label: "Dégâts", value: formatNumber(fight.totalDamage), tone: "damage" },
            { label: "Soins", value: formatNumber(fight.totalHeal), tone: "heal" },
            { label: "Subis", value: formatNumber(fight.totalTaken), tone: "taken" },
          ]}
        />
        ${ranked.length
          ? html`<ol class="meter">${ranked.map((p) => html`<${MeterRow} key=${p.name} player=${p} mode=${meterMode} selected=${p === player} />`)}</ol>`
          : html`<${Empty}>Le classement apparaît au premier coup ou au premier soin de votre groupe.<//>`}
      <//>
      <${Panel} title="Sorts" note=${player && `${player.name}, ${player.weaponNameFr}`} kind="spells">
        ${player?.spells.length
          ? html`<${SpellTable} player=${player} />`
          : html`<${Empty}>${player ? "Aucun sort enregistré pour ce joueur." : "Choisissez un joueur du classement pour voir ses sorts."}<//>`}
      <//>
    </div>`;
}
