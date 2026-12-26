import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { setPref, t, tp, type PluralKey } from "../src/i18n";
import { cleanWorn, earned, find, nextPiece, NONE, opensKiln, PIECES, pips, rewardPiece, unseen, firesText } from "../src/grow-util";
import { hatSVG, pieceSVG } from "../src/grow-art";
import { render, type Ctx, type Phase, type View } from "../src/kiln-view";

const src = (f: string) => readFileSync(new URL("../src/" + f, import.meta.url), "utf8");

test("the piece table: 8 pieces, one id each, rising thresholds, known kinds", () => {
  expect(PIECES.length).toBe(8);
  expect(new Set(PIECES.map((p) => p.id)).size).toBe(8);
  expect(PIECES.map((p) => p.at)).toEqual([1, 3, 5, 7, 9, 13, 18, 25]);
  expect(PIECES.every((p) => ["hat", "glaze", "tint", "mood"].includes(p.kind))).toBe(true);
  expect(PIECES[0]).toEqual({ id: "beret", kind: "hat", at: 1 });
});

test("thresholds: what a counter earns, the next piece, the pips", () => {
  expect(earned(0)).toEqual([]);
  expect(earned(1).map((p) => p.id)).toEqual(["beret"]);
  expect(earned(7).length).toBe(4);
  expect(earned(25).length).toBe(8);
  expect(nextPiece(25)).toBeNull();
  expect(nextPiece(3)!.id).toBe("celadon");
  expect(pips(0)).toEqual({ done: 0, total: 1 });
  expect(pips(4)).toEqual({ done: 1, total: 2 }); // 3 earned, 5 next
  expect(pips(8)).toEqual({ done: 1, total: 2 }); // 7 earned, 9 next
  expect(pips(30)).toBeNull();
});

test("several unseen pieces: the newest plays, none after they are seen", () => {
  const g = { sessions: 9, seen: ["beret"] };
  expect(unseen(g).map((p) => p.id)).toEqual(["wink", "celadon", "blush", "teapot"]);
  expect(rewardPiece(g)!.id).toBe("teapot");
  expect(rewardPiece({ sessions: 9, seen: earned(9).map((p) => p.id) })).toBeNull();
  expect(rewardPiece({ sessions: 0, seen: [] })).toBeNull();
});

test("cleanWorn keeps only known ids of the right kind", () => {
  expect(cleanWorn({ hat: "teapot", glaze: "teapot", tint: "evil\"><x", mood: "wink", extra: "x" })).toEqual({ hat: "teapot", glaze: null, tint: null, mood: "wink" });
  expect(cleanWorn(null)).toEqual(NONE);
  expect(cleanWorn({ hat: 5 })).toEqual(NONE);
  expect(find("nope")).toBeUndefined();
});

const KEYS = ["grow.fires", "grow.welcome", "grow.stars", "grow.days", "grow.quiet_sub"] as const;
test("plurals in en, ru and az (the form follows the number)", () => {
  setPref("en");
  expect(tp("grow.fires" as PluralKey, 1)).toContain("1 more session.");
  expect(tp("grow.fires" as PluralKey, 3)).toContain("3 more sessions");
  setPref("ru");
  const r = [1, 2, 5, 11, 21, 22].map((n) => tp("grow.fires" as PluralKey, n));
  expect(r[0]).toContain("1 "); expect(new Set(r).size).toBeGreaterThan(2);
  expect(r[1]).not.toBe(r[2]); expect(r[3]).toBe(r[2].replace("5", "11")); expect(r[4]).toBe(r[0].replace("1", "21"));
  setPref("az");
  expect(tp("grow.fires" as PluralKey, 2)).toContain("2");
  for (const l of ["en", "ru", "az"] as const) {
    setPref(l);
    for (const k of KEYS) for (const n of [0, 1, 2, 5, 21]) { const s = tp(k as PluralKey, n, { n }); expect(s.length).toBeGreaterThan(0); expect(s).not.toContain("{"); }
  }
  setPref("en");
});

test("every piece has art and a name in en, ru and az; hats have hat art", () => {
  for (const l of ["en", "ru", "az"] as const) { setPref(l); for (const p of PIECES) { expect(t(("grow.p_" + p.id) as never).length).toBeGreaterThan(1); expect(firesText(2)).not.toContain("{"); } }
  setPref("en");
  for (const p of PIECES) { expect(pieceSVG(p.id, true)).toContain("<svg"); expect(pieceSVG(p.id, false)).toContain("<svg"); if (p.kind === "hat") expect(hatSVG(p.id)).toContain("<svg"); }
});

