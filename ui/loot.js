// Loot tab: what the group picked up, and what it wears.

import { html } from "./vendor/preact.js";
import { Button, Empty, Panel, plural } from "./controls.js";
import { confirmErase } from "./dialogs.js";
import { ItemImage } from "./images.js";
import { call, change, copyText, toast } from "./store.js";
import { LootTable } from "./tables.js";

const SLOTS = {
  mainHand: "Arme",
  offHand: "Main gauche",
  head: "Tête",
  chest: "Torse",
  shoes: "Pieds",
  bag: "Sac",
  cape: "Cape",
  mount: "Monture",
  potion: "Potion",
  food: "Repas",
};

async function copyCsv() {
  const csv = await call("export_loot_csv");
  if (csv) copyText(csv, "Butin copié au format CSV.");
}

async function clear() {
  const sure = await confirmErase("Vider le butin ?", "La liste du butin est effacée. Les sessions archivées gardent la leur.", "Vider");
  if (sure && (await change("clear_loot"))) toast("Butin vidé.");
}

function Gear({ player }) {
  return html`
    <li class="gear">
      <p><strong>${player.name}</strong>${player.guildName && html` <span class="muted">${player.guildName}</span>`}</p>
      <dl>
        ${player.slots.map(
          (slot) => html`
            <div key=${slot.slot}>
              <dt>${SLOTS[slot.slot] ?? slot.slot}</dt>
              <dd title=${slot.uniqueName}><${ItemImage} id=${slot.uniqueName} slot=${slot.slot} kind="small" /><span>${slot.nameFr}</span></dd>
            </div>`,
        )}
      </dl>
    </li>`;
}

export function Loot({ snapshot }) {
  const { lootLog: log, inspectedPlayers: players } = snapshot;
  return html`
    <div class="columns">
      <${Panel}
        title="Butin"
        note="${log.length} ${plural(log.length, "objet")}"
        actions=${html`
          <${Button} icon="copy" label="Copier en CSV" disabled=${!log.length} onClick=${copyCsv} />
          <${Button} icon="trash" label="Vider" kind="erase" disabled=${!log.length} onClick=${clear} />`}
      >
        ${log.length ? html`<${LootTable} log=${log} />` : html`<${Empty}>Le butin ramassé par votre groupe s'ajoute ici.<//>`}
      <//>
      <${Panel} title="Équipement du groupe" note="${players.length} ${plural(players.length, "joueur")}">
        ${players.length
          ? html`<ul class="gear-list">${players.map((p) => html`<${Gear} key=${p.name} player=${p} />`)}</ul>`
          : html`<${Empty}>L'équipement d'un membre du groupe apparaît dès qu'il est près de vous.<//>`}
      <//>
    </div>`;
}
