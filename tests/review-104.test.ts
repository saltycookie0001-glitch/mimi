import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { arrived, bgStep, BG_WAIT_MS, waitStep, showPlayerKey, type Media } from "../src/spotify-choice";
import { route } from "../src/ask-route";
import { Chat } from "../src/ask-chat";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";
import { az } from "../src/i18n/az";

const src = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
const m = (playing: boolean, title = "Song"): Media => ({ title, artist: "A", app: "Spotify.exe", playing });
const now = Date.UTC(2026, 11, 24, 8, 0);

test("M1: waiting, a paused session is the new baseline, so resuming the same song ends the wait", () => {
  let base: Media = m(true); // the song played when the owner tapped
  expect(arrived(base, m(true))).toBe(false); // the old code: the same song never ends the wait
  let r = waitStep(base, m(false)); // the owner pauses
  expect([r.go, r.base?.playing]).toEqual([false, false]);
  base = r.base;
  r = waitStep(base, m(true)); // and plays the same song again
  expect(r.go).toBe(true);
  r = waitStep(m(true), m(true)); // nothing changed: keep waiting
  expect(r.go).toBe(false);
  expect(waitStep(m(true), null).base).toBeNull(); // the session is gone: anything that plays counts
  expect(src("src/spotify-setup.ts")).toMatch(/waitStep\(base, m\)[\s\S]*?base = r\.base/);
});

test("M2: on the choice, the way to the player follows the media session both ways", () => {
  expect([showPlayerKey(m(true)), showPlayerKey(m(false)), showPlayerKey(null)]).toEqual([true, false, false]);
  const s = src("src/spotify-setup.ts");
  expect(s).toMatch(/view === "choice"\) \{\s*const show = showPlayerKey\(m\);\s*if \(playKey\.hidden === show\) \{ playKey\.hidden = !show; hooks\.layout\(\); \}/);
});

test("L1: after the alarm is gone, undo and cancel are answered locally and the card is not active", () => {
  const c = new Chat();
  const t = c.addAct("wake me at 7", { kind: "alarm", h: 7, min: 0, tomorrow: true }, "done");
  t.made = { id: "A", at: 1 };
  expect(t.gone).toBe(false);
  expect(c.dropGone(new Set())).toBe(true);
  expect([t.made, t.gone]).toEqual([null, true]);
  for (const q of ["undo", "cancel", "make it 8", "отмени", "сделай его 8"]) expect([q, route(q, now, "gone")]).toEqual([q, { local: "gone" }]);
  expect(route("undo", now, false)).not.toEqual({ local: "gone" }); // no card: goes on as before
  const ask = src("src/ask.ts");
  expect(ask).toMatch(/return l\.made \? true : l\.gone \? "gone" : false/);
  const view = src("src/ask-view.ts");
  expect(view).toMatch(/tr\.gone \? t\("ask\.gone"\) : tr\.msg/);
  expect(view).toMatch(/tr\.st === "done" && tr\.gone\) \{ dn\.classList\.add\("gone"\)/); // no tick, no Undo
  expect(view).toMatch(/localText = \(why: string\) => \(why === "gone"/);
});

test("L2: Open in browser, then the key steps, before the command returns: no pull back to the waiting view", () => {
  const s = src("src/spotify-setup.ts");
  expect(s).toMatch(/const from = view;\s*try \{\s*await invoke\("spotify_web_open"\);\s*if \(!on \|\| view !== from\) return;/);
});

test("L3 and L4: Settings shows a login error in the visible row; the hint is a text key, cleared when Settings opens", () => {
  const s = src("src/settings.ts");
  expect(s).toMatch(/invoke\("spotify_login"\)\.catch\(\(e\) => \{ spNote = \{ err: String\(e\) \}; paint\(\); \}\)/);
  expect(s).toMatch(/listen<string>\("spotify-error", \(\{ payload \}\) => \{ if \(!spotOn\) \{ spNote = \{ err: String\(payload\) \}/);
  expect(s).toMatch(/spNote = \{ key: "ssu\.press_play" \}/); // the key, not the text: it follows the language
  expect(s).not.toMatch(/spMsg = t\(/);
  expect(s).toMatch(/if \(v\) \{ spNote = null; hooks\.open\(\)/);
});

test("texts: AZ and RU wording of the Spotify choice", () => {
  expect(az["ssu.key"]).toBe("Tərtibatçı açarı ilə qoşul");
  expect(az["set.sp_key"]).toBe("Tərtibatçı açarı");
  expect(az["set.sp_key_sub"].startsWith("Qabaqcıl:")).toBe(true);
  expect(az["ssu.wait"]).toBe("Spotify-da mahnını işə salın. Qalanını mən edəcəyəm.");
  expect(az["ssu.press_play"]).toBe("Spotify-da mahnını işə salın.");
  expect(ru["ssu.wait"]).toBe("Включи музыку в Spotify. Остальное сделаю я.");
  expect(ru["ssu.press_play"]).toBe("Включи музыку в Spotify.");
  expect(ru["ssu.wait"]).not.toContain("Играть");
  expect(en["ssu.press_play"]).toBe("Press play in Spotify.");
});

test("closing Mimi while waiting keeps the wait for 3 minutes, then it ends; a playing session ends it at once", () => {
  const m = (playing: boolean, title = "A"): Media => ({ playing, title, artist: "", app: "chrome.exe" });
  const base = m(false);
  const bg = { base, until: 1000 + BG_WAIT_MS };
  expect(bgStep(null, m(true), 1000)).toEqual({ bg: null, go: false });
  expect(bgStep(bg, m(true, "B"), 5000).go).toBe(true);
  expect(bgStep(bg, m(true, "B"), 5000).bg).toBeNull();
  expect(bgStep(bg, m(false), 5000)).toEqual({ bg: { base: m(false), until: bg.until }, go: false });
  expect(bgStep(bg, m(true, "B"), bg.until + 1)).toEqual({ bg: null, go: false });
});
