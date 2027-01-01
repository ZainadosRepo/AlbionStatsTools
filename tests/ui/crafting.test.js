import assert from "node:assert/strict";
import test from "node:test";
import { EMPTY_FORM, craftingInput, isBlank, missingInputs } from "../../ui/crafting.js";

const form = (changes) => ({ ...EMPTY_FORM, ...changes });
const recipe = { ingredients: [{ isReturnable: true }, { isReturnable: false }] };

test("an untouched form asks for nothing", () => {
  assert.ok(isBlank(EMPTY_FORM));
  assert.ok(!isBlank(form({ sell: "0" })));
});

test("a field left empty is missing, a typed 0 is not", () => {
  assert.deepEqual(missingInputs(form({ returnable: "100" })), ["le prix de vente"]);
  assert.deepEqual(missingInputs(form({ sell: "500" })), ["le coût des matériaux"]);
  assert.deepEqual(missingInputs(form({ sell: "500", returnable: "0" })), []);
});

test("a recipe needs the cost of each kind of material it uses", () => {
  assert.deepEqual(missingInputs(form({ sell: "500", returnable: "100" }), recipe), ["le coût des artefacts"]);
  assert.deepEqual(missingInputs(form({ sell: "500", returnable: "100" }), { ingredients: [{ isReturnable: true }] }), []);
});

test("a station fee needs the value of the item", () => {
  assert.equal(missingInputs(form({ sell: "500", returnable: "100", fee: "300" })).length, 1);
  assert.deepEqual(missingInputs(form({ sell: "500", returnable: "100", fee: "300", itemValue: "64" })), []);
});

test("craftingInput keeps the numbers in the range the app accepts", () => {
  const input = craftingInput(form({ quantity: "0", sell: "-5", bonus: "47.9", returnable: "100" }));
  assert.equal(input.craftQuantity, 1);
  assert.equal(input.sellUnitPrice, 0);
  assert.equal(input.productionBonusPercent, 47.9);
  assert.deepEqual(input.materials.map((m) => [m.unitPrice, m.isReturnable]), [[100, true], [0, false]]);
});
