// Settings panel: greeting voice, Start with Windows, Spotify, Google Calendar and updates in one
// place. Rust (settings.rs) keeps it in step with the tray menu through the "settings" event.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as prefs from "./prefs";
import * as volume from "./volume";
import { t, tp, te, getPref, type Pref } from "./i18n";
import { choose } from "./i18n/boot";
import { renderList } from "./callist";
import type { CalInfo } from "./callink-util";

type Settings = { voice: boolean; autostart: boolean; version: string };
type Cal = { connected: boolean; ok: boolean; events: number; error: string; via: "" | "api" | "ical"; ical: boolean; list: CalInfo[] };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const voice = $<HTMLInputElement>("#st-voice"), auto = $<HTMLInputElement>("#st-auto"), ver = $("#st-ver");
const spState = $("#st-sp-state"), spBtn = $<HTMLButtonElement>("#st-sp");
const calState = $("#st-cal-state"), calBtn = $<HTMLButtonElement>("#st-cal"), calList = $("#st-cal-list");
const advBtn = $<HTMLButtonElement>("#st-adv"), advBox = $("#st-adv-box");
const langSub = $("#st-lang-sub"), upState = $("#st-up-state"), upBtn = $<HTMLButtonElement>("#st-up");

let on = false, adv = false, spotOn = false, calMsg = "", cal: Cal = { connected: false, ok: false, events: 0, error: "", via: "", ical: false, list: [] };
let version = "", pending: string | null = null, upBusy = false, upFail = "", upMsg: "" | "ok" | "offline" = "", upStep: "" | "update" | "check" = "";
let hooks = { layout: () => {}, open: () => {}, reveal: () => {} }; // reveal: closes the panels that sit on top of Settings (tray menu)

export const active = () => on;
export function setActive(v: boolean) {
  if (on === v) return hooks.layout(); // e.g. the tray asks again while an alarm covers the panel
  on = v;
  if (v) { hooks.open(); volume.sync(); }
  else { adv = false; for (const p of parts) p.reset(); }
  paint();
  hooks.layout();
}
/** Panel height: header, one row each (calendar rows too), the Advanced row while it is open. The 380 px window is the limit: then the list scrolls. */
export const height = () => Math.min(368, 84 + 40 * (document.querySelectorAll(".st-row:not([data-sub])").length + (adv ? 1 : 0)) + parts.reduce((n, p) => n + p.height(), 0));
/** A Settings row with its own open field (weather, Ask Mimi): its extra height, and what to do when Settings closes. */
export const addPart = (p: { height: () => number; reset: () => void }) => { parts.push(p); };
const parts: { height: () => number; reset: () => void }[] = [];

function apply(s: Settings) {
  voice.checked = s.voice;
  auto.checked = s.autostart;
  version = s.version;
  paint();
}

function paint() {
  ver.textContent = version ? `Mimi ${version}` : "";
  spState.textContent = spotOn ? t("set.connected") : t("set.not_connected");
  spBtn.textContent = spotOn ? t("set.disconnect") : t("alarm.connect");
  const n = cal.list.length, rows = calList.children.length;
  calState.textContent = calMsg || (n ? tp("set.cal_n", n) : cal.connected ? tp(cal.via === "api" ? "set.cal_api" : "set.cal_soon", cal.events) : t("set.not_connected"));
  calBtn.textContent = n ? t("set.add") : t("alarm.connect");
  renderList(calList, cal.list, (e) => { calMsg = te(e).slice(0, 70); paint(); window.setTimeout(() => { calMsg = ""; paint(); }, 4000); });
  advBox.hidden = !adv;
  advBtn.textContent = adv ? t("set.hide") : t("set.show");
  if (calList.children.length !== rows && on) hooks.layout();
  if (!upBusy) {
    upState.textContent = upFail ? t("set.up_failed", { why: upFail }) : pending ? t("set.up_ready", { v: pending }) : upMsg === "ok" ? t("set.up_to_date", { v: version }) : upMsg === "offline" ? t("set.no_github") : t("set.up_auto");
    upBtn.textContent = pending ? t("set.install") : t("set.check");
  } else upState.textContent = upStep === "update" ? t("set.updating") : t("set.checking");
  for (const b of document.querySelectorAll<HTMLElement>("#st-lang button")) b.setAttribute("aria-pressed", String(b.dataset.lang === getPref()));
  const chosen = document.querySelector<HTMLElement>(`#st-lang button[data-lang="${getPref()}"]`);
  langSub.textContent = getPref() === "auto" || !chosen ? t("set.language_sub") : t("set.language_chosen", { name: chosen.getAttribute("aria-label") ?? "" }); // the label holds the language's own name
}

