import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { arrived, backOf, isSpotifyApp, showPlayerKey, tileTarget, type Media } from "../src/spotify-choice";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";
import { az } from "../src/i18n/az";

const read = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
const m = (app: string, playing = true, title = "Song"): Media => ({ title, artist: "A", app, playing });

test("the tile: a key connection is untouched; otherwise the choice, or the music card when Spotify itself plays", () => {
  for (const media of [null, m("Spotify.exe"), m("msedge.exe"), m("Spotify.exe", false)]) expect(tileTarget(true, media)).toBe("player");
  expect(tileTarget(false, null)).toBe("choice");
  expect(tileTarget(false, m("msedge.exe"))).toBe("choice"); // a browser session is never called Spotify
  expect(tileTarget(false, m("Spotify.exe", false))).toBe("choice");
  expect(tileTarget(false, m("Spotify.exe"))).toBe("card");
  expect(isSpotifyApp(m("chrome.exe"))).toBe(false);
});

test("the choice shows a way to the player while something plays (any app)", () => {
  expect(showPlayerKey(null)).toBe(false);
  expect(showPlayerKey(m("msedge.exe", false))).toBe(false);
  expect(showPlayerKey(m("msedge.exe"))).toBe(true);
});

test("waiting: only a session that starts playing after the tap moves to the player", () => {
  expect(arrived(null, null)).toBe(false);
  expect(arrived(null, m("msedge.exe", false))).toBe(false);
  expect(arrived(null, m("msedge.exe"))).toBe(true);
  expect(arrived(m("msedge.exe", false), m("msedge.exe"))).toBe(true);
  const playing = m("vlc.exe");
  expect(arrived(playing, { ...playing })).toBe(false); // the same song that already played: keep waiting
  expect(arrived(playing, { ...playing, position: 5 } as Media)).toBe(false);
  expect(arrived(playing, m("msedge.exe", true, "Other"))).toBe(true); // a new session
  expect(arrived(playing, { ...playing, playing: false })).toBe(false);
});

test("back: from the waiting line and from key steps opened in the panel it returns to the choice; else it closes", () => {
  expect(backOf("choice", false)).toBe("close");
  expect(backOf("wait", true)).toBe("choice");
  expect(backOf("steps", true)).toBe("choice");
  expect(backOf("steps", false)).toBe("close"); // the tray, the Connect key and Settings open the steps directly
});

