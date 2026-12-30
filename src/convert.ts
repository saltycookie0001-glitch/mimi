// File converter ("Gulp"): drag a file onto Mimi (or Browse), pick what it becomes, Mimi chews
// (converts in Rust with the converting-files skill) and hands back the new file as a ticket.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as sounds from "./sounds";
import { written } from "./prefs";
import { t as tr, te, tp, type Key } from "./i18n";
import * as eyes from "./eyes";

type Phase = "" | "pick" | "chew" | "ticket";
export type ConvMode = "gulp" | "convert" | "chew" | "ticket";

// Targets per source type: [extension, what it is for]. The first ones show; "More" shows all.
const DOC: [string, string][] = [["pdf", "to share"], ["docx", "Word"], ["odt", "LibreOffice"], ["txt", "plain text"], ["md", "notes"], ["html", "web page"], ["rtf", "rich text"], ["epub", "e-book"]];
const GROUPS: [string[], [string, string][]][] = [
  [["docx", "doc", "odt", "rtf", "md", "markdown", "html", "htm", "txt", "rst", "epub", "tex"], DOC],
  [["xlsx", "xls", "ods"], [["pdf", "to share"], ["csv", "plain table"], ["xlsx", "Excel"], ["ods", "LibreOffice"], ["md", "notes"], ["html", "web page"]]],
  [["csv", "tsv"], [["xlsx", "Excel"], ["ods", "LibreOffice"], ["pdf", "to share"]]],
  [["pptx", "ppt", "odp"], [["pdf", "to share"], ["pptx", "PowerPoint"], ["odp", "LibreOffice"]]],
  [["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "avif", "heic", "ico"],
    [["png", "sharp"], ["jpg", "small photo"], ["webp", "web, tiny"], ["pdf", "document"], ["avif", "smallest"], ["ico", "icon"], ["gif", "old web"], ["bmp", "raw"], ["tiff", "print"], ["mp4", "video"]]],
  [["mp3", "wav", "flac", "ogg", "oga", "m4a", "aac", "opus", "wma"], [["mp3", "plays anywhere"], ["wav", "no loss, big"], ["flac", "no loss"], ["m4a", "Apple"], ["ogg", "open"], ["opus", "tiny voice"]]],
  [["mp4", "mkv", "webm", "mov", "avi", "flv", "m4v"], [["mp4", "plays anywhere"], ["gif", "animation"], ["mp3", "just the sound"], ["webm", "web"], ["mkv", "keep all"], ["mov", "Apple"], ["png", "one picture"]]],
];
// The tools each group above needs (index for index). convert_setup.rs installs them.
// Sheets -> md/html go through Pandoc; an image -> mp4 (gif only) needs FFmpeg.
const NEED = [["pandoc", "libreoffice"], ["libreoffice", "pandoc"], ["libreoffice"], ["libreoffice"], [], ["ffmpeg"], ["ffmpeg"]];
// Pictures (group 4): Mimi converts these pairs itself (convert/pics.rs). ImageMagick is only for the
// rest (heic or avif in; webp or avif out); FFmpeg only for gif -> mp4. Keep PIC_IN/PIC_OUT in step with pics.rs.
const PICS = 4;
const PIC_IN = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "ico"], PIC_OUT = ["png", "jpg", "bmp", "gif", "tiff", "ico", "avif", "pdf"];
const LABEL: Record<string, string> = { pandoc: "Pandoc", libreoffice: "LibreOffice", imagemagick: "ImageMagick", ffmpeg: "FFmpeg" };
const SAME: Record<string, string> = { jpeg: "jpg", htm: "html", markdown: "md", tif: "tiff" };
const TILE_ROW = 58, SHOWN = 5;
// The short "what is it for" words under each format; the brand names (Word, Excel, Apple...) stay as they are.
const WHAT: Record<string, Key> = {
  "to share": "conv.w_share",
  "plain text": "conv.w_plain_text",
  "notes": "conv.w_notes",
  "web page": "conv.w_web_page",
  "rich text": "conv.w_rich_text",
  "e-book": "conv.w_ebook",
  "plain table": "conv.w_plain_table",
  "sharp": "conv.w_sharp",
  "small photo": "conv.w_small_photo",
  "web, tiny": "conv.w_web_tiny",
  "document": "conv.w_document",
  "smallest": "conv.w_smallest",
  "icon": "conv.w_icon",
  "old web": "conv.w_old_web",
  "raw": "conv.w_raw",
  "print": "conv.w_print",
  "video": "conv.w_video",
  "plays anywhere": "conv.w_anywhere",
  "no loss, big": "conv.w_lossless_big",
  "no loss": "conv.w_lossless",
  "open": "conv.w_open",
  "tiny voice": "conv.w_voice",
  "animation": "conv.w_animation",
  "just the sound": "conv.w_sound_only",
  "web": "conv.w_web",
  "keep all": "conv.w_keep_all",
  "one picture": "conv.w_one_picture",
};
const what = (s: string) => (s in WHAT ? tr(WHAT[s]) : s);

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mimi = $("#mimi"), title = $("#cv-title"), fileEl = $("#cv-file"), tiles = $("#cv-tiles"), drop = $("#cv-drop");
const chewText = $("#chew-text"), ticket = $("#ticket");
const tkIc = $("#tk-ic"), tkName = $("#tk-name"), tkSub = $("#tk-sub"), tkOpen = $("#tk-open"), tkFolder = $("#tk-folder");

