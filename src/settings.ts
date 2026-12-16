// Settings panel: greeting voice, Start with Windows, Spotify, Google Calendar and updates in one
// place. Rust (settings.rs) keeps it in step with the tray menu through the "settings" event.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Settings = { voice: boolean; autostart: boolean; version: string };
type Cal = { connected: boolean; ok: boolean; events: number; error: string };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const voice = $<HTMLInputElement>("#st-voice"), auto = $<HTMLInputElement>("#st-auto"), ver = $("#st-ver");
const spState = $("#st-sp-state"), spBtn = $<HTMLButtonElement>("#st-sp");
const calState = $("#st-cal-state"), calBtn = $<HTMLButtonElement>("#st-cal"), calEdit = $("#st-cal-edit");
const calIn = $<HTMLInputElement>("#st-cal-in"), calSave = $<HTMLButtonElement>("#st-cal-save");
const upState = $("#st-up-state"), upBtn = $<HTMLButtonElement>("#st-up");

let on = false, editing = false, spotOn = false, cal: Cal = { connected: false, ok: false, events: 0, error: "" };
let version = "", pending: string | null = null, upBusy = false, upErr = "", connecting = false;
let hooks = { layout: () => {}, open: () => {} };

export const active = () => on;
export function setActive(v: boolean) {
  if (on === v) return hooks.layout(); // e.g. the tray asks again while an alarm covers the panel
  on = v;
  if (v) hooks.open();
  else editing = false;
  paint();
  hooks.layout();
}
/** Panel height: 5 rows, plus the address field while it is open. */
export const height = () => 280 + (editing ? 42 : 0);

function apply(s: Settings) {
  voice.checked = s.voice;
  auto.checked = s.autostart;
  version = s.version;
  paint();
}

function paint() {
  ver.textContent = version ? `Mimi ${version}` : "";
  spState.textContent = spotOn ? "Connected" : "Not connected";
  spBtn.textContent = spotOn ? "Disconnect" : "Connect";
  calState.textContent = connecting ? "Connecting…" : !cal.connected ? "Not connected" : cal.ok ? `Connected · ${cal.events} meeting${cal.events === 1 ? "" : "s"} soon` : cal.error ? "Connected · offline, retrying" : "Connected";
  calBtn.textContent = editing ? "Cancel" : cal.connected ? "Change" : "Connect";
  calEdit.style.display = editing ? "" : "none";
  calSave.textContent = cal.connected && !calIn.value.trim() ? "Disconnect" : "Save";
  if (!upBusy) {
    upState.textContent = upErr || (pending ? `Version ${pending} is ready` : upState.dataset.msg || "Checks by itself every 6 hours");
    upBtn.textContent = pending ? "Install" : "Check";
  }
}

function setSwitch(key: string, el: HTMLInputElement) {
  el.addEventListener("change", () => {
    invoke<Settings>("settings_set", { key, on: el.checked }).then(apply, () => { el.checked = !el.checked; });
  });
}

async function update() {
  if (upBusy) return;
  upBusy = true; upBtn.disabled = true; upErr = "";
  try {
    if (pending) {
      upState.textContent = "Updating… Mimi restarts by herself";
      await invoke("update_install"); // success restarts the app
    } else {
      upState.textContent = "Checking…";
      pending = await invoke<string | null>("update_check");
      upState.dataset.msg = pending ? "" : `Mimi ${version} is up to date`;
    }
  } catch (e) {
    if (pending) upErr = `Update failed: ${String(e).slice(0, 60)}`;
    else upState.dataset.msg = "Could not reach GitHub. Try later.";
  }
  upBusy = false; upBtn.disabled = false;
  paint();
}

/** Save a new address; an empty field while connected disconnects the calendar. */
function saveCal() {
  const url = calIn.value.trim();
  if (!url && !cal.connected) return;
  connecting = !!url; // "Connecting…" stays until Rust sends the next "calendar" status
  paint();
  invoke("calendar_set", { url }).then(() => {
    calIn.value = ""; editing = false;
    if (!url) cal = { connected: false, ok: false, events: 0, error: "" };
    paint(); hooks.layout();
  }, (e) => { connecting = false; paint(); calState.textContent = String(e).slice(0, 70); });
}

export function init(h: typeof hooks) {
  hooks = h;
  $("#st-back").addEventListener("click", () => setActive(false));
  setSwitch("voice", voice);
  setSwitch("autostart", auto);
  // Connect asks Rust to log in; with no Spotify app yet, Rust opens the setup panel instead.
  spBtn.addEventListener("click", () => {
    if (spotOn) invoke("spotify_logout").catch(() => {});
    else { spState.textContent = "Finish in your browser…"; invoke("spotify_login").catch(() => paint()); }
  });
  calBtn.addEventListener("click", () => {
    editing = !editing;
    paint(); hooks.layout();
    if (editing) setTimeout(() => calIn.focus(), 200);
  });
  calSave.addEventListener("click", saveCal);
  calIn.addEventListener("keydown", (e) => e.key === "Enter" && saveCal());
  calIn.addEventListener("input", paint);
  upBtn.addEventListener("click", update);
  void listen<Settings>("settings", ({ payload }) => apply(payload));
  void listen<{ connected: boolean }>("spotify-status", ({ payload }) => { spotOn = payload.connected; paint(); });
  void listen<Cal>("calendar", ({ payload }) => { cal = payload; connecting = false; paint(); });
  void listen<string>("update-ready", ({ payload }) => { pending = payload; paint(); });
  void listen("open-settings", () => setActive(true));
  invoke<Settings>("settings_get").then(apply, () => {});
  invoke<{ connected: boolean }>("spotify_status").then((s) => { spotOn = s.connected; paint(); }, () => {});
  invoke<Cal>("calendar_status").then((c) => { cal = c; paint(); }, () => {});
  invoke<string | null>("update_pending").then((v) => { pending = v; paint(); }, () => {});
}
