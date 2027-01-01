import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const css = readFileSync(new URL("../../ui/styles.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const root = css.match(/:root \{([\s\S]*?)\n\}/)[1];
const rules = css.replace(root, "");
const colors = Object.fromEntries([...root.matchAll(/--([\w-]+): (#[0-9a-f]{6});/g)].map((m) => [m[1], m[2]]));
const sizes = Object.fromEntries([...root.matchAll(/--([\w-]+): ([\d.]+)px;/g)].map((m) => [m[1], Number(m[2])]));

// WCAG 2 contrast ratio of two #rrggbb colours.
function ratio(a, b) {
  const luminance = (hex) => {
    const [r, g, blue] = [1, 3, 5].map((i) => {
      const c = parseInt(hex.slice(i, i + 2), 16) / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * blue;
  };
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

function readable(text, backgrounds) {
  for (const background of backgrounds) {
    const value = ratio(colors[text], colors[background]);
    assert.ok(value >= 4.5, `${text} on ${background}: ${value.toFixed(2)}`);
  }
}

test("text is readable on every surface it is put on", () => {
  const surfaces = ["bg", "bar", "panel", "raised", "input"];
  for (const text of ["text", "muted", "accent", "danger"]) readable(text, surfaces);
  for (const text of ["damage", "heal", "overheal", "taken"]) readable(text, ["panel", "raised"]);
  readable("text", ["hover", "accent-soft", "danger-soft", "damage-soft", "heal-soft", "overheal-soft", "taken-soft"]);
  readable("accent", ["accent-soft"]);
  readable("muted", ["accent-soft"]);
  readable("danger", ["danger-soft"]);
  readable("on-accent", ["accent"]);
  readable("on-danger", ["close"]);
});

test("colours and text sizes are only written once, as variables", () => {
  assert.deepEqual(rules.match(/#[0-9a-f]{3,8}\b|rgba?\(/gi), null);
  assert.deepEqual([...rules.matchAll(/font-size: ([^;]+);/g)].map((m) => m[1]).filter((size) => !/^(var\(--\w+\)|inherit)$/.test(size)), []);
});

test("there are five text sizes, none under 11 px", () => {
  const text = ["small", "body", "title", "figure", "hero"];
  assert.equal(new Set([...css.matchAll(/(?:font-size|font): var\(--(\w+)\)/g)].map((m) => m[1])).size, text.length);
  for (const size of text) assert.ok(sizes[size] >= 11, `${size}: ${sizes[size]}`);
});
