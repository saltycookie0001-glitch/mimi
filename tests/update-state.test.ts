import { expect, test } from "bun:test";
import { asKind, bowlLevel, doneMode, failKey, gearState, initial, noNumber, panelShown, pillShown, running, step, type Ev, type Upd } from "../src/update-state";
import { pickStrip } from "../src/strip-util";
import { readFileSync } from "node:fs";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";
import { az } from "../src/i18n/az";
import { KINDS } from "../src/update-state";

const run = (evs: Ev[], from: Upd = initial()) => evs.reduce(step, from);
const down = (pct = 0) => run([{ t: "start", version: "1.0.2" }, { t: "progress", pct }]);

test("start opens the panel; the percent moves 0..100", () => {
  const s = down(40);
  expect(s).toMatchObject({ state: "down", pct: 40, version: "1.0.2", panel: true, unknown: false });
  expect(running(s)).toBe(true);
  expect(down(250).pct).toBe(100);
  expect(down(-1).unknown).toBe(true);
});
test("-1 means the size is unknown: no number until a real percent comes", () => {
  const s = run([{ t: "progress", pct: -1 }], down(0));
  expect(s.unknown).toBe(true);
  expect(noNumber(s)).toBe(true);
  expect(noNumber(run([{ t: "progress", pct: 12 }], s))).toBe(false);
  expect(noNumber(down(0))).toBe(true);
});
test("the full story: download, installing, restart, done once", () => {
  let s = run([{ t: "start", version: "1.0.2" }, { t: "progress", pct: 100 }, { t: "installing" }]);
  expect(s).toMatchObject({ state: "inst", pct: 100 });
  expect(running(s)).toBe(true);
  s = run([{ t: "done", version: "1.0.2" }]); // after the restart: a new page, idle
  expect(s).toMatchObject({ state: "done", panel: true, version: "1.0.2" });
  const closed = step(s, { t: "close" }); // Esc: a Done pill for a moment, then it is gone
  expect(pillShown(closed)).toBe(true);
  expect(step(closed, { t: "expire" })).toEqual(initial());
  expect(step(s, { t: "dismiss" })).toEqual(initial()); // OK
});
test("installing -> failed works (the signature check comes after the download)", () => {
  const s = run([{ t: "start", version: "1.0.2" }, { t: "installing" }, { t: "failed", kind: "signature", detail: "bad signature" }]);
  expect(s).toMatchObject({ state: "fail", kind: "signature", detail: "bad signature" });
  expect(failKey(s.kind)).toBe("upd.f_signature");
});
test("an unknown error kind becomes other; failed comes only from down or inst", () => {
  expect(asKind("network")).toBe("network");
  expect(asKind("<b>x</b>")).toBe("other");
  expect(step(initial(), { t: "failed", kind: "network", detail: "" })).toEqual(initial());
  expect(step(initial(), { t: "installing" })).toEqual(initial());
  expect(step(initial(), { t: "progress", pct: 5 })).toEqual(initial());
});
test("one download at a time; try again restarts a failed one", () => {
  const s = down(30);
  expect(step(s, { t: "start", version: "9.9.9" })).toMatchObject({ state: "down", pct: 30, version: "1.0.2" }); // ignored, the panel just opens
  const f = run([{ t: "failed", kind: "network", detail: "x" }], s);
  expect(run([{ t: "start", version: "1.0.2" }], f)).toMatchObject({ state: "down", pct: 0, panel: true, detail: "" });
});
test("closing the panel keeps the download and shows the pill; a click on the pill opens the panel", () => {
  let s = down(40);
  expect(pillShown(s)).toBe(false);
  s = step(s, { t: "close" });
  expect(s).toMatchObject({ state: "down", pct: 40 });
  expect(pillShown(s)).toBe(true);
  expect(panelShown(s)).toBe(false);
  s = step(s, { t: "open" });
  expect(panelShown(s)).toBe(true);
  expect(pillShown(s)).toBe(false);
});
test("a failed update keeps the pill for a while, then it goes", () => {
  let s = run([{ t: "failed", kind: "network", detail: "" }, { t: "close" }], down(40));
  expect(pillShown(s)).toBe(true);
  s = step(s, { t: "expire" });
  expect(pillShown(s)).toBe(false);
  expect(s.state).toBe("fail"); // the dot on the menu still offers a retry
});
test("a closed island hides the panel and shows the pill (the panel flag alone is not enough)", () => {
  const s = down(40);
  expect(panelShown(s, false)).toBe(false);
  expect(pillShown(s, false)).toBe(true);
  expect(pillShown(s, true)).toBe(false);
  expect(pillShown(initial(), false)).toBe(false);
});
test("priority: the update pill comes before every other strip", () => {
  const base = { alarmSoon: true, timer: true, volumeUntil: Date.now() + 1000, musicPlaying: true, now: Date.now() };
  expect(pickStrip({ ...base, update: true })).toBe("update");
  expect(pickStrip({ ...base, update: false })).toBe("alarm");
  expect(pickStrip({ ...base, alarmSoon: false, timer: false, update: true })).toBe("update");
  expect(pickStrip(base)).toBe("alarm"); // the flag is optional
});

