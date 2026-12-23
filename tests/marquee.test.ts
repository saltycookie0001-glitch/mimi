import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { PASSES, plan } from "../src/marquee-util";

test("the marquee plans a slide only for a text that does not fit", () => {
  expect(plan(100, 115)).toBeNull();
  expect(plan(117, 115)).toBeNull(); // 2 px of slack
  expect(plan(215, 115)).toEqual({ shift: 114, dur: 6.1 });
  expect(PASSES).toBe(2);
});

test("no marquee animation runs for ever: two passes, then it rests (strip.css, home.css)", () => {
  for (const f of ["strip.css", "home.css"]) {
    const css = readFileSync(new URL("../src/styles/" + f, import.meta.url), "utf8");
    for (const m of css.matchAll(/animation:\s*nmarq[^;}]*/g)) {
      expect(m[0]).not.toContain("infinite");
      expect(m[0]).toMatch(/\s2\s+alternate/);
    }
  }
});

test("Previous and Next on the strip also show when the strip has keyboard focus", () => {
  const css = readFileSync(new URL("../src/styles/strip.css", import.meta.url), "utf8");
  expect(css).toMatch(/#mini\[data-kind="music"\]:focus-within \.sk:not\(\.main\)\s*\{\s*display: grid/);
});

test("a sung line on the strip never slides (strip.ts), and the alarm panel's tallest state fits the 380 px window", () => {
  const strip = readFileSync(new URL("../src/strip.ts", import.meta.url), "utf8");
  expect(strip).toMatch(/if \(!isLyric\(\)\) marquee\.replay\(box\)/);
  expect(strip).toMatch(/!isLyric\(\)\) marquee\.replay/);
  const al = readFileSync(new URL("../src/alarm-list.ts", import.meta.url), "utf8");
  const n = (k: string) => Number(new RegExp(k + " = (\\d+)").exec(al)![1]);
  const [top, hero, row, rgap, foot, cal, gap, pad] = ["TOP", "HERO", "ROW", "RGAP", "FOOT", "CAL", "GAP", "PAD"].map(n);
  const most = top + hero + gap + (3 * row + 2 * rgap + gap) + (foot + gap) + gap + cal + pad; // hero, 3 rows, More row, calendar row
  expect(pad).toBe(16);
  expect(most).toBeLessThanOrEqual(368); // the shadow below the island needs the last 12 px
});
