// Spotify setup panel: each user makes their own free Spotify app (Client ID), because Spotify
// allows only 5 users per Development Mode app (Feb 2026 rules). Three steps, no file editing.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, te } from "./i18n";
import { SIZE } from "./consts";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const idIn = $<HTMLInputElement>("#ss-id"), go = $<HTMLButtonElement>("#ss-go"), msg = $("#ss-msg"), uri = $("#ss-uri");

let on = false, busy = false, said: (() => string) | null = null,  hooks = { layout: () => {}, open: () => {}, done: () => {} };

export const active = () => on;
export function setActive(v: boolean) {
  if (on === v) return;
  on = v;
  if (v) { say(null); hooks.open(); } // keep a half-typed Client ID
  hooks.layout();
}

/** Shows a message; the function form lets it follow a language change. */
function say(f: (() => string) | null) { said = f; msg.textContent = f ? f() : ""; hooks.layout(); } // a long message can need a second line

const panel = $("#sp-setup"), MIN_H = 188, PAD_X = 18, PAD_TOP = 20, PAD_BOTTOM = 16; // the island padding of a panel (styles.css, #mimi and #mimi.card) and the space under the last line
/** Island height from the content: Russian and Azerbaijani texts are longer. Measured with the panel laid out at its final width (even while it is hidden or the island is still growing). */
export function height() {
  const st = panel.style, was = [st.display, st.visibility, st.flex, st.width];
  st.display = "block"; st.visibility = "hidden"; st.flex = "none";
  st.width = SIZE.spsetup.w - 2 * PAD_X + "px";
  const h = PAD_TOP + panel.scrollHeight + PAD_BOTTOM;
  [st.display, st.visibility, st.flex, st.width] = was;
  return Math.max(MIN_H, Math.ceil(h));
}

/** Copy without the Clipboard API (it needs a secure context, which the app page may not be). */
function copy(text: string) {
  const t = document.createElement("textarea");
  t.value = text;
  document.body.append(t);
  t.select();
  const ok = document.execCommand("copy");
  t.remove();
  return ok;
}

async function connect() {
  if (busy) return;
  busy = true; go.disabled = true;
  try {
    const id = idIn.value.trim();
    if (id) await invoke("spotify_set_client", { id });
    say(() => t("ssu.agree"));
    await invoke("spotify_login");
    setActive(false);
    hooks.done();
  } catch (e) {
    say(() => te(e).slice(0, 110));
  }
  busy = false; go.disabled = false;
}

export function init(h: typeof hooks) {
  hooks = h;
  window.addEventListener("mimi-lang", () => { if (said) msg.textContent = said(); hooks.layout(); });
  $("#ss-back").addEventListener("click", () => setActive(false));
  $("#ss-dash").addEventListener("click", () => invoke("spotify_dashboard").catch((e) => say(() => te(e))));
  $("#ss-copy").addEventListener("click", () => { const ok = copy(uri.textContent || ""); say(() => (ok ? t("ssu.copied") : t("ssu.select_copy"))); });
  go.addEventListener("click", connect);
  idIn.addEventListener("keydown", (e) => e.key === "Enter" && connect());
  // The tray's "Connect Spotify" and the card's Connect button land here when no app is set up yet.
  void listen("spotify-setup", () => setActive(true));
}
