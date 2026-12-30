// A save must reach the disk before the rename replaces the file (a power cut can else leave an empty file).
// No Rust test can prove a flush, so this reads the sources.
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";

const src = (f: string) => readFileSync(new URL("../src-tauri/src/" + f, import.meta.url), "utf8").replace(/\r\n/g, "\n");

test("every user file is flushed before the rename", () => {
  expect(src("datafile.rs")).toMatch(/pub fn write_synced[^}]*f\.sync_all\(\)\n\}/);
  for (const [f, times] of [["todo_file.rs", 2], ["spotify.rs", 1], ["ask.rs", 1], ["weather.rs", 1], ["alarms.rs", 1], ["focus/file.rs", 1], ["grow_file.rs", 2], ["stats.rs", 1], ["shelf.rs", 1]] as const) {
    const code = src(f).split("#[cfg(test)]")[0];
    expect([f, code.match(/write_synced\(&tmp/g)?.length]).toEqual([f, times]);
    expect([f, /std::fs::write\(&tmp/.test(code)]).toEqual([f, false]);
  }
});
