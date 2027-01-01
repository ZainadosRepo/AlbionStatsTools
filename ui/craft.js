// Crafting calculator: a form, the recipe it was filled from, and the margin.

import { html } from "./vendor/preact.js";
import { Button, Check, Choice, Empty, Panel } from "./controls.js";
import { EMPTY_FORM, craftingInput, isBlank, missingInputs } from "./crafting.js";
import { ItemImage } from "./images.js";
import { computeRecipeMaterialCosts, formatExactInt, formatPercent } from "./meter.js";
import { fetchPrices } from "./prices.js";
import { call, redraw, toast } from "./store.js";
import { City, silver } from "./tables.js";

const BONUSES = [
  ["0", "0 %"],
  ["18", "18 %"],
  ["47.9", "47,9 %"],
  ["77", "77 %"],
];

const craft = {
  form: { ...EMPTY_FORM },
  // Item the recipe belongs to, as { id, name }.
  item: null,
  recipe: null,
  costs: null,
  pricing: false,
  priceError: null,
  missing: [],
  result: null,
};

let simulation = 0;

async function simulate() {
  const asked = ++simulation;
  craft.missing = missingInputs(craft.form, craft.recipe);
  if (craft.missing.length) craft.result = null;
  redraw();
  if (craft.missing.length) return;
  const result = await call("calculate_crafting", { input: craftingInput(craft.form) });
  if (asked !== simulation) return;
  craft.result = result ?? null;
  redraw();
}

function setField(field, value) {
  craft.form = { ...craft.form, [field]: value };
  // Another name is another item: the recipe no longer applies.
  if (field === "name") {
    pricing++;
    Object.assign(craft, { item: null, recipe: null, costs: null, pricing: false, priceError: null });
  }
  simulate();
}

let pricing = 0;

// A cost with a price missing stays empty rather than too low.
async function priceMaterials() {
  const asked = ++pricing;
  Object.assign(craft, { pricing: true, priceError: null });
  redraw();
  let costs = null;
  let priceError = null;
  try {
    costs = computeRecipeMaterialCosts(craft.recipe, await fetchPrices(craft.recipe.ingredients.map((i) => i.uniqueName), [1, 2]));
  } catch (error) {
    priceError = String(error.message ?? error);
  }
  if (asked !== pricing) return;
  const text = (cost) => (cost === null || cost === undefined ? "" : String(cost));
  Object.assign(craft, { pricing: false, costs, priceError });
  craft.form = { ...craft.form, returnable: text(costs?.returnablePerUnit), artefacts: text(costs?.nonReturnablePerUnit) };
  simulate();
}

export async function craftItem({ id, name, price, itemValue }) {
  const asked = ++pricing;
  craft.form = { ...craft.form, name, sell: price > 0 ? String(Math.round(price)) : "", itemValue: itemValue > 0 ? String(itemValue) : "", returnable: "", artefacts: "" };
  Object.assign(craft, { item: { id, name }, recipe: null, costs: null, pricing: false, priceError: null });
  simulate();
  document.getElementById("craft")?.scrollIntoView({ block: "nearest" });
  const recipe = await call("get_crafting_recipe", { uniqueName: id });
  if (asked !== pricing) return;
  if (!recipe?.ingredients?.length) {
    toast(`Aucune recette connue pour ${name}. Saisissez le coût des matériaux.`);
    return;
  }
  craft.recipe = recipe;
  if (recipe.itemValue > 0) craft.form = { ...craft.form, itemValue: String(recipe.itemValue) };
  await priceMaterials();
}

export function regionChanged() {
  if (craft.recipe) priceMaterials();
}

function Field({ label, field, unit, hint, ...input }) {
  return html`
    <label class="field" title=${hint}>
      <span>${label}</span>
      <span class="input">
        <input type="number" min="0" value=${craft.form[field]} ...${input} onInput=${(e) => setField(field, e.currentTarget.value)} />
        ${unit && html`<span class="muted">${unit}</span>`}
      </span>
    </label>`;
}

function Recipe() {
  const { recipe, costs, pricing: loading, priceError } = craft;
  const lines = costs?.lines ?? recipe.ingredients;
  const unpriced = costs ? costs.lines.filter((l) => !l.unitPrice).length : 0;
  return html`
    <div class="recipe">
      <div class="recipe-head">
        <h3>Recette</h3>
        ${recipe.amountCrafted > 1 && html`<span class="muted">donne ${recipe.amountCrafted} unités</span>`}
        ${recipe.craftingFocus > 0 && html`<span class="muted">${formatExactInt(recipe.craftingFocus)} de focus</span>`}
        <${Button} icon="refresh" label=${loading ? "Recherche…" : "Actualiser les prix"} disabled=${loading} onClick=${priceMaterials} />
      </div>
      <ul>
        ${lines.map(
          (line) => html`
            <li key=${line.uniqueName}>
              <${ItemImage} id=${line.uniqueName} slot="material" kind="small" />
              <span class="recipe-name" title=${line.uniqueName}>${formatExactInt(line.count)} × ${line.nameFr || line.uniqueName}</span>
              ${line.isReturnable ? null : html`<span class="muted">sans retour</span>`}
              ${costs && (line.unitPrice > 0 ? html`<${City} name=${line.city} /><strong class="figure">${formatExactInt(line.linePerCraftedUnit)}</strong>` : html`<span class="warning">prix inconnu</span>`)}
            </li>`,
        )}
      </ul>
      ${unpriced > 0 && html`<p class="warning">${unpriced > 1 ? `${unpriced} matériaux n'ont` : "Un matériau n'a"} pas de prix : le coût concerné reste à saisir.</p>`}
      ${priceError && html`<p class="warning">Prix indisponibles (${priceError}). Saisissez le coût des matériaux.</p>`}
    </div>`;
}

