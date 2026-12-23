import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { monoParts } from "../src/mono";

test("mono keeps every space around the digit runs", () => {
  for (const s of ["in 17 min", "через 7 мин", "7 dəq sonra", "5 armed", "Mon, 3 Jan 07:30", " 5 "]) expect(monoParts(s).join("")).toBe(s);
  expect(monoParts("in 17 min")).toEqual(["in ", "17", " min"]);
});

test("boxes that get mono text are not flex or grid boxes (a flex box eats the spaces beside span.n)", () => {
  const css = readFileSync(new URL("../src/styles/alarm-list.css", import.meta.url), "utf8");
  // the hero chips (#al-h-in .al-cb, #al-h-tag .al-tag), the row meta (.al-m) and the armed count (#al-armed) hold mono text
  for (const sel of [".al-cb", ".al-tag", ".al-m", "#al-armed", "#al-h-in", "#al-h-tag"]) {
    for (const m of css.matchAll(/(^|\n)([^{}\n]*)\{([^}]*)\}/g)) {
      const sels = m[2].split(",").map((x) => x.trim());
      if (sels.includes(sel)) expect([sel, /display:\s*(inline-)?(flex|grid)/.test(m[3])]).toEqual([sel, false]);
    }
  }
});