let phase: Phase = "", gulping = false, file = "", more = false;
let result = { name: "", ext: "", bytes: 0, err: "", ok: true }; // texts are made when painted, so they follow the language
let tools: string[] | null = null, setup = "", setupErr = "";
let ticketTimer = 0, gulpTimer = 0, hooks = { layout: () => {}, open: () => {}, canEat: () => true };

const base = (p: string) => p.split(/[\\/]/).pop() || p;
const extOf = (p: string) => { const m = /\.([^.\\/]+)$/.exec(p); return m ? m[1].toLowerCase() : ""; };
const norm = (e: string) => SAME[e] ?? e;
const size = (b: number) => (b < 1024 ? tr("conv.b", { n: b }) : b < 1048576 ? tr("conv.kb", { n: Math.round(b / 1024) }) : tr("conv.mb", { n: (b / 1048576).toFixed(1) }));

/** The formats this file can become; the last one picked for this type comes first. */
function targets(src: string): [string, string][] {
  const g = GROUPS.find(([from]) => from.includes(src));
  if (!g) return [];
  // LibreOffice has no Markdown export, and Pandoc cannot read ods or xls (tested 2026-12-16).
  let list = g[1].filter(([t]) => t !== norm(src) && !(t === "mp4" && src !== "gif") && !(t === "md" && (src === "ods" || src === "xls")));
  const last = localStorage.getItem("mimi.conv." + src);
  const i = list.findIndex(([t]) => t === last);
  if (i > 0) list = [list[i], ...list.slice(0, i), ...list.slice(i + 1)];
  return list;
}

const lacking = (names: string[]) => (tools ? names.filter((t) => !tools!.includes(t)) : []); // empty until the check is back
/** Tools this file type needs for every target that the PC does not have. */
function missing(src: string): string[] {
  const i = GROUPS.findIndex(([from]) => from.includes(src));
  if (i < 0) return [];
  return lacking(i !== PICS ? NEED[i] : PIC_IN.includes(src) ? [] : ["imagemagick"]);
}
/** Tools that one target needs (a picture to jpg needs none; webp needs ImageMagick). */
function missingFor(src: string, target: string): string[] {
  if (!GROUPS.some(([from], i) => i === PICS && from.includes(src))) return [];
  return lacking(target === "mp4" ? ["ffmpeg"] : PIC_IN.includes(src) && PIC_OUT.includes(target) ? [] : ["imagemagick"]);
}
function checkTools() {
  invoke<{ have: string[] }>("convert_tools").then((t) => { tools = t.have; paint(); hooks.layout(); }, () => {});
}
async function install(names: string[]) {
  if (setup) return;
  setup = tr("conv.starting"); setupErr = "";
  paint();
  try {
    tools = (await invoke<{ have: string[] }>("convert_install", { tools: names })).have;
  } catch (e) {
    setupErr = te(e).slice(0, 80);
  }
  setup = "";
  eyes.setProgress(null);
  paint(); hooks.layout();
}
/** A tile whose tool is missing: install it, then convert. */
async function installThen(names: string[], target: string) {
  const f = file; // the user may have picked another file while the tool installed
  await install(names);
  if (file === f && !lacking(names).length) void go(target);
}

