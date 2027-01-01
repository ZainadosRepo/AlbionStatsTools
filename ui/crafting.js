// What the crafting form says, before the app computes anything.

export const EMPTY_FORM = Object.freeze({
  name: "",
  quantity: "1",
  sell: "",
  itemValue: "",
  bonus: "18",
  fee: "",
  returnable: "",
  artefacts: "",
  premium: true,
  sellOrder: true,
});

// An empty field is unknown, which is not the same as free.
const given = (text) => String(text).trim() !== "";
const number = (text) => Math.max(0, Number(text) || 0);

export const isBlank = (form) => ["name", "sell", "returnable", "artefacts"].every((field) => !given(form[field]));

// What is still needed for a result that means something.
export function missingInputs(form, recipe = null) {
  const missing = [];
  if (!given(form.sell)) missing.push("le prix de vente");
  if (recipe) {
    if (recipe.ingredients.some((i) => i.isReturnable) && !given(form.returnable)) missing.push("le coût des ressources");
    if (recipe.ingredients.some((i) => !i.isReturnable) && !given(form.artefacts)) missing.push("le coût des artefacts");
  } else if (!given(form.returnable) && !given(form.artefacts)) {
    missing.push("le coût des matériaux");
  }
  if (number(form.fee) > 0 && number(form.itemValue) === 0) missing.push("la valeur de l'objet, pour la taxe de station");
  return missing;
}

export function craftingInput(form) {
  const material = (name, price, isReturnable) => ({ name, quantityPerItem: 1, unitPrice: number(price), isReturnable });
  return {
    itemName: form.name.trim() || "Objet",
    craftQuantity: Math.max(1, Math.round(number(form.quantity))),
    sellUnitPrice: number(form.sell),
    itemValue: number(form.itemValue),
    productionBonusPercent: number(form.bonus),
    usageFeePer100Nutrition: number(form.fee),
    isPremium: form.premium,
    isSellOrder: form.sellOrder,
    materials: [material("Ressources", form.returnable, true), material("Artefacts", form.artefacts, false)],
  };
}
