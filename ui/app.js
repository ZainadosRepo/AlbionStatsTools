// Entry point: draws the window at each change.

import { html, render } from "./vendor/preact.js";
import { captureStatus } from "./capture.js";
import { Combat } from "./combat.js";
import { Button, Tabs, classes } from "./controls.js";
import { Dialogs, Notice, Toast } from "./dialogs.js";
import { Dungeons } from "./dungeons.js";
import { Economy } from "./economy.js";
import { Gathering } from "./gathering.js";
import { Loot } from "./loot.js";
import { CatalogButton, catalogIsPartial } from "./options.js";
import { Session } from "./session.js";
import { call, keepRefreshing, loadSettings, onDraw, ui, update } from "./store.js";
import { TitleBar, watchMaximized } from "./titlebar.js";

const TABS = [
  { id: "combat", label: "Combat", icon: "combat", View: Combat },
  { id: "session", label: "Session", icon: "session", View: Session },
  { id: "dungeons", label: "Donjons", icon: "dungeons", View: Dungeons },
  { id: "gathering", label: "Récolte", icon: "gathering", View: Gathering },
  { id: "loot", label: "Butin", icon: "loot", View: Loot },
  { id: "economy", label: "Économie", icon: "economy", View: Economy },
];

function Notices({ status, snapshot }) {
  const { storageError, loadWarnings } = ui.state;
  return html`
    <div class="notices">
      ${ui.error && html`<${Notice} error text=${ui.error} onDismiss=${() => update({ error: null })} />`}
      ${loadWarnings.map((text) => html`<${Notice} key=${text} error text=${text} />`)}
      ${storageError && html`<${Notice} error text="Enregistrement impossible (${storageError})" />`}
      ${status.title &&
      html`
        <${Notice} title=${status.title} text=${status.advice}>
          ${status.elevate && html`<${Button} icon="shield" label="Relancer en administrateur" onClick=${() => call("relaunch_as_admin")} />`}
        <//>`}
      ${!status.title &&
      !ui.catalogLater &&
      catalogIsPartial(snapshot) &&
      html`
        <${Notice} title="Le catalogue est incomplet" text="Des objets, des sorts et des zones s'affichent sans leur nom." onDismiss=${() => update({ catalogLater: true })}>
          <${CatalogButton} />
        <//>`}
    </div>`;
}

function App() {
  const { snapshot, capture } = ui.state;
  const player = snapshot.localPlayer;
  const status = captureStatus(capture, snapshot.network, player.username);
  const { View } = TABS.find((tab) => tab.id === ui.tab);
  return html`
    <div class=${classes("app", ui.settings.compactMode && "compact", ui.maximized && "maximized")}>
      <${TitleBar} player=${player} status=${status} />
      <nav><${Tabs} name="tab" label="Rubriques" tabs=${TABS} value=${ui.tab} onPick=${(tab) => update({ tab })} /></nav>
      <${Notices} status=${status} snapshot=${snapshot} />
      <main id="tab-panel" role="tabpanel" aria-labelledby="tab-${ui.tab}" tabindex="-1"><${View} key=${ui.tab} snapshot=${snapshot} /></main>
      <${Toast} />
      <${Dialogs} />
    </div>`;
}

onDraw(() => {
  if (ui.state) render(html`<${App} />`, document.getElementById("root"));
  // Without a first state there is no window to draw: say why.
  else if (ui.error) render(html`<${Notice} error text=${ui.error} />`, document.getElementById("root"));
});

await loadSettings();
await watchMaximized();
keepRefreshing();
