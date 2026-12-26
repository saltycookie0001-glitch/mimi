import { expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { ESC_BACK, HOME_BACKS, NO_BACK, SECTIONS } from "../src/back-rule";

const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const srcDir = new URL("../src/", import.meta.url);
const sources = readdirSync(srcDir).filter((f) => f.endsWith(".ts") && f !== "back-rule.ts").map((f) => [f, readFileSync(new URL(f, srcDir), "utf8")] as const);
/** The markup of one panel: from its opening tag to the next top-level panel. */
const panelHtml = (id: string) => {
  const start = html.indexOf(`<div id="${id}" class="panel`);
  expect(start).toBeGreaterThan(-1);
  const next = html.indexOf('class="panel', start + 20);
  return html.slice(start, next < 0 ? undefined : next);
};
const keyTag = (panel: string, key: string) => {
  const id = key.match(/#([a-z-]+)$/)?.[1];
  const cls = key.match(/\.([a-z-]+)$/)?.[1];
  const re = id ? new RegExp(`<button id="${id}" class="rk"[^>]*>`) : new RegExp(`<button class="rk ${cls}"[^>]*>`, "g");
  return panelHtml(panel).match(re);
};

test("every section key is a round rk key with an aria-label and no title", () => {
  for (const s of SECTIONS) {
    const tags = keyTag(s.panel, s.key);
    expect(tags, s.key).not.toBeNull();
    for (const tag of tags!) {
      expect(tag, s.key).toMatch(/aria-label="[^"]+"/);
      expect(tag, s.key).not.toMatch(/ title=/);
    }
  }
});

test("every panel has a back key in the rule, or is on the list of panels without one", () => {
  const panels = [...html.matchAll(/<div id="([a-z-]+)" class="panel/g)].map((m) => m[1]);
  expect(panels.length).toBeGreaterThan(10);
  for (const p of panels) expect(NO_BACK.includes(p) || SECTIONS.some((s) => s.panel === p), p).toBe(true);
  for (const p of NO_BACK) expect(SECTIONS.some((s) => s.panel === p), p + " must not have a back key").toBe(false);
});

test("every back key has a click handler in the sources (an id or a class selector, then addEventListener click)", () => {
  for (const s of SECTIONS) {
    const sel = s.key.split(" ").pop()!; // "#al-back" or ".c-back"
    const re = new RegExp(`["'\`]${sel.replace(".", "\\.")}["'\`]\\)?[^;\\n]{0,40}addEventListener\\("click"`);
    const wired = !!s.home && /querySelectorAll<HTMLElement>\(key\)\) b\.addEventListener\("click"/.test(sources.find(([f]) => f === "main.ts")![1]); // the Home wiring in main.ts
    expect(wired || sources.some(([, text]) => re.test(text)), s.key + " has no click handler").toBe(true);
  }
});

test("every Home back key is wired to the menu pin in main.ts, and Esc reaches the same keys", () => {
  expect(HOME_BACKS.length).toBe(SECTIONS.filter((s) => s.target.startsWith("home") || s.home).length);
  const main = sources.find(([f]) => f === "main.ts")![1];
  expect(main).toContain("HOME_BACKS");
  expect(main).toContain("pressMenuKey(S)");
  for (const s of SECTIONS.filter((x) => x.esc === "own")) {
    // the panel's own Esc handler presses the key (click) and does not close the panel itself
    const owner = sources.filter(([, text]) => text.includes('"Escape"') && text.includes(s.key.split(" ").pop()!));
    if (s.panel === "gcal") expect(sources.find(([f]) => f === "gcal.ts")![1]).toContain("#gc-sback, #gc-fback, #gc-lback, #cl-back");
    else if (s.key !== "#al-eback") expect(owner.length, s.key + " Esc").toBeGreaterThan(0);
  }
});

test("the update panel back key goes Home (the menu pin) and Esc presses it", () => {
  expect(HOME_BACKS.some((b) => b.key === "#upd-back" && !b.parent)).toBe(true);
  expect(ESC_BACK.update).toBe("#upd-back");
  const main = readFileSync(new URL("../src/main.ts", import.meta.url), "utf8");
  expect(main).toMatch(/#home-set, #home-alarm, #home-upnext"\)\) b\.addEventListener\("click", \(\) => \{ opener = b; \}, true\)/); // Back from the update panel (started from the Settings card) returns the focus to the gear
  expect(keyTag("upd", "#upd-back")![0]).toContain('data-i18n-aria="common.back_menu"');
});

test("the music card has a back key in the full card and in the empty card", () => {
  expect(SECTIONS.filter((s) => s.panel === "card").length).toBe(2);
  expect(keyTag("card", "#card .cd-top .c-back")!.length).toBe(2); // the two top bars
});

test("Esc presses the back key of Settings, Spotify setup, Spotify list, Convert, Shelf and the update panel; the card keeps closing Mimi", () => {
  expect(ESC_BACK).toEqual({ spsetup: "#ss-back", spotify: "#sp-back", convert: "#cv-back", shelf: "#sh-back", settings: "#st-back", update: "#upd-back", kiln: "#kl-back" });
  expect(SECTIONS.filter((s) => s.panel === "card").every((s) => s.esc === "closes-mimi")).toBe(true);
});
