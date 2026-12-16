import { expect, test } from "bun:test";
import { MAX_MS, SOUNDS, plan, type Name } from "../src/sound-defs";

test("every sound is short, soft and in a pleasant range", () => {
  for (const name of Object.keys(SOUNDS) as Name[]) {
    const notes = plan(name);
    expect(notes.length).toBeGreaterThan(0);
    const end = Math.max(...notes.map((s) => (s.t + s.d) * 1000));
    expect(end).toBeLessThanOrEqual(MAX_MS);
    for (const s of notes) {
      expect(s.g).toBeGreaterThan(0);
      expect(s.g).toBeLessThanOrEqual(1);
      expect(s.d).toBeGreaterThanOrEqual(0.04);
      for (const f of [s.f, s.f2 ?? s.f]) { expect(f).toBeGreaterThanOrEqual(150); expect(f).toBeLessThanOrEqual(3000); }
      expect(["sine", "triangle"]).toContain(s.type);
    }
  }
});

test("all the named sounds exist", () => {
  expect(Object.keys(SOUNDS).sort()).toEqual(["capture", "close", "done", "error", "note", "notice", "open", "pet", "yawn"]);
});
