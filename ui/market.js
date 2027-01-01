// Market prices of the tracked items or of the session, and the orders seen in game.

import { html, useEffect, useState } from "./vendor/preact.js";
import { Button, Empty, Icon, IconButton, Panel, Select, Table, plural } from "./controls.js";
import { craftItem, regionChanged } from "./craft.js";
import { confirmErase } from "./dialogs.js";
import { collectSessionPriceableItems, computeSessionMarketValue, formatExactInt, formatPercent, parseItemTierAndEnchantment } from "./meter.js";
import { fetchPrices } from "./prices.js";
import { call, change, redraw, saveSettings, toast, ui } from "./store.js";
import { City, ItemName } from "./tables.js";

const REGIONS = [
  ["europe", "Europe"],
  ["west", "Amériques"],
  ["east", "Asie"],
];

const market = {
  rows: [],
  // Quantities of the session when it is on display, null for the tracked items.
  quantities: null,
  loading: false,
  error: null,
};

// Catalogue entries by item, null when it has none.
const items = new Map();

async function describe(id) {
  if (!items.has(id)) {
    const found = await call("search_catalog_items", { query: id, limit: 1 });
    items.set(id, found?.[0]?.uniqueName === id ? found[0] : null);
  }
  return items.get(id);
}

// Names come from the catalogue: a new one may know more of them.
export const forgetItems = () => items.clear();

let request = 0;

async function loadPrices(ids, quantities = null) {
  const asked = ++request;
  Object.assign(market, { rows: [], quantities, loading: ids.length > 0, error: null });
  redraw();
  if (!ids.length) return;
  try {
    const [prices, entries] = await Promise.all([fetchPrices(ids), Promise.all(ids.map(describe))]);
    if (asked !== request) return;
    const byId = new Map(prices.map((p) => [p.itemId, p]));
    market.rows = ids.map((id, i) => ({ itemId: id, bestSellPrice: 0, bestBuyOrder: 0, ...byId.get(id), item: entries[i] }));
  } catch (error) {
    if (asked !== request) return;
    market.error = String(error.message ?? error);
  }
  market.loading = false;
  redraw();
}

const loadTracked = () => loadPrices(ui.settings.trackedItems);

function priceSession(snapshot) {
  const { items: ids, qtyByItem } = collectSessionPriceableItems(snapshot);
  if (ids.length) loadPrices(ids, qtyByItem);
  else toast("Aucun butin ni récolte à valoriser.");
}

function track(item) {
  items.set(item.uniqueName, item);
  saveSettings({ trackedItems: [item.uniqueName, ...ui.settings.trackedItems.filter((id) => id !== item.uniqueName)] });
  loadTracked();
}

function untrack(id) {
  saveSettings({ trackedItems: ui.settings.trackedItems.filter((other) => other !== id) });
  market.rows = market.rows.filter((row) => row.itemId !== id);
}

async function untrackAll() {
  const count = ui.settings.trackedItems.length;
  const sure = await confirmErase("Ne plus suivre aucun objet ?", `${count} ${plural(count, "objet")} ${count > 1 ? "sont retirés" : "est retiré"} de la liste.`, "Tout retirer");
  if (!sure) return;
  saveSettings({ trackedItems: [] });
  loadTracked();
}

async function clearOrders() {
  const sure = await confirmErase("Vider les ordres et ventes ?", "La liste captée dans le jeu est effacée. Vos ordres en jeu ne changent pas.", "Vider");
  if (sure && (await change("clear_market_data"))) toast("Ordres et ventes vidés.");
}

function pickRegion(region) {
  saveSettings({ region });
  regionChanged();
  if (market.rows.length || market.error) loadPrices(market.rows.length ? market.rows.map((r) => r.itemId) : ui.settings.trackedItems, market.quantities);
}

const SEARCH_DELAY_MS = 220;

