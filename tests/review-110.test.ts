import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { bgMayOpen, bgSource, bgStep, BG_WAIT_MS } from "../src/spotify-choice";
import { holdClose, type BtnPress } from "../src/close-rule";
import { VOICE_LANGS, VOICE_NAMES } from "../src/voice-pick";
import { existsSync } from "node:fs";

const src = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
const m = (playing: boolean, app = "chrome.exe", title = "A") => ({ playing, title, artist: "", app });

test("1: a successful connect or a connected Spotify clears the background wait", () => {
  const s = src("src/spotify-setup.ts");
  expect(s).toMatch(/await invoke\("spotify_login"\);\s*bg = null;/);
  expect(s).toMatch(/listen<\{ connected: boolean \}>\("spotify-status", \(\{ payload \}\) => \{ if \(payload\.connected\) bg = null;/);
  expect(s).toMatch(/on = true; bg = null; view = v;/); // a new view (also the key steps) drops it
});

test("2: the background wait accepts only Spotify or a browser, lasts 3 minutes, and opens only when Mimi is free", () => {
  expect(BG_WAIT_MS).toBe(3 * 60 * 1000);
  for (const a of ["Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "chrome.exe", "MSEdge", "Firefox-308046B0AF4A39CB", "Brave", "opera.exe"]) expect([a, bgSource(m(true, a))]).toEqual([a, true]);
  for (const a of ["vlc.exe", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "PodcastApp", ""]) expect([a, bgSource(m(true, a))]).toEqual([a, false]);
  const bg = { base: m(false), until: 1_000_000 };
  const other = bgStep(bg, m(true, "vlc.exe"), 1000);
  expect(other.go).toBe(false);
  expect(other.bg).not.toBeNull(); // the wait goes on: a video is not the player
  for (const a of ["Arc", "TheBrowser.Browser", "Firefox-308046B0AF4A39CB"]) expect([a, bgSource(m(true, a))]).toEqual([a, true]);
  for (const a of ["search.exe", "march.exe"]) expect([a, bgSource(m(true, a))]).toEqual([a, false]);
  expect(src("src/spotify-setup.ts")).toMatch(/if \(r\.go\) \{ close\(\); bg = null; hooks\.player\(\); \}/);
  expect(bgStep(bg, m(true, "chrome.exe", "B"), 1000)).toEqual({ bg: null, go: true });
  const free = { open: false, tucked: false, ring: false, fullscreen: false };
  expect(bgMayOpen(free)).toBe(true);
  for (const k of ["open", "tucked", "ring", "fullscreen"] as const) expect([k, bgMayOpen({ ...free, [k]: true })]).toEqual([k, false]);
  const s = src("src/spotify-setup.ts");
  expect(s).toMatch(/await invoke<boolean>\("is_fullscreen"\)\) === true/);
  expect(s).toMatch(/bgMayOpen\(\{ open: S\.open \|\| on, tucked: S\.tucked, ring: S\.mode === "ring", fullscreen \}\)/);
  expect(src("src/main.ts")).toMatch(/if \(S\.open && next !== "spsetup"\) spsetup\.cancelBg\(\)/); // another section cancels it
  expect(src("src-tauri/src/lib.rs")).toContain("system::is_fullscreen");
});

test("3: hold is reset with the timers, and a held scene is never marked seen", () => {
  const k = src("src/kiln.ts");
  expect(k).toMatch(/function clearTimers\(\) \{[^}]*arming = false; hold = false;/);
  expect(k).toMatch(/function markSeen\(\) \{ if \(!pend\.length \|\| cov \|\| hold\) return;/);
});

test("5/6: the close rule holds a click back only after a press that changed the panel, or on the same spot", () => {
  const btn: BtnPress = { t: 1000, x: 100, y: 100, mode: "spsetup", w: "450px", h: "202px" };
  const same = { mode: "spsetup", w: "450px", h: "202px" };
  expect(holdClose(btn, { t: 1120, x: 300, y: 300 }, { ...same, h: "150px" })).toBe(true); // the panel shrank: the double click's second click
  expect(holdClose(btn, { t: 1120, x: 300, y: 300 }, { ...same, mode: "home" })).toBe(true); // the view changed
  expect(holdClose(btn, { t: 1120, x: 105, y: 98 }, same)).toBe(true); // a double click on the same spot
  expect(holdClose(btn, { t: 1300, x: 300, y: 300 }, same)).toBe(false); // Play/Pause or Stop, then a quick close elsewhere: at once
  expect(holdClose(btn, { t: 1800, x: 105, y: 98 }, { ...same, h: "150px" })).toBe(false); // later than 700 ms
  expect(holdClose(null, { t: 1, x: 0, y: 0 }, same)).toBe(false);
  expect(src("src/gesture.ts")).toMatch(/!holdClose\(S\.btn, \{ t: d\.t, x: d\.x, y: d\.y \}, panelNow\(\)\)/);
});

test("7: the voice gate needs all 15 clips and no old clip; no Kokoro text is left in the code or the notes", () => {
  const v = src("tests/voice.test.ts");
  expect(v).toMatch(/RELEASE=1: all 15 voice clips exist/);
  expect(VOICE_LANGS.length * VOICE_NAMES.length).toBe(15);
  expect(src("package.json")).toContain('"check:release": "RELEASE=1 bun test tests/voice.test.ts"');
  for (const f of ["src-tauri/src/greeting.rs", "README.md", "RELEASE-NOTES-1.1.0.md"]) expect([f, /kokoro/i.test(src(f))]).toEqual([f, false]);
  expect(src("RELEASE-NOTES-1.1.0.md")).not.toMatch(/sign in through your browser/i);
  // once the new clips are complete, the old Kokoro clips must be gone
  const pub = (p: string) => existsSync(new URL("../public/" + p, import.meta.url));
  if (VOICE_LANGS.every((l) => VOICE_NAMES.every((n) => pub("voice/" + l + "/" + n + ".mp3")))) for (const n of VOICE_NAMES) expect([n, pub("voice/" + n + ".mp3")]).toEqual([n, false]);
});