function Result() {
  const { form, missing, result } = craft;
  if (isBlank(form)) return html`<${Empty}>Choisissez « Fabriquer » sur un objet suivi, ou remplissez le formulaire.<//>`;
  if (missing.length) return html`<div class="result incomplete" role="status"><strong>Calcul incomplet</strong><p>Il manque ${missing.join(", ")}.</p></div>`;
  if (!result) return null;
  const profitable = result.totalBatchProfit >= 0;
  const signed = (value) => `${value > 0 ? "+" : ""}${formatExactInt(value)}`;
  const returned = Number(form.returnable) * result.resourceReturnRate;
  const rows = [
    ["Ressources", `${formatPercent(result.resourceReturnRate * 100, 2)} rendues, soit ${silver(returned)}`, Number(form.returnable) - returned],
    ["Artefacts", "sans retour", Number(form.artefacts)],
    ["Taxe de station", Number(form.fee) > 0 ? null : "non saisie, non comptée", result.stationFeePerItem],
    ["Taxes du marché", formatPercent(result.marketTaxRate * 100), result.marketFeePerItem],
  ];
  return html`
    <div class=${profitable ? "result profit" : "result loss"}>
      <div class="result-head" role="status">
        <span class="muted">${profitable ? "Bénéfice" : "Perte"} pour ${formatExactInt(result.craftQuantity)}</span>
        <strong class="result-value">${signed(result.totalBatchProfit)} silver</strong>
        <span class="muted">${signed(result.netProfitPerItem)} par unité, marge de ${formatPercent(result.marginPercent)}</span>
      </div>
      <table class="table ledger" aria-label="Détail par unité">
        <tbody>
          ${rows.map(([label, note, value]) => html`<tr key=${label}><td>${label}${note && html` <span class="muted">${note}</span>`}</td><td class="num">${formatExactInt(value)}</td></tr>`)}
          <tr class="total"><td>Coût par unité</td><td class="num">${formatExactInt(result.totalCostPerItem)}</td></tr>
          <tr><td>Prix de vente par unité</td><td class="num">${formatExactInt(Number(form.sell))}</td></tr>
        </tbody>
      </table>
    </div>`;
}

export function Craft() {
  const { form, recipe } = craft;
  const bonus = BONUSES.find(([value]) => Number(value) === Number(form.bonus))?.[0];
  return html`
    <${Panel} title="Artisanat" note="Ce que rapporte un objet fabriqué puis vendu">
      <div id="craft" class="form">
        <label class="field wide">
          <span>Objet fabriqué</span>
          <span class="input"><input type="text" value=${form.name} onInput=${(e) => setField("name", e.currentTarget.value)} /></span>
        </label>
        <${Field} label="Quantité" field="quantity" min="1" max="9999" />
        <${Field} label="Prix de vente par unité" field="sell" unit="silver" />
        <div class="field wide">
          <span>Bonus de production</span>
          <div class="bonus">
            <${Choice} label="Bonus de production courant" options=${BONUSES} value=${bonus} onPick=${(value) => setField("bonus", value)} />
            <span class="input"><input type="number" min="0" max="200" step="0.1" aria-label="Bonus de production" value=${form.bonus} onInput=${(e) => setField("bonus", e.currentTarget.value)} /><span class="muted">%</span></span>
          </div>
          <small class="muted">18 % : cité royale. 47,9 % : focus sans spécialité. 77 % : cité spécialisée et focus.</small>
        </div>
        <${Field} label="Ressources par unité" field="returnable" unit="silver" hint="Matériaux dont une part est rendue" />
        <${Field} label="Artefacts par unité" field="artefacts" unit="silver" hint="Matériaux jamais rendus" />
        <${Field} label="Taxe de station" field="fee" unit="pour 100" hint="Silver pour 100 de nutrition, affiché à la station" />
        <${Field} label="Valeur de l'objet" field="itemValue" hint="Valeur interne de l'objet : la nutrition consommée vaut 0,1125 fois cette valeur" />
        <div class="checks wide">
          <${Check} label="Premium (taxe de 4 % au lieu de 8 %)" checked=${form.premium} onPick=${(premium) => setField("premium", premium)} />
          <${Check} label="Ordre de vente (2,5 % de frais)" checked=${form.sellOrder} onPick=${(sellOrder) => setField("sellOrder", sellOrder)} />
        </div>
      </div>
      ${recipe && html`<${Recipe} />`}
      <${Result} />
    <//>`;
}
