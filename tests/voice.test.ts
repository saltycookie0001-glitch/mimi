import { expect, test } from "bun:test";
import { existsSync, readFileSync, statSync } from "node:fs";
import { VOICE_LANGS, VOICE_NAMES, voiceFiles, voiceName } from "../src/voice-pick";

const pub = (p: string) => new URL("../public/" + p, import.meta.url);

test("the line follows the time of day; the intro is only for the first start", () => {
  expect(voiceName("intro", 9)).toBe("intro");
  expect([0, 4].map((h) => voiceName("hello", h))).toEqual(["hi", "hi"]);
  expect([5, 11].map((h) => voiceName("hello", h))).toEqual(["morning", "morning"]);
  expect([12, 16].map((h) => voiceName("hello", h))).toEqual(["afternoon", "afternoon"]);
  expect([17, 23].map((h) => voiceName("hello", h))).toEqual(["evening", "evening"]);
});

test("the clip is in the language of the app; every language plays only its own clip", () => {
  expect(voiceFiles("ru", "hello", 9)).toEqual(["/voice/ru/morning.mp3"]);
  expect(voiceFiles("az", "intro", 9)).toEqual(["/voice/az/intro.mp3"]);
  expect(voiceFiles("en", "hello", 13)).toEqual(["/voice/en/afternoon.mp3"]);
  expect(voiceFiles("en", "intro", 3)).toEqual(["/voice/en/intro.mp3"]);
  for (const l of ["", "de", "RU", "ru-RU", "../x"]) expect(voiceFiles(l, "hello", 9)).toEqual([]); // an unknown language plays nothing
  for (const l of ["en", "ru", "az"]) for (let h = 0; h < 24; h++) for (const k of ["intro", "hello"]) expect(voiceFiles(l, k, h).every((f) => f.startsWith("/voice/" + l + "/"))).toBe(true);
});

test("all 15 clips (3 languages x 5) exist, are real files, and no old clip is left", () => {
  for (const l of VOICE_LANGS) for (const n of VOICE_NAMES) {
    const f = pub("voice/" + l + "/" + n + ".mp3");
    expect([l + "/" + n, existsSync(f) && statSync(f).size > 1000]).toEqual([l + "/" + n, true]);
  }
  for (const n of VOICE_NAMES) expect(["old " + n, existsSync(pub("voice/" + n + ".mp3"))]).toEqual(["old " + n, false]);
});

test("the CSP lets the page play the clips (media-src 'self') and the clips ship in the build", () => {
  const conf = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  expect(conf.app.security.csp).toMatch(/media-src 'self'/);
  expect(readFileSync(new URL("../src/voice.ts", import.meta.url), "utf8")).toContain("voiceFiles(lang(), kind");
});

test("the greeting waits for the language and plays nothing when no clip loads", () => {
  const v = readFileSync(new URL("../src/voice.ts", import.meta.url), "utf8");
  expect(v).toMatch(/Promise\.all\(\[invoke<string \| null>\("greeting"\), langReady\(\)\]\)/);
  expect(v).toMatch(/voiceFiles\(lang\(\), kind, new Date\(\)\.getHours\(\)\)/); // chosen when the clip starts, not before
  expect(v).toMatch(/i >= files\.length\) return talk\(false\)/);
  expect(v).toMatch(/a\.onerror = next/);
  expect(v).toMatch(/a\.onended = a\.onpause = \(\) => talk\(false\)/);
  const boot = readFileSync(new URL("../src/i18n/boot.ts", import.meta.url), "utf8");
  expect(boot).toMatch(/getPref\(\) === "auto" \? Promise\.race\(\[os,/);
});

test("no general autofill: the window setting is off and every text field says autocomplete", () => {
  const conf = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  for (const w of conf.app.windows) expect(w.generalAutofillEnabled).toBe(false); // wry 0.58: ICoreWebView2Settings4::SetIsGeneralAutofillEnabled
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  for (const m of html.matchAll(/<(input|textarea)\b[^>]*>/g)) {
    if (/type="(checkbox|radio|range|button)"/.test(m[0])) continue;
    expect([m[0].slice(0, 60), /autocomplete="(off|new-password)"/.test(m[0])]).toEqual([m[0].slice(0, 60), true]);
  }
});

// Release gate: "bun run check:release" sets RELEASE=1. A normal "bun test" skips this, so work goes on before the clips exist.
test.skipIf(Bun.env.RELEASE !== "1")("RELEASE=1: all 15 voice clips exist (3 languages x 5 names)", () => {
  for (const l of VOICE_LANGS) for (const n of VOICE_NAMES) expect([l + "/" + n, existsSync(pub("voice/" + l + "/" + n + ".mp3"))]).toEqual([l + "/" + n, true]);
});

test("the release gate is wired: package.json has the check:release script", () => {
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  expect(pkg.scripts["check:release"]).toBe("RELEASE=1 bun test tests/voice.test.ts");
});