export function mode(): ConvMode | null {
  // With the pick panel open, Mimi keeps its size and lights the drop box (the target stays under the cursor).
  if (gulping && phase !== "pick") return "gulp";
  return phase === "pick" ? "convert" : phase === "chew" ? "chew" : phase === "ticket" ? "ticket" : null;
}
export function mood(m: string) {
  return m === "gulp" ? "m-surprised" : m === "chew" ? "m-focused" : m === "convert" || m === "ticket" ? "m-happy" : "";
}
/** Height of the pick panel (the "convert" mode). */
export function height() {
  if (!file) return 172;
  const n = missing(extOf(file)).length ? 1 : Math.min(targets(extOf(file)).length, more ? 99 : SHOWN + 1);
  return 92 + Math.max(1, Math.ceil(n / 3)) * TILE_ROW;
}
/** main.ts calls this when Mimi leaves the pick panel (the mouse left): drop the half-done pick. */
export function leftPick() { if (phase === "pick") { phase = ""; file = ""; } }
/** True when (x, y) is over the ticket, so the window keeps the mouse there. */
export function overTicket(x: number, y: number) {
  if (phase !== "ticket") return false;
  const r = ticket.getBoundingClientRect();
  return x >= r.left - 6 && x <= r.right + 6 && y >= r.top - 6 && y <= r.bottom + 6;
}

function paint() {
  const src = extOf(file), list = file ? targets(src) : [];
  title.textContent = !file ? tr("conv.feed_me") : list.length ? tr("conv.what_become") : tr("conv.cant_eat");
  fileEl.textContent = file ? base(file) : tr("conv.drop_hint");
  drop.style.display = file ? "none" : "";
  drop.classList.toggle("hot", gulping);
  drop.textContent = gulping ? tr("conv.yum") : tr("conv.drop_it");
  if (setup) title.textContent = setup;
  else if (setupErr) title.textContent = setupErr;
  const miss = list.length ? missing(src) : [];
  if (miss.length) {
    // First use on this PC: one tile installs what this file type needs (free, once).
    title.textContent = tr("conv.need_tools");
    const names = miss.map((x) => LABEL[x]).join(", ");
    const b = tile(setup ? tr("conv.installing") : tr("conv.install"), setup || setupErr || tr("conv.free_once", { what: names }), () => install(miss));
    b.disabled = !!setup;
    b.classList.add("wide");
    tiles.replaceChildren(b);
    return paintRest();
  }
  const shown = more || list.length <= SHOWN + 1 ? list : list.slice(0, SHOWN);
  tiles.replaceChildren(...shown.map(([ext, why]) => {
    const m = missingFor(src, ext);
    return m.length ? tile(ext.toUpperCase(), tr("conv.needs", { what: m.map((x) => LABEL[x]).join(", ") }), () => void installThen(m, ext)) : tile(ext.toUpperCase(), what(why), () => go(ext));
  }));
  if (shown.length < list.length) tiles.append(tile(tr("conv.more"), tp("conv.more_types", list.length - SHOWN), () => { more = true; paint(); hooks.layout(); }));
  paintRest();
}
function paintRest() {
  chewText.textContent = phase === "chew" ? tr("conv.chewing", { name: base(file) }) : "";
  mimi.classList.toggle("chewing", phase === "chew");
  ticket.classList.toggle("on", phase === "ticket");
  ticket.classList.toggle("bad", !result.ok);
  tkIc.textContent = result.ok ? result.ext.toUpperCase() : "!";
  tkName.textContent = result.ok ? result.name : tr("conv.failed");
  tkSub.textContent = result.ok ? tr("conv.next_to", { size: size(result.bytes) }) : result.err;
  tkOpen.style.display = tkFolder.style.display = result.ok ? "" : "none";
}
function tile(big: string, small: string, onClick: () => void) {
  const b = document.createElement("button");
  b.className = "tile";
  const t = document.createElement("b"), s = document.createElement("small");
  t.textContent = big; s.textContent = small;
  b.append(t, s);
  b.addEventListener("click", onClick);
  return b;
}