test("the views draw without inline styles, with a label on every key", () => {
  const g = { sessions: 9, welcome: true, worn: { hat: "beret", glaze: null, tint: null, mood: null }, seen: ["beret"] };
  const base: Ctx = { g, phase: "idle", sel: 1, pick: null, fresh: new Set(["wink"]), reward: null, go: true, startMin: 25, streak: 3, stars: 2 };
  const cases: [View, Partial<Ctx>][] = [["kiln", {}], ["kiln", { phase: "fire" }], ["kiln", { phase: "quiet", streak: 0 }], ["kiln", { phase: "all", g: { ...g, sessions: 30 } }],
    ["kiln", { phase: "reward", reward: find("teapot")! }], ["kiln", { phase: "reward", reward: find("teapot")!, go: false }], ["pieces", {}], ["pieces", { sel: -1 }], ["mirror", {}], ["mirror", { pick: "sprout" }]];
  for (const l of ["en", "ru", "az"] as const) {
    setPref(l);
    for (const [v, o] of cases) {
      const out = render(v, { ...base, ...o } as Ctx), all = out.html + out.right;
      expect(all).not.toMatch(/\sstyle=/);
      expect(all).not.toContain("undefined");
      for (const b of all.matchAll(/<button[^>]*>/g)) expect(b[0]).toMatch(/aria-label=|data-act=/);
    }
  }
  setPref("en");
});

test("the rules of the files: no inline style, no blur, no outside styles in kiln code", () => {
  for (const f of ["kiln.ts", "kiln-view.ts", "kiln-art.ts", "grow-art.ts", "grow-look.ts"]) expect([f, /\.style\.(?!setProperty)\w+\s*=|cssText|setAttribute\(["']style/.test(src(f))]).toEqual([f, false]);
  expect(src("../index.html")).not.toContain('style="');
  for (const f of ["kiln.ts", "kiln-view.ts", "grow-util.ts", "grow-look.ts", "grow-art.ts", "styles/look.css", "styles/kiln.css", "styles/kiln-reward.css", "../src-tauri/src/grow.rs", "../src-tauri/src/grow_file.rs", "../src-tauri/src/grow_tests.rs", "../src-tauri/src/focus.rs"]) expect([f, src(f).split("\n").length < 310]).toEqual([f, true]);
});

test("the Kiln opens instead of the menu only when closed Mimi is opened", () => {
  const g = { sessions: 9, seen: ["beret"] };
  for (const from of ["idle", "sleep", "mini", "tucked"]) expect([from, opensKiln(from, g)]).toEqual([from, true]);
  for (const from of ["notice", "card", "ring", "home", "settings", "alarms", "kiln", "chew"]) expect([from, opensKiln(from, g)]).toEqual([from, false]);
  expect(opensKiln("idle", { sessions: 9, seen: earned(9).map((p) => p.id) })).toBe(false); // nothing to show
  expect(opensKiln("idle", g, false)).toBe(false); // the counter is not loaded yet
});

test("the earned hat is hidden on the small faces, and stays on the top-bar face of every panel", () => {
  const seasons = src("styles/seasons.css"), look = src("styles/look.css");
  const rule = seasons.split("\n").find((l) => l.includes("#mimi.card .deco") && l.includes("#mimi.gulp .deco")) ?? seasons.slice(seasons.indexOf("#mimi.card .deco"));
  const modes = [...rule.matchAll(/#mimi(\.\w+|\[data-mode="\w+"\]) \.deco/g)].map((m) => m[1]);
  expect(modes.length).toBeGreaterThanOrEqual(6);
  for (const m of modes.filter((x) => x !== ".card")) expect([m, look.includes("#mimi" + m + " > .face-wrap > .hat")]).toEqual([m, true]);
  expect(look).not.toContain("#mimi.card > .face-wrap > .hat, "); // .card is every panel: the approved design shows the hat there
  expect(look).not.toMatch(/#mimi\.card > \.face-wrap > \.hat[^{]*\{[^}]*display: none/);
});

test("the reward does not animate visibility, and the chip and the next piece have roles", () => {
  const css = src("styles/kiln-reward.css").replace(/\/\*[\s\S]*?\*\//g, "");
  const frames = [...css.matchAll(/@keyframes \w+ \{((?:[^{}]|\{[^{}]*\})*)\}/g)];
  expect(frames.length).toBeGreaterThan(10);
  for (const f of frames) expect(f[1]).not.toContain("visibility");
  setPref("en");
  const g = { sessions: 8, welcome: false, worn: NONE, seen: ["beret", "wink", "celadon", "blush"] };
  const out = render("kiln", { g, phase: "idle", sel: 0, pick: null, fresh: new Set(), reward: null, go: false, startMin: 25, streak: 3, stars: 0 });
  expect(out.right).toContain('role="img"');
  expect(out.html).toContain('class="nx" role="group"');
  expect(readFileSync(new URL("../index.html", import.meta.url), "utf8")).toContain('id="kl-live" class="kl-live" role="status" aria-live="polite"');
});

test("English, Russian and Azerbaijani one-piece sentences are natural", () => {
  setPref("en"); expect(tp("grow.quiet_sub" as PluralKey, 1)).toBe("Your piece is here.");
  setPref("ru"); expect(tp("grow.quiet_sub" as PluralKey, 1)).not.toContain("(1)"); expect(t("grow.fired", { n: 3 })).toBe("Обжиг: сессия 3.");
  setPref("az"); expect(t("grow.tryon")).toBe("Geyinib bax"); expect(t("grow.start", { n: 25 })).toBe("25 dəq başla");
  setPref("en");
});