function Search() {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState(null);
  const text = query.trim();

  useEffect(() => {
    if (text.length < 2) {
      setFound(null);
      return undefined;
    }
    let current = true;
    const timer = setTimeout(async () => {
      const results = await call("search_catalog_items", { query: text, limit: 12 });
      if (current) setFound(results ?? []);
    }, SEARCH_DELAY_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [text]);

  const [open, setOpen] = useState(false);
  useEffect(() => {
    const close = (e) => {
      if (!e.target.closest(".search")) setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, []);

  const pick = (item) => {
    setQuery("");
    setOpen(false);
    track(item);
  };
  const onKeyDown = (e) => {
    if (e.key === "Escape") setOpen(false);
    else if (e.key === "Enter" && found?.length) pick(found[0]);
  };
  return html`
    <div class="search" onKeyDown=${onKeyDown}>
      <span class="input">
        <${Icon} name="search" />
        <input
          type="text"
          value=${query}
          placeholder="Suivre un objet…"
          aria-label="Chercher un objet à suivre"
          spellcheck="false"
          autocomplete="off"
          onFocus=${() => setOpen(true)}
          onInput=${(e) => {
            setQuery(e.currentTarget.value);
            setOpen(true);
          }}
        />
        ${query && html`<${IconButton} icon="close" title="Effacer la recherche" kind="quiet" onClick=${() => setQuery("")} />`}
      </span>
      ${open &&
      found &&
      html`
        <div class="search-results">
          ${found.map(
            (item) => html`
              <button key=${item.uniqueName} type="button" onClick=${() => pick(item)}>
                <${ItemName} id=${item.uniqueName} name=${item.nameFr || item.nameEn || item.uniqueName} slot=${item.slot} note=${parseItemTierAndEnchantment(item.uniqueName).label} />
              </button>`,
          )}
          ${!found.length && html`<p class="muted">Aucun objet trouvé. Le catalogue complet se télécharge dans les réglages.</p>`}
        </div>`}
    </div>`;
}

const price = (value, city) => (value > 0 ? html`<span class="price"><strong>${formatExactInt(value)}</strong><${City} name=${city} /></span>` : "—");

function Spread({ row }) {
  if (!row.bestSellPrice || !row.bestBuyOrder) return "—";
  const sign = row.spreadSilver > 0 ? "+" : "";
  return html`<span class=${row.spreadSilver > 0 ? "heal" : "muted"}>${sign}${formatExactInt(row.spreadSilver)} (${sign}${formatPercent(row.spreadPercent)})</span>`;
}

function craftRow(row) {
  craftItem({ id: row.itemId, name: row.item?.nameFr || row.itemId, price: row.bestSellPrice || row.bestBuyOrder, itemValue: row.item?.itemValue ?? 0 });
}

const priceColumns = (quantities) => [
  { title: "Objet", cell: (r) => html`<${ItemName} id=${r.itemId} name=${r.item?.nameFr || r.itemId} slot=${r.item?.slot} note=${parseItemTierAndEnchantment(r.itemId).label} />` },
  ...(quantities ? [{ title: "Quantité", num: true, cell: (r) => formatExactInt(quantities[r.itemId]) }] : []),
  { title: "En vente dès", num: true, hint: "Ordre de vente le moins cher", cell: (r) => price(r.bestSellPrice, r.bestSellCity) },
  { title: "Acheté jusqu'à", num: true, hint: "Ordre d'achat le plus cher", cell: (r) => price(r.bestBuyOrder, r.bestBuyCity) },
  { title: "Écart", num: true, minor: true, hint: "Entre ces deux prix, avant taxes et transport", cell: (r) => html`<${Spread} row=${r} />` },
  {
    title: "",
    num: true,
    cell: (r) => html`
      <span class="actions">
        <${Button} icon="hammer" label="Fabriquer" title="Calculer la marge de fabrication" onClick=${() => craftRow(r)} />
        ${!quantities && html`<${IconButton} icon="close" title="Ne plus suivre" kind="quiet" onClick=${() => untrack(r.itemId)} />`}
      </span>`,
  },
];

function Prices({ snapshot }) {
  const { rows, quantities, loading, error } = market;
  const tracked = ui.settings.trackedItems;
  let body;
  if (loading) body = html`<${Empty}>Recherche des prix…<//>`;
  else if (error) body = html`<${Empty}>Prix indisponibles : ${error}. Réessayez avec « Actualiser ».<//>`;
  else if (rows.length) body = html`<${Table} label="Prix du marché" columns=${priceColumns(quantities)} rows=${rows} rowKey=${(r) => r.itemId} />`;
  else if (tracked.length) body = html`<${Empty}>${tracked.length} ${plural(tracked.length, "objet")} ${plural(tracked.length, "suivi")}. « Actualiser » cherche ${tracked.length > 1 ? "leurs" : "son"} prix.<//>`;
  else body = html`<${Empty}>Cherchez un objet pour suivre son prix dans chaque ville.<//>`;

  const value = quantities && rows.length ? computeSessionMarketValue(rows, quantities) : null;
  return html`
    <${Panel}
      title="Prix du marché"
      note="Relevés par les joueurs, parfois anciens"
      actions=${html`
        <${Select} label="Serveur" options=${REGIONS} value=${ui.settings.region} onPick=${pickRegion} />
        <${Button} icon="refresh" label="Actualiser" kind="primary" disabled=${loading || !tracked.length} onClick=${loadTracked} />`}
    >
      <div class="toolbar">
        <${Search} />
        <div class="actions">
          <${Button} icon="loot" label="Valoriser la session" title="Chercher le prix du butin et de la récolte" disabled=${loading} onClick=${() => priceSession(snapshot)} />
          <${Button} icon="trash" label="Tout retirer" kind="erase" title="Ne plus suivre aucun objet" disabled=${!tracked.length} onClick=${untrackAll} />
        </div>
      </div>
      ${value && html`<p class="session-value">Session estimée à <strong>${formatExactInt(value.total)} silver</strong>, d'après ${value.pricedItems} ${plural(value.pricedItems, "objet")} sur ${rows.length} avec un prix.</p>`}
      ${body}
    <//>`;
}

const ORDER_COLUMNS = [
  { title: "Type", cell: (o) => o.kind },
  { title: "Objet", cell: (o) => html`<${ItemName} id=${o.itemUniqueName} name=${o.itemNameFr} note=${parseItemTierAndEnchantment(o.itemUniqueName).label} />` },
  { title: "Quantité", num: true, cell: (o) => formatExactInt(o.amount) },
  { title: "Prix unitaire", num: true, minor: true, cell: (o) => formatExactInt(o.unitPriceSilver) },
  { title: "Total", num: true, cell: (o) => html`<strong>${formatExactInt(o.totalPriceSilver)}</strong>` },
];

function Orders({ snapshot }) {
  const rows = [
    ...snapshot.marketOrders.map((o) => ({ ...o, key: `o${o.id}`, kind: o.isRequest ? "Achat" : "Vente" })),
    ...snapshot.mailNotifications.map((m) => ({ ...m, key: `m${m.mailId}`, kind: "Vendu" })),
  ];
  return html`
    <${Panel} title="Vu en jeu" note="Ordres du marché et courriers de vente" actions=${html`<${Button} icon="trash" label="Vider" kind="erase" disabled=${!rows.length} onClick=${clearOrders} />`}>
      ${rows.length
        ? html`<${Table} label="Ordres et ventes vus en jeu" columns=${ORDER_COLUMNS} rows=${rows} rowKey=${(o) => o.key} />`
        : html`<${Empty}>Ouvrez le marché ou vos courriers en jeu : ce qu'ils affichent s'ajoute ici.<//>`}
    <//>`;
}

export const Market = ({ snapshot }) => html`<${Prices} snapshot=${snapshot} /><${Orders} snapshot=${snapshot} />`;
