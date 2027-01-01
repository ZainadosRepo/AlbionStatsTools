// Gathering tab: totals by kind, and the resources picked up.

import { html } from "./vendor/preact.js";
import { Button, Empty, Figures, Panel, plural } from "./controls.js";
import { confirmErase } from "./dialogs.js";
import { formatExactInt } from "./meter.js";
import { change, toast } from "./store.js";
import { GatheringTable, gatheringFigures } from "./tables.js";

async function clear() {
  const sure = await confirmErase("Vider la récolte ?", "Les totaux et la liste des ressources sont effacés. Les sessions archivées gardent les leurs.", "Vider");
  if (sure && (await change("clear_gathering"))) toast("Récolte vidée.");
}

export function Gathering({ snapshot }) {
  const { gatheringTotals: totals, gatheringLog: log } = snapshot;
  const note = `${formatExactInt(totals.totalResources)} ${plural(totals.totalResources, "ressource")}, ${formatExactInt(totals.totalNodes)} ${plural(totals.totalNodes, "point")} de récolte`;
  return html`
    <${Panel} title="Récolte" note=${note} actions=${html`<${Button} icon="trash" label="Vider" kind="erase" disabled=${!log.length} onClick=${clear} />`}>
      <${Figures} items=${gatheringFigures(totals)} />
      ${log.length ? html`<${GatheringTable} log=${log} />` : html`<${Empty}>Chaque ressource récoltée s'ajoute ici, avec ses bonus.<//>`}
    <//>`;
}
