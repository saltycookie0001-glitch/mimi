// Spotify without a key. The panel has three views (spotify-choice.ts holds the rules):
//  choice: "Open in browser" (no setup) or "Use a developer key";  wait: the browser was opened, Mimi waits for a playing media session;
//  steps: the key setup. Each user makes their own free Spotify app (Client ID), because Spotify allows only 5 users per Development Mode app (Feb 2026 rules). Three steps, no file editing.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, te } from "./i18n";
import { SIZE } from "./consts";
import { S } from "./state";
import { backOf, BG_WAIT_MS, bgMayOpen, bgStep, showPlayerKey, waitStep, type Bg, type Media, type View } from "./spotify-choice";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const idIn = $<HTMLInputElement>("#ss-id"), go = $<HTMLButtonElement>("#ss-go"), msg = $("#ss-msg"), uri = $("#ss-uri");
const vChoice = $("#ss-choice"), vWait = $("#ss-wait"), vKey = $("#ss-keybox"), title = $("#ss-title"), prem = $("#ss-prem"), playKey = $("#ss-play");

let on = false, busy = false, said: (() => string) | null = null,  hooks = { layout: () => {}, open: () => {}, done: () => {}, player: () => {} };
let view: View = "steps", fromChoice = false, base: Media = null, opening = false, bg: Bg | null = null, lastOpen = 0;

export const active = () => on;
/** Back steps inside the panel (main.ts: then it does not go Home). */
export const inner = () => on && backOf(view, fromChoice) === "choice";
/** The key setup (tray, the Connect key, Settings), or closes. */
export function setActive(v: boolean) {
  if (!v) return close();
  if (on && view === "steps") return;
  show("steps", false);
}
/** The Spotify tile when not connected. */
export function openChoice() { if (!(on && view === "choice")) show("choice", false); }

function close() {
  if (!on) return;
  if (view === "wait") bg = { base, until: Date.now() + BG_WAIT_MS }; // Mimi was closed while waiting: the wait goes on in the background
  on = false; base = null;
  hooks.layout();
}
function show(v: View, viaChoice: boolean) {
  const first = !on;
  on = true; bg = null; view = v; fromChoice = viaChoice;
  if (v !== "wait") base = null;
  say(null);
  if (first) hooks.open(); // keep a half-typed Client ID
  paintView();
}
function paintView() {
  vChoice.hidden = view !== "choice"; vWait.hidden = view !== "wait"; vKey.hidden = view !== "steps"; prem.hidden = view !== "steps";
  playKey.hidden = !showPlayerKey(S.media);
  title.textContent = t(view === "steps" ? "card.connect_spotify" : "home.spotify");
  hooks.layout();
}

/** Shows a message; the function form lets it follow a language change. */
function say(f: (() => string) | null) { said = f; msg.textContent = f ? f() : ""; hooks.layout(); } // a long message can need a second line

const panel = $("#sp-setup"), MIN_H = 188, MIN_H_SHORT = 0, PAD_X = 18, PAD_TOP = 20, PAD_BOTTOM = 16, FACE_COL = 88; // the island padding of a panel (styles.css, #mimi and #mimi.card) and the space under the last line
/** Island height from the content: Russian and Azerbaijani texts are longer. Measured with the panel laid out at its final width (even while it is hidden or the island is still growing). */
export function height() {
  const st = panel.style, was = [st.display, st.visibility, st.flex, st.width];
  st.display = "block"; st.visibility = "hidden"; st.flex = "none";
  st.width = SIZE.spsetup.w - 2 * PAD_X - FACE_COL + "px"; // the face sits left of the panel (measured: the panel is 326 px of the 450)
  const h = PAD_TOP + panel.scrollHeight + PAD_BOTTOM;
  [st.display, st.visibility, st.flex, st.width] = was;
  return Math.max(view === "steps" ? MIN_H : MIN_H_SHORT, Math.ceil(h)); // the choice and the waiting line fit their content; the key steps keep the old minimum
}

/** Copy without the Clipboard API (it needs a secure context, which the app page may not be). */
function copy(text: string) {
  const t = document.createElement("textarea");
  t.autocomplete = "off";
  t.value = text;
  document.body.append(t);
  t.select();
  const ok = document.execCommand("copy");
  t.remove();
  return ok;
}

