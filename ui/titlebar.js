// Title bar of the frameless window: capture, character, and the window buttons.

import { html } from "./vendor/preact.js";
import { Icon, IconButton } from "./controls.js";
import { isKnown } from "./capture.js";
import { openSettings } from "./options.js";
import { saveSettings, ui, update } from "./store.js";
import { silver } from "./tables.js";

const appWindow = window.__TAURI__.window.getCurrentWindow();

export async function watchMaximized() {
  const check = async () => {
    const maximized = await appWindow.isMaximized();
    if (maximized !== ui.maximized) update({ maximized });
  };
  window.addEventListener("resize", check);
  await check();
}

function Character({ player }) {
  if (!isKnown(player.username)) return null;
  const place = isKnown(player.currentMapNameFr) ? player.currentMapNameFr : null;
  return html`
    <p class="character" data-tauri-drag-region="">
      <strong>${player.username}</strong>
      ${player.guildName && html`<span class="muted minor">${player.guildName}</span>`}
      ${place && html`<span class="minor">${place}</span>`}
      <span>${silver(player.silver)}</span>
    </p>`;
}

export function TitleBar({ player, status }) {
  const { compactMode } = ui.settings;
  return html`
    <header class="titlebar" data-tauri-drag-region="">
      <h1 data-tauri-drag-region=""><${Icon} name="brand" />Albion Stats</h1>
      <span class="status ${status.tone}" title=${status.advice} data-tauri-drag-region=""><span class="dot"></span>${status.label}</span>
      <${Character} player=${player} />
      <div class="window-buttons">
        <${IconButton} icon="settings" title="Réglages" kind="quiet" onClick=${openSettings} />
        <${IconButton} icon="compact" title=${compactMode ? "Affichage complet" : "Affichage compact"} kind="quiet" aria-pressed=${compactMode} onClick=${() => saveSettings({ compactMode: !compactMode })} />
        <${IconButton} icon="min" title="Réduire" kind="quiet" onClick=${() => appWindow.minimize()} />
        <${IconButton} icon=${ui.maximized ? "restore" : "max"} title=${ui.maximized ? "Restaurer" : "Agrandir"} kind="quiet" onClick=${() => appWindow.toggleMaximize()} />
        <${IconButton} icon="close" title="Fermer" kind="quiet close" onClick=${() => appWindow.close()} />
      </div>
    </header>`;
}
