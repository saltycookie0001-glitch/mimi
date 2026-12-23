// System panel: CPU line chart, memory, network, disk and GPU. Rust (sysmon.rs) samples once a second,
// and only while this panel is open. The page keeps the last 60 CPU samples.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, locale } from "./i18n";
import { chartPoints, fmtMem, fmtRate, push } from "./sysmon-util";

type Look = { cpu: number; ram_used: number; ram_total: number; down: number; up: number; disk: number | null; gpu: number | null };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const line = $("#sm-line");
const figs = { cpu: $("#sm-cpu"), ram: $("#sm-ram"), down: $("#sm-down"), up: $("#sm-up"), disk: $("#sm-disk"), gpu: $("#sm-gpu") };

let on = false, cpu: number[] = [], last: Look | null = null;
let hooks = { layout: () => {}, open: () => {} };

export const active = () => on;

export function setActive(v: boolean) {
  if (on === v) return hooks.layout();
  on = v;
  if (v) { hooks.open(); cpu = []; last = null; }
  invoke(v ? "sysmon_start" : "sysmon_stop").catch(() => {});
  paint();
  hooks.layout();
}

function set(el: Element, label: string, value: string) {
  el.querySelector("b")!.textContent = value;
  el.setAttribute("aria-label", `${label}: ${value}`);
}

function paint() {
  const u = { kbs: t("sys.kbs"), mbs: t("sys.mbs"), gb: t("sys.gb") }, loc = locale(), p = last, dash = "–";
  line.setAttribute("points", chartPoints(cpu));
  set(figs.cpu, t("sys.cpu"), p ? p.cpu + "%" : dash);
  set(figs.ram, t("sys.memory"), p ? fmtMem(p.ram_used, p.ram_total, u, loc) : dash);
  set(figs.down, t("sys.down"), p ? fmtRate(p.down, u, loc) : dash);
  set(figs.up, t("sys.up"), p ? fmtRate(p.up, u, loc) : dash);
  set(figs.disk, t("sys.disk"), p?.disk != null ? p.disk + "%" : dash);
  set(figs.gpu, t("sys.gpu"), p?.gpu != null ? p.gpu + "%" : dash);
  figs.disk.hidden = !!p && p.disk == null; // Windows gave no counter: hide the row
  figs.gpu.hidden = !!p && p.gpu == null;
}

export function init(h: typeof hooks) {
  hooks = h;
  $("#m-sys").addEventListener("click", () => setActive(true));
  $("#sm-back").addEventListener("click", () => setActive(false));
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && on) $("#sm-back").click(); }); // the same as the back key (Home)
  void listen<Look>("sysmon", ({ payload }) => {
    if (!on) return; // a late look after the panel closed
    last = payload;
    cpu = push(cpu, payload.cpu);
    paint();
  });
  window.addEventListener("mimi-lang", paint);
  paint();
}