function setSwitch(key: string, el: HTMLInputElement) {
  el.addEventListener("change", () => {
    invoke<Settings>("settings_set", { key, on: el.checked }).then(apply, () => { el.checked = !el.checked; });
  });
}

async function update() {
  if (upBusy) return;
  upBusy = true; upBtn.disabled = true; upFail = "";
  try {
    if (pending) {
      upStep = "update"; paint();
      await invoke("update_install"); // success restarts the app
    } else {
      upStep = "check"; paint();
      pending = await invoke<string | null>("update_check");
      upMsg = pending ? "" : "ok";
    }
  } catch (e) {
    if (pending) upFail = te(e).slice(0, 60);
    else upMsg = "offline";
  }
  upBusy = false; upBtn.disabled = false;
  paint();
}

export function init(h: typeof hooks) {
  hooks = h;
  $("#st-back").addEventListener("click", () => setActive(false));
  volume.init();
  setSwitch("voice", voice);
  setSwitch("autostart", auto);
  // Language: Auto / English / Русский / Azərbaycan dili. The words change at once (i18n/boot.ts repaints and says "mimi-lang").
  for (const b of document.querySelectorAll<HTMLButtonElement>("#st-lang button")) b.addEventListener("click", () => { choose(b.dataset.lang as Pref); paint(); });
  window.addEventListener("mimi-lang", paint);
  // Page-only switches (data-pref): kept in localStorage; other modules hear "mimi-pref".
  for (const sw of document.querySelectorAll<HTMLInputElement>("input[data-pref]")) {
    const key = sw.dataset.pref!;
    sw.checked = prefs.getBool(key, sw.dataset.def !== "0");
    sw.addEventListener("change", () => {
      prefs.setBool(key, sw.checked);
      window.dispatchEvent(new CustomEvent("mimi-pref", { detail: { key, on: sw.checked } }));
    });
  }
  // Connect asks Rust to log in; with no Spotify app yet, Rust opens the setup panel instead.
  spBtn.addEventListener("click", () => {
    if (spotOn) invoke("spotify_logout").catch(() => {});
    else { spState.textContent = t("set.finish_browser"); invoke("spotify_login").catch(() => paint()); }
  });
  calBtn.addEventListener("click", () => window.dispatchEvent(new Event("mimi-open-calink"))); // gcal.ts shows the dialog
  advBtn.addEventListener("click", () => { adv = !adv; paint(); hooks.layout(); });
  upBtn.addEventListener("click", update);
  void listen<Settings>("settings", ({ payload }) => apply(payload));
  void listen<{ connected: boolean }>("spotify-status", ({ payload }) => { spotOn = payload.connected; paint(); });
  void listen<Cal>("calendar", ({ payload }) => { cal = { ...payload, list: payload.list ?? [] }; paint(); });
  void listen<string>("update-ready", ({ payload }) => { pending = payload; paint(); });
  void listen("open-settings", () => { hooks.reveal(); setActive(true); });
  invoke<Settings>("settings_get").then(apply, () => {});
  invoke<{ connected: boolean }>("spotify_status").then((s) => { spotOn = s.connected; paint(); }, () => {});
  invoke<Cal>("calendar_status").then((c) => { cal = { ...c, list: c.list ?? [] }; paint(); }, () => {});
  invoke<string | null>("update_pending").then((v) => { pending = v; paint(); }, () => {});
}