test("the panel: three views, waiting only moves the owner who is still waiting, Back and Open again always work", () => {
  const s = read("src/spotify-setup.ts");
  expect(s).toMatch(/export function mediaChanged\(m: Media\) \{\s*if \(!on\) \{[\s\S]*?\n  \}\s*if \(view === "wait"\) \{\s*const r = waitStep\(base, m\);\s*base = r\.base;\s*if \(r\.go\) \{ close\(\); bg = null; hooks\.player\(\); \}/); // the wait ends only for the owner who is still waiting
  expect(s).toMatch(/\$\("#ss-again"\)\.addEventListener\("click", \(\) => void openWeb\(\)\)/);
  expect(s).toMatch(/if \(backOf\(view, fromChoice\) === "close"\) return close\(\);/);
  expect(s).toMatch(/catch \(e\) \{\s*say\(\(\) => te\(e\)/); // an honest error stays on the screen
  expect(s).toMatch(/finally \{ opening = false; \}/); // never stuck
  expect(s).not.toMatch(/setTimeout|setInterval/); // no timer: nothing waits forever or ends by itself
  const main = read("src/main.ts");
  expect(main).toContain("spsetup.mediaChanged(S.media)");
  expect(main).toMatch(/tileTarget\(spotify\.connected\(\), S\.media\)/);
  expect(main).toMatch(/key === "#ss-back" && spsetup\.inner\(\)\) return;/);
  const html = read("index.html");
  for (const id of ["ss-choice", "ss-wait", "ss-keybox", "ss-web", "ss-key", "ss-play", "ss-again", "ss-back"]) expect(html).toContain('id="' + id + '"');
  expect(html).toMatch(/id="ss-web" class="ss-opt main"/); // the main (amber) key is the browser one
});

test("the address is fixed in Rust; the page can never pass its own", () => {
  const rs = read("src-tauri/src/spotify.rs");
  expect(rs).toContain('pub const WEB_PLAYER_URL: &str = "https://open.spotify.com/";');
  expect(rs).toMatch(/pub fn spotify_web_open\(app: AppHandle\) -> Result<\(\), String> \{[\s\S]*?open_url\(WEB_PLAYER_URL, None::<&str>\)/); // no argument but the app handle
  expect(read("src-tauri/src/lib.rs")).toContain("spotify::spotify_web_open,");
  for (const f of ["src/spotify-setup.ts", "src/settings.ts"]) for (const mm of read(f).matchAll(/invoke(?:<[^>]*>)?\(\s*"spotify_web_open"([^)]*)\)/g)) expect([f, mm[1]]).toEqual([f, ""]);
  const all = ["src/spotify-setup.ts", "src/settings.ts", "src/main.ts", "src/spotify-choice.ts", "src/spotify.ts"].map(read).join("\n");
  expect(all).not.toMatch(/["'`]https?:\/\/open\.spotify/); // no address string in the page code: it is only in Rust
  expect(read("src-tauri/capabilities/default.json")).not.toMatch(/opener/); // no wider capability for the page
});

test("Settings: the same two ways when not connected; the key part is marked Advanced; connected stays Disconnect", () => {
  const s = read("src/settings.ts"), html = read("index.html");
  expect(s).toMatch(/spBtn\.textContent = spotOn \? t\("set\.disconnect"\) : t\("ssu\.web"\)/);
  expect(s).toMatch(/spKeyRow\.hidden = spotOn/);
  expect(s).toMatch(/if \(spotOn\) \{ invoke\("spotify_logout"\)/);
  expect(s).toMatch(/invoke\("spotify_logout"\)\.catch\(\(e\) => \{ spNote = \{ err: String\(e\) \}; paint\(\); \}\)/); // a failed sign-out shows
  expect(s).toMatch(/spState\.textContent = spNote \?/); // also while still connected
  expect(html).toContain('data-i18n="set.sp_key_btn"');
  for (const d of [en, ru, az] as Record<string, string>[]) {
    expect(d["set.sp_key_sub"]).toBeTruthy();
    for (const k of ["ssu.web", "ssu.web_sub", "ssu.key", "ssu.key_sub", "ssu.wait", "ssu.again", "ssu.to_player", "ssu.press_play"]) expect([k, (d[k] ?? "").length > 3]).toEqual([k, true]);
  }
  expect(en["set.sp_key_sub"]).toMatch(/^Advanced/);
  expect(en["ssu.key_sub"]).toBe("Adds likes, playlists, queue and devices. Needs Premium.");
  expect(en["ssu.wait"]).toBe("Press play in Spotify. I'll take it from here.");
});

test("without a key the card shows no like, shuffle, repeat, Up next and no Connect key; amber everywhere", () => {
  const s = read("src/spotify.ts");
  expect(read("index.html")).not.toContain('id="sp-connect"');
  expect(s).not.toMatch(/connectBtn|sp-connect|"kc"/);
  expect(s).toMatch(/const extras = isSpotify && status\.connected;[\s\S]*?row\.style\.display = extras \? "flex" : "none"/);
  expect(read("src/styles/music.css")).not.toMatch(/sp-connect|\.kc/);
  expect(read("src/consts.ts")).toMatch(/spsetup: \{[^}]*accent: "#FFB020"/); // the focus rings, the lamp and the badges follow the amber accent
  expect(read("src/styles.css")).not.toMatch(/\.ss-steps li::before[\s\S]{0,260}#1ED760/);
  expect(read("src/styles/spot.css")).not.toMatch(/1ED760/);
  expect(read("src/styles.css")).toMatch(/#ss-msg:empty \{ display: none; \}/); // no empty strip under the waiting line
  expect(read("src/spotify-setup.ts")).toMatch(/Math\.max\(view === "steps" \? MIN_H : MIN_H_SHORT,/);
  expect(s).toMatch(/for \(const el of \[like, shuffle, repeat, more\]\) el\.style\.display = status\.connected \? "" : "none"/);
  expect(s).toMatch(/panel\.style\.display = open && status\.connected && isSpotify/);
});
