// The update flow on the page: the panel (#upd, mode "update"), the pill (strip kind "update", strip.ts) and the events from Rust (updater.rs).
// update-state.ts holds the rules; this file paints them. Only transform and opacity move; the glaze changes on a percent event, the slosh is 3 stepped frames a second at most (update.css).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { S } from "./state";
import { t, type Key } from "./i18n";
import { fallback, notes } from "./whatsnew-notes";
import { bowlLevel, doneMode, gearState, initial, noNumber, panelShown as shown, pillShown, running, step, failKey, type Ev, type Upd } from "./update-state";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const SVG = "http://www.w3.org/2000/svg", SEGS = 48, HOLD_MS = { fail: 60_000, done: 20_000 };
const ICON = { dl: '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>', check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>', box: '<path d="M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8"/>' };

let u: Upd = initial(), found: string | null = null, note = "", render = () => {}, closeIsland = () => {}, holdTimer = 0, autoTimer = 0, said = "", dlFail = "", popNext = false;
const panel = $("#upd"), bowl = $("#upd-bowl"), ring = document.querySelector("#upd-ring") as unknown as SVGSVGElement, segs: SVGPathElement[] = [];

const apply = (e: Ev, draw = true) => {
  const was = u;
  u = step(u, e);
  if (u === was) return;
  clearTimeout(holdTimer);
  holdTimer = 0; // armed again when the pill is on screen (pillOn)
  if (u.state !== was.state) dlFail = "";
  if (u.state !== "done" || !u.panel) { clearTimeout(autoTimer); autoTimer = 0; }
  paint();
  if (e.t === "failed" && u.panel && S.open && panel.contains(document.activeElement)) focusSoon("#upd-retry"); // the keys changed: the keyboard follows to Try again
  window.dispatchEvent(new Event("mimi-update"));
  if (draw) render();
};

const focusSoon = (sel: string) => window.setTimeout(() => $(sel).focus({ preventScroll: true }), 120);
/** The pill of a failed or finished update stays for a while once it is on screen (not while Mimi is open and shows something else). */
function armHold() {
  if (holdTimer || !u.pillHold || u.panel || (u.state !== "fail" && u.state !== "done")) return;
  holdTimer = window.setTimeout(() => { holdTimer = 0; apply({ t: "expire" }); }, HOLD_MS[u.state]);
}
/** The panel is open on an open island (a closed island drops it: Done is shown once). */
export function panelShown(): boolean {
  if (u.panel && !S.open) apply({ t: "close" }, false);
  return shown(u, S.open);
}
/** The strip pill is on: the update runs behind a closed panel, or a failed or finished one is still held. */
export function pillOn(): boolean {
  panelShown();
  const on = pillShown(u, S.open);
  if (on) armHold();
  return on;
}
/** Another section opens (tray Settings, Ctrl+Alt+N, a dropped file): the panel closes, the download goes on, the pill shows when Mimi closes. */
export const yieldPanel = () => { if (u.panel) apply({ t: "close" }, false); };
export const state = () => u.state;
export const isRunning = () => running(u);
export const failed = () => u.state === "fail";
/** The update that waits (found by a check), or null. */
export const available = () => found;
/** What the Home gear and the Settings card show (update.ts). */
export const gear = () => gearState(u, found);
/** The whole percent of the download, or null when there is no number yet (starting, or an unknown size). */
export const percent = () => (u.state === "down" && !noNumber(u) ? u.pct : u.state === "inst" ? 100 : null);
/** A new update was found since the last call (one short pop on the gear). */
export const takePop = () => { const p = popNext; popNext = false; return p; };
/** The short reason of a failure for the Settings card. */
export const reason = () => t((dlFail ? "upd.c_open" : "upd.c_" + u.kind) as Key);
/** The raw error text for Settings (never in the panel). */
export const detail = () => dlFail || u.detail;
export const version = () => u.version || found || "";

/** Starts the download (or, when one runs, only opens the panel). One download at a time. kbd: opened by the keyboard, so the focus goes to Back. */
export function start(v?: string, kbd = false) {
  const ver = v || found || u.version;
  if (running(u)) return open(kbd);
  if (!ver && u.state !== "fail") return; // a failed attempt may run again with no version: Rust then checks first
  S.open = true;
  apply({ t: "start", version: ver }, false);
  if (kbd) focusSoon("#upd-back");
  invoke("update_install").catch((e: unknown) => {
    const x = (e && typeof e === "object" ? e : {}) as { kind?: string; detail?: string };
    if (x.kind === "busy") return void sync(); // a download of this run is going on (e.g. the page was reloaded): join it
    if (x.kind === "none") { found = null; apply({ t: "clear" }); return void window.dispatchEvent(new Event("mimi-update")); } // a new check found nothing: up to date
    apply({ t: "failed", kind: x.kind ?? "other", detail: String(x.detail ?? e).slice(0, 200) });
  });
  render();
}
/** The download Rust runs now (or how the last one ended): a reloaded page joins it. */
type Status = { state: string; pct: number; version: string; kind: string; detail: string };
function join(s: Status) {
  if (s.state === "down" || s.state === "inst" || s.state === "fail") apply({ t: "resume", state: s.state, version: s.version, pct: s.pct, kind: s.kind, detail: s.detail.slice(0, 200) });
}
function sync() {
  invoke<Status>("update_status").then((s) => {
    if (u.state === "idle") return join(s);
    if (s.state === "down") apply({ t: "progress", pct: s.pct });
    else if (s.state === "inst") apply({ t: "installing" });
    else if (s.state === "fail") apply({ t: "failed", kind: s.kind, detail: s.detail.slice(0, 200) });
  }, () => {});
}
/** A click on the pill. */
export function open(kbd = false) { S.open = true; apply({ t: "open" }); if (kbd) focusSoon("#upd-back"); }
/** "Download": the release page, opened by Rust in the browser (the tag page of the version, else the fixed releases page). The page sends no URL. A browser that did not open is said, not swallowed. */
export const download = () => {
  invoke("update_download_page").then(() => { if (dlFail) { dlFail = ""; paint(); window.dispatchEvent(new Event("mimi-update")); } }, (e: unknown) => { dlFail = String(e).slice(0, 120); paint(); window.dispatchEvent(new Event("mimi-update")); });
};
/** After the restart: the Done look once, with the line of this release. An open (or tucked) Mimi is not covered and gets no focus: only the pill, when it closes. A panel that opened by itself closes after about 20 s, not while it is hovered or has the focus. */
export function showDone(v: string) {
  note = notes()[v] ?? fallback();
  const quiet = doneMode(S.open, S.tucked) === "pill";
  if (!quiet) S.open = true;
  apply({ t: "done", version: v, quiet });
  if (!quiet) autoClose();
}
function autoClose() {
  clearTimeout(autoTimer);
  autoTimer = window.setTimeout(() => {
    autoTimer = 0;
    if (u.state !== "done" || !u.panel) return;
    if (S.hovered || panel.contains(document.activeElement)) return autoClose();
    apply({ t: "close" }, false);
    closeIsland();
  }, HOLD_MS.done);
}

// ---- words ----
const key = (p: string) => t((p + u.state) as Key, { v: u.version });
export const pillLeft = () => t(("upd.pill_" + u.state) as Key);
export function pillRight(): string {
  if (u.state === "down") return noNumber(u) ? "" : u.pct + "%";
  return u.state === "inst" ? "Mimi " + u.version : u.state === "done" ? u.version : "";
}
const sub = () => (u.state === "fail" ? (dlFail ? t("upd.f_open") : t(failKey(u.kind) as Key)) : u.state === "down" && !u.unknown && u.pct === 0 ? t("upd.sub_start") : key("upd.sub_"));

// ---- paint ----
const svg = (p: string, cls = "ic") => `<svg class="${cls}" viewBox="0 0 24 24" aria-hidden="true">${p}</svg>`;
function bowlContent(): string {
  if (u.state === "down" && !noNumber(u)) return `<span>${u.pct}<small>%</small></span>`;
  return u.state === "fail" ? "<span>!</span>" : svg(u.state === "done" ? ICON.check : u.state === "inst" ? ICON.box : ICON.dl);
}
function paintRing() {
  const done = u.state === "inst" || u.state === "done", all = done ? SEGS : (u.pct * SEGS) / 100;
  ring.classList.toggle("unk", u.state === "down" && noNumber(u));
  ring.classList.toggle("work", u.state === "inst");
  ring.classList.toggle("done", u.state === "done"); // a solid ring
  ring.classList.toggle("bad", u.state === "fail");
  const n = u.state === "fail" ? Math.max(1, Math.floor((u.pct * SEGS) / 100)) : all;
  const fl = Math.floor(n);
  for (let i = 0; i < SEGS; i++) {
    const o = String(i < fl ? 1 : i === fl ? +(n - fl).toFixed(2) : 0); // the current segment fills in part
    if (segs[i].dataset.o !== o) { segs[i].dataset.o = o; segs[i].style.opacity = o; }
  }
  ring.setAttribute("aria-label", pillLeft());
  if (u.state === "down" && !noNumber(u)) { ring.setAttribute("aria-valuenow", String(u.pct)); ring.setAttribute("aria-valuetext", t("upd.pct_aria", { n: u.pct })); } else { ring.removeAttribute("aria-valuenow"); ring.removeAttribute("aria-valuetext"); }
}
function paint() {
  if (u.state === "idle") { panel.dataset.state = "idle"; return; }
  panel.dataset.state = u.state;
  panel.classList.toggle("unk", u.state === "down" && noNumber(u));
  panel.classList.toggle("live", u.state === "down" || u.state === "inst");
  panel.style.setProperty("--v", String(bowlLevel(u))); // 100 empty, 0 full (update.css)
  for (const id of ["#upd-t1", "#upd-t2"]) $(id).innerHTML = bowlContent();
  $("#upd-chip").textContent = ("Mimi " + u.version).trim();
  $("#upd-title").textContent = key("upd.title_");
  const s = $("#upd-sub");
  s.textContent = sub();
  s.classList.toggle("bad", u.state === "fail");
  const n = $("#upd-note");
  n.hidden = u.state !== "done" || !note;
  n.textContent = u.state === "done" ? note : "";
  if (u.state === "down" && !noNumber(u)) { bowl.setAttribute("aria-valuenow", String(u.pct)); bowl.setAttribute("aria-valuetext", t("upd.pct_aria", { n: u.pct })); } else { bowl.removeAttribute("aria-valuenow"); bowl.removeAttribute("aria-valuetext"); }
  const say = u.state + (u.state === "fail" ? u.kind + dlFail : "");
  if (say !== said) { said = say; $("#upd-live").textContent = key("upd.title_") + ". " + sub(); } // a state change is read out; a new percent is not
  paintRing();
}
/** What the face shows. */
export const mood = (): string => (u.state === "fail" ? "m-worried" : u.state === "done" ? "m-happy" : "");

export function init(h: { render: () => void; home: () => void; close: () => void }) {
  render = h.render;
  closeIsland = h.close;
  for (let i = 0; i < SEGS; i++) {
    const p = document.createElementNS(SVG, "path");
    p.setAttribute("d", "M35 1.5H52A17.5 17.5 0 0 1 52 36.5H18A17.5 17.5 0 0 1 18 1.5Z");
    p.setAttribute("pathLength", "100");
    p.setAttribute("class", "sg");
    p.setAttribute("stroke-width", "3");
    p.setAttribute("stroke-linecap", "butt");
    p.setAttribute("stroke-dasharray", (100 / SEGS * 0.78).toFixed(3) + " 200");
    p.setAttribute("stroke-dashoffset", (-(i * 100) / SEGS).toFixed(3));
    p.dataset.o = "0";
    segs.push(p);
  }
  const track = document.createElementNS(SVG, "path");
  track.setAttribute("d", "M35 1.5H52A17.5 17.5 0 0 1 52 36.5H18A17.5 17.5 0 0 1 18 1.5Z");
  track.setAttribute("class", "rtk");
  track.setAttribute("stroke-width", "3");
  const g = document.createElementNS(SVG, "g");
  g.setAttribute("class", "sgs");
  g.append(...segs);
  ring.append(track, g);
  void listen<string>("update-ready", ({ payload }) => {
    if (found !== payload) { popNext = true; $("#upd-live").textContent = t("upd.card_ready", { v: payload }); said = ""; } // a new update: one short pop and one announcement
    found = payload;
    window.dispatchEvent(new Event("mimi-update"));
  });
  void listen("update-none", () => { // the update is gone (a newer check found nothing): the gear, the card and a failure of it go too; a running download goes on
    found = null;
    if (u.state === "fail") apply({ t: "clear" }); // draws again: an open failed panel and a failed pill go
    window.dispatchEvent(new Event("mimi-update"));
  });
  void listen<string>("update-ended", ({ payload }) => { // Rust: this attempt ended with nothing to install (a reloaded page still showed "Starting...")
    if (payload !== "none") return;
    found = null;
    if (u.state !== "idle") apply({ t: "clear" });
    window.dispatchEvent(new Event("mimi-update"));
  });
  void listen<{ kind: string; detail: string }>("update-failed", ({ payload }) => apply({ t: "failed", kind: payload.kind, detail: String(payload.detail).slice(0, 200) }));
  invoke<string | null>("update_pending").then((v) => { found = v; window.dispatchEvent(new Event("mimi-update")); }, () => {});
  sync(); // a page that was reloaded in the middle of a download joins it
  void listen<number>("update-progress", ({ payload }) => apply({ t: "progress", pct: Number(payload) }));
  void listen("update-installing", () => apply({ t: "installing" }));
  window.addEventListener("mimi-lang", () => { if (u.state !== "idle") { said = ""; paint(); } });
  // Back (and Esc, which presses it) goes to Home like every section (main.ts HOME_BACKS sets the menu pin first). The download goes on; when Mimi closes, the pill shows.
  $("#upd-back").addEventListener("click", () => { h.home(); apply({ t: "close" }); });
  $("#upd-ok").addEventListener("click", () => { apply({ t: "dismiss" }, false); h.home(); h.close(); });
  for (const id of ["#upd-retry", "#upd-p-retry"]) $(id).addEventListener("click", (e) => start(undefined, e.detail === 0));
  for (const id of ["#upd-dl", "#upd-p-dl"]) $(id).addEventListener("click", download);
}
