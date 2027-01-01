// Pieces shared by every part of the window.

import { html } from "./vendor/preact.js";

export const classes = (...names) => names.filter(Boolean).join(" ");

export const plural = (count, word) => `${word}${count > 1 ? "s" : ""}`;

// Drawn from the sprite in index.html.
export const Icon = ({ name }) => html`<svg class="icon" aria-hidden="true"><use href="#ico-${name}"></use></svg>`;

// The label disappears in a narrow window; `title` and `aria-label` keep the name.
export function Button({ label, icon, kind, ...rest }) {
  return html`
    <button type="button" class=${classes("btn", kind)} title=${label} aria-label=${label} ...${rest}>
      ${icon && html`<${Icon} name=${icon} />`}
      ${label && html`<span class="label">${label}</span>`}
    </button>`;
}

export function IconButton({ icon, title, kind, ...rest }) {
  return html`<button type="button" class=${classes("btn icon-only", kind)} title=${title} aria-label=${title} ...${rest}><${Icon} name=${icon} /></button>`;
}

export function Select({ label, options, value, onPick, ...rest }) {
  return html`
    <select class="select" aria-label=${label} value=${value} onChange=${(e) => onPick(e.currentTarget.value)} ...${rest}>
      ${options.map(([id, text]) => html`<option key=${id} value=${id}>${text}</option>`)}
    </select>`;
}

export function Check({ label, onPick, ...input }) {
  return html`<label class="check"><input type="checkbox" ...${input} onChange=${(e) => onPick(e.currentTarget.checked)} /><span>${label}</span></label>`;
}

// One value among a few, always visible.
export function Choice({ label, options, value, onPick }) {
  return html`
    <div class="choice" role="group" aria-label=${label}>
      ${options.map(([id, text]) => html`<button key=${id} type="button" aria-pressed=${id === value} onClick=${() => onPick(id)}>${text}</button>`)}
    </div>`;
}

const ARROWS = { ArrowRight: 1, ArrowLeft: -1 };

// Only the current tab is reached with Tab; the arrows move between them.
export function Tabs({ name, label, kind, tabs, value, onPick }) {
  const onKeyDown = (e) => {
    const step = ARROWS[e.key];
    if (!step) return;
    e.preventDefault();
    const at = tabs.findIndex((t) => t.id === value);
    const next = tabs[(at + step + tabs.length) % tabs.length].id;
    onPick(next);
    document.getElementById(`${name}-${next}`)?.focus();
  };
  return html`
    <div class=${classes("tabs", kind)} role="tablist" aria-label=${label} onKeyDown=${onKeyDown}>
      ${tabs.map(
        (tab) => html`
          <button key=${tab.id} id="${name}-${tab.id}" type="button" role="tab" title=${tab.label} aria-label=${tab.label} aria-selected=${tab.id === value} aria-controls="${name}-panel" tabindex=${tab.id === value ? 0 : -1} onClick=${() => onPick(tab.id)}>
            ${tab.icon && html`<${Icon} name=${tab.icon} />`}
            <span class="label">${tab.label}</span>
            ${tab.count !== undefined && html`<span class="count">${tab.count}</span>`}
          </button>`,
      )}
    </div>`;
}

export function Panel({ title, note, actions, kind, children }) {
  return html`
    <section class=${classes("panel", kind)}>
      <header class="panel-head">
        <div class="panel-title"><h2>${title}</h2>${note && html`<p class="muted">${note}</p>`}</div>
        ${actions && html`<div class="actions">${actions}</div>`}
      </header>
      ${children}
    </section>`;
}

export const Empty = ({ children }) => html`<div class="empty">${children}</div>`;

// Columns: { title, cell, num, minor }. Minor columns go first when the window is narrow.
export function Table({ label, columns, rows, rowKey }) {
  const kind = (c) => classes(c.num && "num", c.minor && "minor");
  return html`
    <table class="table" aria-label=${label}>
      <thead><tr>${columns.map((c) => html`<th key=${c.title} class=${kind(c)} title=${c.hint}>${c.title}</th>`)}</tr></thead>
      <tbody>
        ${rows.map((row, i) => html`<tr key=${rowKey?.(row) ?? i}>${columns.map((c) => html`<td key=${c.title} class=${kind(c)}>${c.cell(row)}</td>`)}</tr>`)}
      </tbody>
    </table>`;
}

// Figures side by side; the last line is always filled, whatever the width.
export function Figures({ items }) {
  return html`
    <dl class="figures">
      ${items.map(
        ({ label, value, sub, icon, tone }) => html`
          <div key=${label} class=${tone}>
            <dt>${icon && html`<${Icon} name=${icon} />`}${label}</dt>
            <dd>${value}</dd>
            ${sub && html`<dd class="muted">${sub}</dd>`}
          </div>`,
      )}
    </dl>`;
}

export const Live = ({ label = "En cours" }) => html`<span class="status live"><span class="dot"></span>${label}</span>`;