test("every state and every failure kind has its words in English, Russian and Azerbaijani", () => {
  const E = en as Record<string, string>, R = ru as Record<string, string>, A = az as Record<string, string>;
  const keys = ["down", "inst", "done", "fail"].flatMap((s) => ["pill_", "title_"].map((p) => "upd." + p + s))
    .concat(["upd.sub_down", "upd.sub_inst", "upd.sub_done", "upd.sub_start", "upd.retry_key", "upd.download_key", "upd.ok_key", "upd.pct_aria"], KINDS.map((k) => failKey(k)));
  for (const k of keys) for (const L of [E, R, A]) expect((L[k] ?? "").length, k).toBeGreaterThan(1);
  expect(E["upd.f_signature"]).toBe("The file did not pass the safety check. Get Mimi from the official page.");
  expect(R["upd.f_signature"]).toContain("проверку безопасности");
  expect(A["upd.f_signature"]).toContain("təhlükəsizlik yoxlamasından keçmədi");
  expect(R["upd.pct_aria"]).toBe("{n}%");
  expect(A["upd.sub_inst"].replaceAll("\u2060", "")).toContain("öz-özünə");
  for (const L of [E, R, A]) expect(L["upd.f_open"].length).toBeGreaterThan(5);
  for (const k of ["upd.sub_down", "upd.sub_done"]) for (const L of [E, R, A]) expect(L[k]).toContain("{v}");
});
test("the Rust error kinds are the page's failure kinds", () => {
  const rs = readFileSync(new URL("../src-tauri/src/updater.rs", import.meta.url), "utf8");
  const kinds = [...rs.matchAll(/=> "([a-z]+)",/g)].map((m) => m[1]);
  expect(new Set(kinds)).toEqual(new Set(KINDS.filter((k) => k !== "other" || kinds.includes("other"))));
  for (const k of KINDS) expect(rs, k).toContain('"' + k + '"');
});
test("the page never sends a URL: the download call has no payload and Rust builds the address", () => {
  const flow = readFileSync(new URL("../src/update-flow.ts", import.meta.url), "utf8");
  expect(flow).toContain('invoke("update_download_page")');
  expect(flow).not.toMatch(/update_download_page"\s*,/);
  expect(flow).not.toContain("releases/latest");
});

test("the Home gear and the Settings card: ready, downloading, failed, none", () => {
  expect(gearState(initial(), null)).toBe("");
  expect(gearState(initial(), "1.0.3")).toBe("avail");
  let s = step(down(40), { t: "close" }); // the panel is closed (Back to Home): the download goes on
  expect(gearState(s, "1.0.3")).toBe("down");
  expect(pillShown(s, false)).toBe(true);
  s = step(s, { t: "failed", kind: "network", detail: "x" }); // fails while the owner is in another section
  expect(s.panel).toBe(false); // the failure does not cover that section
  expect(panelShown(s)).toBe(false);
  expect(gearState(s, "1.0.3")).toBe("fail");
  expect(gearState(s, null)).toBe("fail"); // a failure stays until Try again or a check that finds nothing
  expect(gearState(step(s, { t: "open" }), "1.0.3")).toBe("fail"); // seeing it does not clear it: the card has Try again
  expect(gearState(step(s, { t: "clear" }), null)).toBe(""); // the version was withdrawn: gear and card go
  expect(gearState(step(s, { t: "clear" }), "1.0.3")).toBe("avail");
  const retry = run([{ t: "start", version: "1.0.2" }], s);
  expect(gearState(retry, "1.0.2")).toBe("down");
  expect(gearState(run([{ t: "installing" }], retry), "1.0.2")).toBe("down");
  expect(gearState(step(initial(), { t: "done", version: "1.0.2" }), null)).toBe("");
});
test("percent and installing events never open the panel", () => {
  const s = step(down(10), { t: "close" });
  const after = run([{ t: "progress", pct: 50 }, { t: "progress", pct: -1 }, { t: "installing" }], s);
  expect(after.panel).toBe(false);
  expect(panelShown(after)).toBe(false);
});

test("percent never goes back within one attempt; a retry starts at 0", () => {
  let s = down(60);
  s = step(s, { t: "progress", pct: 20 });
  expect(s.pct).toBe(60);
  s = run([{ t: "failed", kind: "network", detail: "" }, { t: "start", version: "1.0.2" }], s);
  expect(s.pct).toBe(0);
  expect(step(s, { t: "progress", pct: 5 }).pct).toBe(5);
});
test("the bowl: Starting is almost empty, half full only when the size is unknown", () => {
  expect(bowlLevel(down(0))).toBe(97);
  expect(bowlLevel(down(1))).toBe(97);
  expect(bowlLevel(down(40))).toBe(60);
  expect(bowlLevel(run([{ t: "progress", pct: -1 }], down(0)))).toBe(55);
  expect(bowlLevel(run([{ t: "installing" }], down(0)))).toBe(0);
  expect(bowlLevel(run([{ t: "failed", kind: "network", detail: "" }], down(0)))).toBe(30);
});
test("a reloaded page joins the running download (no false failure) or the last failure", () => {
  const a = step(initial(), { t: "resume", state: "down", version: "1.0.2", pct: 40, kind: "other", detail: "" });
  expect(a).toMatchObject({ state: "down", pct: 40, panel: false, version: "1.0.2" });
  expect(pillShown(a, false)).toBe(true);
  expect(running(a)).toBe(true);
  expect(step(initial(), { t: "resume", state: "down", version: "1.0.2", pct: -1, kind: "", detail: "" }).unknown).toBe(true);
  const i = step(initial(), { t: "resume", state: "inst", version: "1.0.2", pct: 100, kind: "", detail: "" });
  expect(i.state).toBe("inst");
  const f = step(initial(), { t: "resume", state: "fail", version: "1.0.2", pct: 30, kind: "signature", detail: "x" });
  expect(f).toMatchObject({ state: "fail", kind: "signature", panel: false });
  expect(step(a, { t: "resume", state: "fail", version: "9.9.9", pct: 0, kind: "network", detail: "" })).toBe(a); // only from idle
});
test("a new check that finds nothing clears the update; Try again then does not fail", () => {
  expect(step(down(30), { t: "clear" })).toEqual(initial());
  const f = run([{ t: "failed", kind: "network", detail: "" }, { t: "clear" }], down(30));
  expect(f).toEqual(initial());
  const done = step(initial(), { t: "done", version: "1.0.2" });
  expect(step(done, { t: "clear" })).toBe(done);
});
test("Done does not cover an open Mimi: only the pill, after it closes", () => {
  expect(doneMode(true, false)).toBe("pill");
  expect(doneMode(false, true)).toBe("pill"); // tucked
  expect(doneMode(false, false)).toBe("panel");
  const q = step(initial(), { t: "done", version: "1.0.2", quiet: true });
  expect(q).toMatchObject({ state: "done", panel: false, pillHold: true });
  expect(panelShown(q, true)).toBe(false);
  expect(pillShown(q, true)).toBe(true);
  expect(pillShown(q, false)).toBe(true);
  expect(step(q, { t: "expire" })).toEqual(initial());
  const p = step(initial(), { t: "done", version: "1.0.2" });
  expect(panelShown(p, true)).toBe(true);
});
test("source rules: the update panel yields to Settings, a note and a dropped file; Done waits; the live region is outside the panel", () => {
  const read = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
  const main = read("src/main.ts"), layout = read("src/layout.ts"), flow = read("src/update-flow.ts"), html = read("index.html");
  expect(main).toMatch(/update: updateFlow\.panelShown\(\)/); // tray Settings
  expect(main).toContain("coversForNote({ settings: settings.active(), update: updateFlow.panelShown() })"); // Ctrl+Alt+N
  expect(main).toMatch(/open: \(\) => \{ S\.open = true; updateFlow\.yieldPanel\(\); \}/); // a dropped file (convert)
  expect(main).toMatch(/#home-set, #home-alarm, #home-upnext"\)\) b\.addEventListener/); // the focus returns to the gear (there is no separate update dot)
  expect(main).not.toContain("markSeen");
  expect(layout.indexOf('cm === "chew"')).toBeLessThan(layout.indexOf("updateFlow.panelShown()")); // the open mouth shows over the panel
  expect(layout.indexOf("updateFlow.panelShown()")).toBeLessThan(layout.indexOf("spsetup.active()"));
  expect(flow).toContain("doneMode(S.open, S.tucked)");
  const panelStart = html.indexOf('<div id="upd" class="panel"'), panelEnd = html.indexOf('<div id="upd-live"');
  expect(panelEnd).toBeGreaterThan(panelStart);
  expect(html.slice(panelStart, panelEnd)).toContain("upd-ok"); // the live region comes after the panel closes
  expect(html).toMatch(/<div id="upd-live"[^>]*role="status"/);
});

test("a hyphen inside a word of an update text cannot break the line (word joiner, not U+2011: Figtree and Nunito have no U+2011)", () => {
  for (const d of [en, ru, az] as Record<string, string>[]) {
    for (const [k, v] of Object.entries(d)) {
      if (!k.startsWith("upd.")) continue;
      expect(/\p{L}-\p{L}|\p{L}-\u2060|\u2060-\p{L}/u.test(v), k).toBe(false);
      expect(v.includes("\u2011"), k).toBe(false);
    }
  }
  expect(az["upd.f_signature"]).toContain("Mimi\u2060-\u2060ni");
  expect(az["upd.f_signature"].replaceAll("\u2060", "")).toContain("Mimi-ni"); // the text still reads as Mimi-ni
});

test("Done auto-close uses S.hovered; the update panel is not petted; 1.0.2 has its what's-new line and all versions agree", () => {
  const read = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
  expect(read("src/update-flow.ts")).toContain("S.hovered || panel.contains(document.activeElement)");
  expect(read("src/update-flow.ts")).not.toContain(':hover"');
  expect(read("src/main.ts")).toMatch(/S\.mode !== "update"\) pet\.stroke/);
  expect(read("src/whatsnew-notes.ts")).toContain('"1.0.2": "whatsnew.n_1_0_2"');
  for (const d of [en, ru, az] as Record<string, string>[]) expect(d["whatsnew.n_1_0_2"].length).toBeGreaterThan(5);
  const v = JSON.parse(read("package.json")).version;
  expect(v).toBe("1.0.2");
  expect(JSON.parse(read("src-tauri/tauri.conf.json")).version).toBe(v);
  expect(read("src-tauri/Cargo.toml")).toMatch(new RegExp('^version = "' + v + '"', "m"));
  expect(read("src-tauri/Cargo.lock")).toContain('name = "mimi"\nversion = "' + v + '"');
  const rs = read("src-tauri/src/updater.rs");
  expect(rs).toMatch(/Busy::take\(&INSTALLING\)[\s\S]{0,260}begin_attempt\(\)/); // "down" right after the flag is taken (begin_attempt: one lock at a time, tested for deadlock)
  expect(rs).toMatch(/Ok\(None\) => \{\s*idle_status\(\)/);
});

test("lit gear: one gear key opens Settings; the card is the first item above Volume; the old Updates row has no Install key", () => {
  const read = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
  const html = read("index.html"), main = read("src/main.ts"), settings = read("src/settings.ts"), up = read("src/update.ts"), flow = read("src/update-flow.ts");
  for (const f of [html, main, settings, up, flow, read("src/styles/home.css"), read("src/styles.css")]) expect(f).not.toContain("home-update");
  expect(html).not.toContain("upd-dot");
  expect(html).toMatch(/<button id="home-set" class="rk" aria-label="Settings">/); // the label carries the update state (update.ts), so i18n does not overwrite it
  expect(html).toMatch(/<i id="home-mark" class="gmark" hidden aria-hidden="true">/);
  expect(html.indexOf('id="st-upcard"')).toBeGreaterThan(html.indexOf('<div class="st-list">'));
  expect(html.indexOf('id="st-upcard"')).toBeLessThan(html.indexOf("st-volrow"));
  expect(html).toMatch(/id="st-upcard" class="st-pin" role="group" aria-labelledby="st-upcard-t" hidden/); // announced as one group; hidden with no update (no gap)
  expect(main).toContain('$("#home-set").addEventListener("click", (e) => { settings.setActive(true); if (e.detail === 0) update.focusCard(); }');
  expect(settings).not.toContain("flow.start"); // the row only checks: no second download can start from it
  expect(settings).not.toContain("set.install");
  expect(settings).toContain("flow.gear()");
  expect(up).toContain("flow.start(");
  expect(up).toContain('flow.open(kbd)');
  expect(flow).toContain('if (u.state === "fail") apply({ t: "clear" });'); // a withdrawn version clears the failure too (and draws again)
});
test("lit gear css: static ring, one short pop, nothing endless, reduced motion static, icon colour untouched", () => {
  const css = readFileSync(new URL("../src/styles/home.css", import.meta.url), "utf8");
  const mark = css.slice(css.indexOf("/* update (update.ts)"), css.indexOf(".stats {"));
  expect(mark).not.toMatch(/infinite/);
  expect(mark).toMatch(/\.gmark\.pop \{ animation: gpop \.45s [^;]* 1; \}/);
  expect(mark).toMatch(/prefers-reduced-motion: reduce\) \{ \.gmark\.pop \{ animation: none; \} \}/);
  expect(mark).toMatch(/pointer-events: none/);
  expect(mark).not.toMatch(/\.rk\s*\{[^}]*\bcolor:/); // the gear icon stays cream in every state
  expect(mark).not.toMatch(/\.rkw\[data-lit[^{]*\{[^}]*\bcolor:/);
  expect(mark).not.toMatch(/transition|blur|backdrop/);
});
test("lit gear words: state in the gear label, card texts, in en, ru and az", () => {
  for (const d of [en, ru, az] as Record<string, string>[]) {
    for (const k of ["gear_avail", "gear_down", "gear_fail", "card_ready", "card_down", "card_pct", "card_fail", "c_network", "c_signature", "c_installer", "c_other", "c_open"]) expect((d["upd." + k] ?? "").length, k).toBeGreaterThan(5);
    expect(d["upd.card_ready"]).toContain("{v}");
    expect(d["upd.card_pct"]).toContain("{n}");
    expect(d["upd.gear_avail"].startsWith(d["common.settings"])).toBe(true); // "Settings, update available"
  }
  for (const k of KINDS) for (const d of [en, ru, az] as Record<string, string>[]) expect(d["upd.c_" + k], k).toBeTruthy(); // a short reason for every failure kind
});

test("final review: the end of an attempt, a withdrawn update, retry without a version, a stale browser message, scroll 0, not sticky, contrast", () => {
  const read = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");
  const flow = read("src/update-flow.ts"), settings = read("src/settings.ts"), css = read("src/styles/settings.css"), home = read("src/styles/home.css"), rs = read("src-tauri/src/updater.rs");
  // 1: Rust says the attempt is over, the page clears "Starting..."
  expect(rs).toMatch(/idle_status\(\);[^\n]*\n\s*let _ = app\.emit\("update-ended", "none"\);/);
  expect(flow).toMatch(/listen<string>\("update-ended"[\s\S]{0,260}apply\(\{ t: "clear" \}\)/);
  expect(step(down(0), { t: "clear" })).toEqual(initial()); // the state a reloaded page joined ("Starting...", 0 %) goes
  // 2: a withdrawn update draws again (the open failed panel and the failed pill go)
  const none = flow.slice(flow.indexOf('listen("update-none"'), flow.indexOf('listen<string>("update-ended"'));
  expect(none).toContain('apply({ t: "clear" });');
  expect(none).not.toContain('apply({ t: "clear" }, false)');
  const failed = run([{ t: "failed", kind: "network", detail: "" }], step(down(30), { t: "open" }));
  expect(panelShown(failed)).toBe(true);
  const gone = step(failed, { t: "clear" });
  expect(panelShown(gone)).toBe(false);
  expect(pillShown(gone, false)).toBe(false);
  // 5: a failed attempt may start with no version (Rust checks first, and keeps the old version)
  expect(flow).toContain('if (!ver && u.state !== "fail") return;');
  expect(step(failed, { t: "start", version: "" })).toMatchObject({ state: "down", panel: true });
  expect(rs).toContain("attempt_version(");
  // 6: the browser message goes after a later success
  expect(flow).toMatch(/update_download_page"\)\.then\(\(\) => \{ if \(dlFail\) \{ dlFail = ""; paint\(\); window\.dispatchEvent\(new Event\("mimi-update"\)\); \} \}/);
  // 4: Settings opens at scroll 0 after the layout (a hidden panel keeps no scroll)
  expect(settings.indexOf("hooks.layout();\n  if (v && flow.gear()) stList.scrollTop = 0;")).toBeGreaterThan(settings.indexOf("export function setActive"));
  expect(settings).not.toMatch(/hooks\.open\(\);[^\n]*scrollTop/);
  // 3: the card is only the first item: it scrolls away with the list
  expect(css).not.toMatch(/\.st-pin[^{]*\{[^}]*position:\s*sticky/);
  expect(css).not.toContain(".st-pin::after");
  // 8: the downloading ring and mark: at least 3:1 against the island body and the key (non-text contrast)
  const lum = (c: number[]) => { const f = c.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * f[0] + 0.7152 * f[1] + 0.0722 * f[2]; };
  const ratio = (a: number[], b: number[]) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const alphas = [...(home + css).matchAll(/#FFB020([0-9A-F]{2})/g)].map((m) => parseInt(m[1], 16) / 255);
  expect(alphas.length).toBeGreaterThan(2);
  for (const al of alphas) for (const base of [[0x2a, 0x1d, 0x19], [0x3b, 0x2a, 0x24]]) {
    const mixed = [0xff, 0xb0, 0x20].map((v, i) => Math.round(base[i] + (v - base[i]) * al));
    expect(ratio(mixed, base)).toBeGreaterThanOrEqual(3);
    expect(ratio(mixed, [0x3b, 0x2a, 0x24])).toBeGreaterThanOrEqual(3);
  }
  // 7: the same words twice
  expect(en["upd.sub_inst"]).toBe("Mimi restarts by itself");
  expect(en["set.updating"]).toBe("Updating… Mimi restarts by itself");
});

test("an HTTP status failure (404) has its own kind and words; the panel and the card keep their length", () => {
  expect(asKind("unavailable")).toBe("unavailable");
  expect(failKey("unavailable")).toBe("upd.f_unavailable");
  expect(en["upd.f_unavailable"]).toBe("The update file is not available now. Try again later.");
  for (const d of [en, ru, az] as Record<string, string>[]) {
    expect(d["upd.f_unavailable"].length).toBeLessThanOrEqual(en["upd.f_signature"].length); // no longer than the longest panel text (checked in the harness)
    expect(d["upd.c_unavailable"].length).toBeLessThanOrEqual(36); // one line in the card
    expect(d["upd.f_unavailable"]).not.toBe(d["upd.f_network"]);
  }
  const f = step(down(30), { t: "failed", kind: "unavailable", detail: "Download request failed with status: 404" });
  expect(f).toMatchObject({ state: "fail", kind: "unavailable" });
});
