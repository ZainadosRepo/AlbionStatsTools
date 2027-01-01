// Dungeons tab: the instances entered.

import { html } from "./vendor/preact.js";
import { Button, Empty, Panel, plural } from "./controls.js";
import { confirmErase } from "./dialogs.js";
import { change, toast } from "./store.js";
import { DungeonTable } from "./tables.js";

async function clear() {
  const sure = await confirmErase("Vider les donjons ?", "La liste des instances est effacée. Les sessions archivées gardent les leurs.", "Vider");
  if (sure && (await change("clear_dungeons"))) toast("Liste des donjons vidée.");
}

export function Dungeons({ snapshot }) {
  const runs = snapshot.dungeons;
  return html`
    <${Panel} title="Donjons" note="${runs.length} ${plural(runs.length, "instance")}" actions=${html`<${Button} icon="trash" label="Vider" kind="erase" disabled=${!runs.length} onClick=${clear} />`}>
      ${runs.length
        ? html`<${DungeonTable} runs=${runs} />`
        : html`<${Empty}>Donjons, Brumes, Hellgates et donjons corrompus s'ajoutent ici dès que vous y entrez.<//>`}
    <//>`;
}
