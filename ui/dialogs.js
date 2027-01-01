// Dialogs, and the notices above the workspace.

import { html, useLayoutEffect, useRef } from "./vendor/preact.js";
import { Button, IconButton } from "./controls.js";
import { ui, update } from "./store.js";

let opened = 0;

// `Content` is drawn again with the window. Resolves with true when the action is chosen.
export function openDialog({ title, Content, action, danger }) {
  return new Promise((resolve) => update({ dialog: { id: ++opened, title, Content, action, danger, resolve } }));
}

export const confirmErase = (title, text, action) => openDialog({ title, Content: () => html`<p>${text}</p>`, action, danger: true });

function Dialog({ title, Content, action, danger, resolve }) {
  const ref = useRef(null);
  useLayoutEffect(() => ref.current.showModal(), []);
  const finish = (chosen) => {
    resolve(chosen);
    // Closing gives the focus back; the event it sends arrives once this dialog is gone.
    if (ref.current?.open) ref.current.close();
    if (ui.dialog?.resolve === resolve) update({ dialog: null });
  };
  return html`
    <dialog ref=${ref} aria-labelledby="dialog-title" onClose=${() => finish(false)}>
      <h2 id="dialog-title">${title}</h2>
      <div class="dialog-body"><${Content} /></div>
      <div class="dialog-foot">
        <${Button} label=${action ? "Annuler" : "Fermer"} onClick=${() => finish(false)} />
        ${action && html`<${Button} label=${action} kind=${danger ? "danger" : "primary"} onClick=${() => finish(true)} />`}
      </div>
    </dialog>`;
}

export const Dialogs = () => ui.dialog && html`<${Dialog} key=${ui.dialog.id} ...${ui.dialog} />`;

export function Notice({ title, text, error, onDismiss, children }) {
  return html`
    <div class=${error ? "notice error" : "notice"} role=${error ? "alert" : undefined}>
      <div class="notice-text">${title && html`<strong>${title}</strong>`}<p>${text}</p></div>
      ${children}
      ${onDismiss && html`<${IconButton} icon="close" title="Fermer" kind="quiet" onClick=${onDismiss} />`}
    </div>`;
}

// Stays in the page while empty: screen readers only read what changes in a region they know.
export const Toast = () => html`<div class="toast-region" aria-live="polite">${ui.toast && html`<div class="toast">${ui.toast}</div>`}</div>`;
