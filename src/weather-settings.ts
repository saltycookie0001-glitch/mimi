// Settings row "Weather": the saved place, a search field with up to 5 results, "Use my location".
// Only the place the owner picks goes to Open-Meteo (Rust does the request).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { addPart } from "./settings";
import { t, te } from "./i18n";
import { unitFor } from "./weather-util";

type Found = { name: string; admin: string; country: string; lat: number; lon: number };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const state = $("#st-wx-state"), btn = $<HTMLButtonElement>("#st-wx"), edit = $("#st-wx-edit");
const input = $<HTMLInputElement>("#st-wx-in"), res = $("#st-wx-res"), msg = $("#st-wx-msg");
let editing = false, place = "", found: Found[] = [], layout = () => {};

/** Extra panel height while the field is open (settings.ts adds it). */
export const height = () => (editing ? 96 + (found.length ? 28 * Math.ceil(found.length / 2) : 0) : 0);

function paint() {
  state.textContent = place ? place + " · Open-Meteo.com" : t("wx.off");
  btn.textContent = editing ? t("wx.close") : place ? t("wx.change") : t("wx.set");
  edit.hidden = !editing;
  res.replaceChildren(...found.map((f) => {
    const b = document.createElement("button");
    b.className = "chip wide";
    b.textContent = [f.name, f.admin && f.admin !== f.name ? f.admin : "", f.country].filter(Boolean).join(", ");
    b.title = b.textContent;
    b.addEventListener("click", () => save(f.lat, f.lon, f.name));
    return b;
  }));
  layout();
}

function say(text: string) { msg.textContent = text; }

function save(lat: number, lon: number, name: string) {
  invoke("weather_set", { lat, lon, name, unit: unitFor(navigator.language) }).then(() => {
    place = name; editing = false; found = []; input.value = ""; say("");
    paint();
  }, (e) => say(te(e).slice(0, 70)));
}

async function search() {
  const q = input.value.trim();
  if (!q) return;
  input.blur();
  say(t("wx.searching"));
  try {
    found = await invoke<Found[]>("weather_search", { query: q });
    say(found.length ? "" : t("wx.none_found"));
  } catch (e) { found = []; say(te(e).slice(0, 70)); }
  paint();
}

export function init(h: { layout: () => void }) {
  layout = h.layout;
  addPart({ height, reset });
  window.addEventListener("mimi-lang", paint);
  btn.addEventListener("click", () => {
    editing = !editing; found = []; say("");
    paint();
    if (editing) setTimeout(() => { input.focus(); edit.scrollIntoView({ block: "nearest" }); }, 200);
  });
  input.addEventListener("keydown", (e) => e.key === "Enter" && void search());
  $("#st-wx-go").addEventListener("click", () => void search());
  $("#st-wx-me").addEventListener("click", () => {
    say(t("wx.asking"));
    invoke<[number, number]>("weather_locate").then(([lat, lon]) => save(lat, lon, t("wx.my_location")), (e) => say(te(e).slice(0, 70)));
  });
  $("#st-wx-off").addEventListener("click", () => {
    invoke("weather_clear").then(() => { place = ""; editing = false; found = []; paint(); }, () => {});
  });
  const refresh = () => invoke<[string, string] | null>("weather_place").then((p) => { place = p ? p[0] : ""; paint(); }, () => {});
  void listen("weather", refresh); // Rust sends it after every set, clear and refresh
  void refresh();
}

/** Settings closed: forget a half-typed search. */
export function reset() { editing = false; found = []; say(""); paint(); }
