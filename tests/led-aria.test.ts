import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";

const src = (f: string) => readFileSync(new URL("../src/" + f, import.meta.url), "utf8");

test("LED windows and the buttons around them have a text label (the dots alone read as \"1109\")", () => {
  expect(src("led.ts")).toMatch(/setAttribute\("role", "img"\)[\s\S]{0,200}setAttribute\("aria-label", text\)/);
  expect(src("alarm-list.ts")).toMatch(/hOpen\.setAttribute\("aria-label", `\$\{clock\(a\.at\)\} \$\{a\.label\}`\)/); // the hero button: time and name
  expect(src("home-next.ts")).toMatch(/card\.setAttribute\("aria-label"/); // the Next alarm card
  expect(src("alarm.ts")).toMatch(/rTime\.setAttribute\("aria-label", clock\(ringing\.at\)\)/); // the ring time, with AM or PM
  expect(src("strip.ts")).toMatch(/right\.setAttribute\("aria-label", r\)/); // the timer LED on the strip
});