/** "Open in browser" and "Open again": Rust opens the fixed address; no address comes from the page. */
async function openWeb() {
  if (opening || performance.now() - lastOpen < 1500) return; // a double click opens the browser once
  opening = true; lastOpen = performance.now();
  const from = view;
  try {
    await invoke("spotify_web_open");
    if (!on || view !== from) return; // the owner left or went to the key steps meanwhile: do not pull him back
    if (view !== "wait") base = S.media ? { ...S.media } : null; // a session that plays now does not count as "started"
    show("wait", true);
    $<HTMLButtonElement>("#ss-again").focus();
  } catch (e) {
    say(() => te(e).slice(0, 110)); // the choice (or the waiting line) stays, with the reason
  } finally { opening = false; }
}
/** The background wait ended (music started): open the player only if Mimi is closed, not tucked, no alarm rings and no full-screen app is up. */
async function openPlayer() {
  let fullscreen = false;
  try { fullscreen = (await invoke<boolean>("is_fullscreen")) === true; } catch { /* no Rust (a test page): not full screen */ }
  if (bgMayOpen({ open: S.open || on, tucked: S.tucked, ring: S.mode === "ring", fullscreen })) hooks.player();
}
/** The owner opened another section (main.ts) or the key connected: the background wait is over. */
export function cancelBg() { bg = null; }
/** main.ts calls this on every media update. Waiting: a session that starts playing moves the owner to the player (another panel is never left); a session that does not play becomes the new baseline.
 * Choice: the way to the player follows the media session, both ways. */
export function mediaChanged(m: Media) {
  if (!on) {
    const r = bgStep(bg, m, Date.now());
    bg = r.bg;
    if (r.go) void openPlayer();
    return;
  }
  if (view === "wait") {
    const r = waitStep(base, m);
    base = r.base;
    if (r.go) { close(); bg = null; hooks.player(); } // close() keeps a wait in bg: drop it here, not through a render side effect
  } else if (view === "choice") {
    const show = showPlayerKey(m);
    if (playKey.hidden === show) { playKey.hidden = !show; hooks.layout(); }
  }
}

async function connect() {
  if (busy) return;
  busy = true; go.disabled = true;
  try {
    const id = idIn.value.trim();
    if (id) await invoke("spotify_set_client", { id });
    say(() => t("ssu.agree"));
    await invoke("spotify_login");
    bg = null; // connected: no card may open later
    setActive(false);
    hooks.done();
  } catch (e) {
    say(() => te(e).slice(0, 110));
  }
  busy = false; go.disabled = false;
}

export function init(h: typeof hooks) {
  hooks = h;
  window.addEventListener("mimi-lang", () => { if (said) msg.textContent = said(); if (on) paintView(); else hooks.layout(); });
  $("#ss-back").addEventListener("click", () => {
    if (backOf(view, fromChoice) === "close") return close();
    show("choice", false); // from the waiting line or from the key steps that were opened here
    $<HTMLButtonElement>("#ss-web").focus();
  });
  $("#ss-web").addEventListener("click", () => void openWeb());
  $("#ss-again").addEventListener("click", () => void openWeb());
  $("#ss-key").addEventListener("click", () => { show("steps", true); idIn.focus(); });
  playKey.addEventListener("click", () => { close(); hooks.player(); });
  $("#ss-dash").addEventListener("click", () => invoke("spotify_dashboard").catch((e) => say(() => te(e))));
  $("#ss-copy").addEventListener("click", () => { const ok = copy(uri.textContent || ""); say(() => (ok ? t("ssu.copied") : t("ssu.select_copy"))); });
  go.addEventListener("click", connect);
  idIn.addEventListener("keydown", (e) => e.key === "Enter" && connect());
  // The tray's "Connect Spotify" and Settings' developer-key key land here when no app is set up yet.
  void listen("spotify-setup", () => setActive(true));
  void listen<{ connected: boolean }>("spotify-status", ({ payload }) => { if (payload.connected) bg = null; }); // connected from Settings or the tray
}
