import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { setPref, t } from "../src/i18n";
import { parseCommand } from "../src/ask-cmd";

const src = (f: string) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8");

test("no Ask file builds HTML: an answer is text only", () => {
  const files = readdirSync(new URL("../src", import.meta.url)).filter((f) => /^ask.*\.ts$/.test(f));
  expect(files.length).toBeGreaterThanOrEqual(6);
  for (const f of files) expect([f, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|DOMParser|createContextualFragment/.test(src("src/" + f))]).toEqual([f, false]);
});
test("the Ask markup and styles keep the project rules", () => {
  const html = src("index.html"), a = html.indexOf('id="ask"'), panel = html.slice(a, html.indexOf("<!-- screenshot shelf", a));
  expect(panel.length).toBeGreaterThan(500);
  expect(/\sstyle=/.test(panel)).toBe(false); // CSP style-src 'self'
  const css = src("src/styles/ask.css");
  expect(/transition|backdrop-filter|blur\(|corner-shape|drop-shadow/.test(css)).toBe(false);
  const frames = [...css.matchAll(/@keyframes[^{]+\{([\s\S]*?\})\s*\}/g)].map((m) => m[1]);
  expect(frames.length).toBeGreaterThan(0);
  for (const f of frames) expect(f.match(/[a-z-]+(?=\s*:)/g)!.every((p) => ["opacity", "transform"].includes(p))).toBe(true);
  expect(css).toContain("prefers-reduced-motion");
});
test("Ask files stay under about 300 lines", () => {
  for (const f of readdirSync(new URL("../src", import.meta.url)).filter((f) => /^ask.*\.ts$/.test(f))) expect([f, src("src/" + f).split("\n").length < 300]).toEqual([f, true]);
});
test("the three examples are in every language; two are commands, one is a question; the follow-up chips are questions", () => {
  try {
    for (const l of ["en", "ru", "az"] as const) {
      setPref(l);
      expect([l, parseCommand(t("ask.ex_timer"))]).toEqual([l, { kind: "timer", minutes: 25 }]);
      expect([l, parseCommand(t("ask.ex_alarm"))]).toEqual([l, { kind: "alarm", h: 7, min: 0, tomorrow: false }]);
      expect([l, parseCommand(t("ask.ex_vpn"))]).toEqual([l, null]);
      for (const k of ["ask.chip_simpler", "ask.chip_example"] as const) expect([l, k, parseCommand(t(k))]).toEqual([l, k, null]);
    }
  } finally { setPref("en"); }
});
