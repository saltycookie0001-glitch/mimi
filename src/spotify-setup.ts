// Spotify setup panel: each user makes their own free Spotify app (Client ID), because Spotify
// allows only 5 users per Development Mode app (Feb 2026 rules). Three steps, no file editing.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const idIn = $<HTMLInputElement>("#ss-id"), go = $<HTMLButtonElement>("#ss-go"), msg = $("#ss-msg"), uri = $("#ss-uri");

let on = false, busy = false, hooks = { layout: () => {}, open: () => {}, done: () => {} };

export const active = () => on;
export function setActive(v: boolean) {
  if (on === v) return;
  on = v;
  if (v) { msg.textContent = ""; hooks.open(); } // keep a half-typed Client ID
  hooks.layout();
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
    msg.textContent = "Click \"Agree\" in your browser…";
    await invoke("spotify_login");
    setActive(false);
    hooks.done();
  } catch (e) {
    msg.textContent = String(e).slice(0, 110);
  }
  busy = false; go.disabled = false;
}

export function init(h: typeof hooks) {
  hooks = h;
  $("#ss-back").addEventListener("click", () => setActive(false));
  $("#ss-dash").addEventListener("click", () => invoke("spotify_dashboard").catch((e) => (msg.textContent = String(e))));
  $("#ss-copy").addEventListener("click", () => { msg.textContent = copy(uri.textContent || "") ? "Copied. Paste it as the Redirect URI." : "Select the address and copy it."; });
  go.addEventListener("click", connect);
  idIn.addEventListener("keydown", (e) => e.key === "Enter" && connect());
  // The tray's "Connect Spotify" and the card's Connect button land here when no app is set up yet.
  void listen("spotify-setup", () => setActive(true));
}
