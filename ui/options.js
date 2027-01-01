// Settings dialog, and the download of the full catalogue.

import { html } from "./vendor/preact.js";
import { Button, Check, Select } from "./controls.js";
import { openDialog } from "./dialogs.js";
import { forgetItems } from "./market.js";
import { formatExactInt } from "./meter.js";
import { DEFAULT_CITIES } from "./settings.js";
import { call, refresh, reportError, saveSettings, toast, ui, update } from "./store.js";

const COPY_STYLES = [
  ["compact", "Une ligne, cinq premiers"],
  ["full", "Liste complète"],
];

const DELAYS = [
  ["500", "Deux fois par seconde"],
  ["1000", "Chaque seconde"],
  ["2000", "Toutes les 2 secondes"],
  ["5000", "Toutes les 5 secondes"],
];

const CATALOG = "https://raw.githubusercontent.com/ao-data/ao-bin-dumps/master";

// Below this, items, spells and zones show up without a name.
export const catalogIsPartial = (s) => s.catalogClusterCount < 100 || s.catalogSpellCount < 200 || s.catalogWeaponSpellCount < 100;

export async function downloadCatalog() {
  if (ui.downloadingCatalog) return;
  update({ downloadingCatalog: true });
  try {
    const files = ["formatted/items.json", "formatted/world.json", "spells.xml", "items.xml"];
    const [jsonText, worldJson, spellsXml, itemsXml] = await Promise.all(
      files.map(async (file) => {
        const answer = await fetch(`${CATALOG}/${file}`);
        if (!answer.ok) throw new Error(`${file} : réponse ${answer.status}`);
        return answer.text();
      }),
    );
    const added = await call("import_ao_bin_dumps", { jsonText, worldJson, spellsXml, itemsXml });
    if (added !== undefined) {
      forgetItems();
      await refresh();
      toast("Catalogue à jour.");
    }
  } catch (error) {
    reportError(`Catalogue non téléchargé : ${error.message ?? error}`);
  } finally {
    update({ downloadingCatalog: false });
  }
}

export const CatalogButton = () => html`<${Button} icon="download" label=${ui.downloadingCatalog ? "Téléchargement…" : "Télécharger (45 Mo)"} disabled=${ui.downloadingCatalog} onClick=${downloadCatalog} />`;

function Cities() {
  const { selectedCities } = ui.settings;
  const pick = (city) => (on) => saveSettings({ selectedCities: DEFAULT_CITIES.filter((c) => (c === city ? on : selectedCities.includes(c))) });
  return html`
    <fieldset>
      <legend>Villes des prix du marché</legend>
      <div class="checks">
        ${DEFAULT_CITIES.map((city) => {
          const checked = selectedCities.includes(city);
          return html`<${Check} key=${city} label=${city} checked=${checked} disabled=${checked && selectedCities.length === 1} onPick=${pick(city)} />`;
        })}
      </div>
    </fieldset>`;
}

function Settings() {
  const { settings, state } = ui;
  const { snapshot, capture } = state;
  const count = formatExactInt;
  return html`
    <div class="settings">
      <label class="setting"><span>Copie du classement</span><${Select} label="Copie du classement" options=${COPY_STYLES} value=${settings.copyStyle} onPick=${(copyStyle) => saveSettings({ copyStyle })} /></label>
      <label class="setting"><span>Mise à jour de l'affichage</span><${Select} label="Mise à jour de l'affichage" options=${DELAYS} value=${String(settings.autoRefreshMs)} onPick=${(ms) => saveSettings({ autoRefreshMs: Number(ms) })} /></label>
      <${Cities} />
      <section>
        <h3>Catalogue du jeu</h3>
        <p class="muted">${count(snapshot.catalogItemCount)} objets, ${count(snapshot.catalogSpellCount)} sorts, ${count(snapshot.catalogClusterCount)} zones, ${count(snapshot.catalogRecipeCount)} recettes. À télécharger de nouveau après une mise à jour du jeu.</p>
        <${CatalogButton} />
      </section>
      <section>
        <h3>Capture</h3>
        <p class="muted">${capture.detail}</p>
        <p class="muted">${count(snapshot.network.datagramsSeen)} paquets reçus, ${count(snapshot.network.telemetryEventsProcessed)} événements compris.</p>
      </section>
    </div>`;
}

export const openSettings = () => openDialog({ title: "Réglages", Content: Settings });