function choose(path: string) {
  file = path; more = false; phase = "pick"; setupErr = "";
  checkTools();
  hideTicket();
  hooks.open();
  paint(); hooks.layout();
}
async function go(target: string) {
  const src = extOf(file), from = file;
  localStorage.setItem("mimi.conv." + src, target);
  written();
  phase = "chew";
  paint(); hooks.layout();
  try {
    const [out, bytes] = await invoke<[string, number]>("convert_file", { input: from, target });
    result = { name: base(out), ext: target, bytes, err: "", ok: true };
  } catch (e) {
    result = { name: "", ext: "", bytes: 0, err: te(e).slice(0, 90), ok: false };
  }
  phase = "ticket"; file = "";
  sounds.play(result.ok ? "done" : "error");
  paint(); hooks.layout();
  armTicket(20000);
}
function armTicket(ms: number) { clearTimeout(ticketTimer); ticketTimer = window.setTimeout(hideTicket, ms); }
function hideTicket() {
  clearTimeout(ticketTimer);
  if (phase !== "ticket") return;
  phase = "";
  paint(); hooks.layout();
}

export function init(h: typeof hooks) {
  hooks = h;
  window.addEventListener("mimi-lang", paint);
  paint();
  checkTools();
  void listen<{ name: string; n: number; total: number }>("conv-setup", ({ payload: p }) => {
    if (setup) { setup = tr("conv.setup_step", { name: p.name, n: p.n, total: p.total }); eyes.setProgress(p.total ? (p.n - 1) / p.total : null); } // a late event must not undo the end
    paint();
  });
  for (const b of document.querySelectorAll(".conv-open")) b.addEventListener("click", () => { file = ""; phase = "pick"; hooks.open(); paint(); hooks.layout(); });
  // Back: leave the pick panel; Mimi stays open and shows Spotify, the music card or home again.
  $("#cv-back").addEventListener("click", () => { phase = ""; file = ""; more = false; paint(); hooks.layout(); });
  $("#cv-browse").addEventListener("click", () => invoke<string | null>("convert_browse").then((p) => p && choose(p), () => {}));
  tkOpen.addEventListener("click", () => { invoke("convert_open", { folder: false }).catch(() => {}); hideTicket(); });
  tkFolder.addEventListener("click", () => { invoke("convert_open", { folder: true }).catch(() => {}); hideTicket(); });
  $("#tk-close").addEventListener("click", hideTicket);
  // The ticket stays while the mouse is on it, and folds away a little after it leaves.
  ticket.addEventListener("pointerenter", () => clearTimeout(ticketTimer));
  ticket.addEventListener("pointerleave", () => phase === "ticket" && armTicket(6000));
  // Files dragged over Mimi come from Rust (src-tauri/src/drop.rs), not from Tauri's own drop
  // events: those never reached Mimi (wry misses the WebView2 window under the cursor).
  void listen<{ kind: "enter" | "over" | "leave" | "drop"; paths: string[] }>("file-drag", ({ payload: p }) => {
    const busy = phase === "chew" || !hooks.canEat();
    if (p.kind === "enter" || p.kind === "over") {
      if (busy) return;
      // Rust repeats "over" (every 300 ms) during a drag: if it stops with no "leave", close the mouth again.
      clearTimeout(gulpTimer);
      gulpTimer = window.setTimeout(() => { if (gulping) { gulping = false; paint(); hooks.layout(); } }, 3000);
      if (!gulping) { gulping = true; paint(); hooks.layout(); }
    } else {
      clearTimeout(gulpTimer);
      gulping = false;
      // ponytail: one file at a time (the first one). Upgrade: a list like design B for many files.
      if (p.kind === "drop" && !busy && p.paths[0]) choose(p.paths[0]); else { paint(); hooks.layout(); }
    }
  });
  // Register the drop target once the webview windows exist, and again a little later in case
  // WebView2 makes its inner window late.
  const attach = () => invoke("drop_attach").catch(() => {});
  attach();
  setTimeout(attach, 1500);
}
