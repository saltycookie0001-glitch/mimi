// Weather glance: a small chip on the main menu (icon and temperature) and a notice when rain is near.
// Rust (weather.rs) fetches and checks the data; this file only shows it.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { tell } from "./tell";
import { icon, kindOf, validWx, rainEpisode, tip, umbrella, type Episode, type Kind, type Wx } from "./weather-util";

const chip = document.querySelector<HTMLElement>("#home-wx")!;
let wx: Wx | null = null, shown = "", ep: Episode = { inRain: false, lastAt: 0 };
let relayout = () => {};

/** "rain", "snow", "thunder" or "" for the weather now (the particles of a later mood use it). */
export function kind(): "rain" | "snow" | "thunder" | "" {
  const k: Kind | undefined = wx ? kindOf(wx.code) : undefined;
  return k === "rain" || k === "snow" || k === "thunder" ? k : "";
}

function paint() {
  window.dispatchEvent(new Event("mimi-wx")); // fx.ts starts or stops the rain and snow
  chip.hidden = !wx;
  if (!wx) { shown = ""; chip.replaceChildren(); chip.removeAttribute("aria-label"); return relayout(); }
  const key = kindOf(wx.code) + wx.is_day; // the icon is rebuilt only when it changes
  if (key !== shown) {
    shown = key;
    chip.innerHTML = icon(kindOf(wx.code), wx.is_day) + "<span></span>"; // constant markup
  }
  chip.lastElementChild!.textContent = wx.temp + "°";
  chip.setAttribute("aria-label", tip(wx)); // not a title: a native tooltip at the right edge is cut by the window
  relayout();
}

function apply(raw: Wx | null) {
  const w = validWx(raw) ? raw : null;
  wx = w;
  paint();
  const r = rainEpisode(ep, w ? w.rain_in_min : null, Date.now());
  ep = r.next;
  if (r.notify && w && w.rain_in_min !== null) tell(umbrella(w.rain_in_min), "soon", 8000);
}

export function init(layout: () => void) {
  relayout = layout;
  void listen<Wx | null>("weather", ({ payload }) => apply(payload));
  invoke<Wx | null>("weather_now").then((w) => { if (validWx(w) && !wx) { wx = w; paint(); } }, () => {});
  window.addEventListener("mimi-lang", paint);
  paint();
}
