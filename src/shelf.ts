// Screenshot shelf: snips from Win+Shift+S pop up here. Drag one out into any app, copy its text,
// make a JPG or PDF, pin it. Rust (shelf.rs) keeps the files; this file is the panel.
import * as presses from "./press"; // not "press": this file has a press() function
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { $ } from "./state";
import * as prefs from "./prefs";
import * as sounds from "./sounds";
import { cleanNote, formatCount, ocrMessage, shelfLayout, type Chip } from "./shelf-util";
import { t, te } from "./i18n";
import { itemEl, noteEl, type Item } from "./shelf-view";
import * as beam from "./beam";
import { BEAM_H, dropPath } from "./beam-util";

const POP_MS = 7000;
let hooks = { layout: () => {}, open: () => {}, checkHover: () => {}, hovered: () => false, close: () => {}, mode: () => "" };
let items: Item[] = [], on = false, popUntil = 0, popTimer = 0, msgTimer = 0, dragId = "", note = "", quick = false, closeTimer = 0;
const busy = new Set<string>();
const list = $("#sh-items"), msg = $("#sh-msg"), fix = $<HTMLButtonElement>("#sh-fix"), tile = $("#m-shelf-n");
const noteIn = $<HTMLInputElement>("#sh-note"), notesEl = $("#sh-notes");
const shots = () => items.filter((i) => i.kind !== "note");
const notes = () => items.filter((i) => i.kind === "note");

export const active = () => on;
export const popping = () => Date.now() < popUntil;
export const dragging = () => !!dragId;
export const height = () => (beam.active() ? BEAM_H : shelfLayout(shots().length, notes().length).height);

export function setActive(v: boolean) {
  if (on === v) {
    if (!v) { popUntil = 0; clearTimeout(popTimer); } // Back or Esc on a popped shelf ends the pop
    return hooks.layout();
  }
  on = v;
  if (v) { popUntil = 0; hooks.open(); }
  else {
    say("");
    noteIn.blur();
    if (quick) { quick = false; void invoke("note_release").catch(() => {}); } // the keyboard goes back to the last app
  }
  paint();
  hooks.layout();
}

/** Opens the shelf with the note field ready (the key you typed on the menu, or Ctrl+Alt+N from anywhere). */
function openNote(first = "", fromHotkey = false) {
  clearTimeout(closeTimer);
  closeTimer = 0;
  // A tour, notice, ring or the alarm panel covers the shelf: the field would be hidden, so give the keyboard back.
  if (fromHotkey && ["tour", "notice", "ring", "alarms"].includes(hooks.mode())) { void invoke("note_release").catch(() => {}); return; }
  quick = fromHotkey;
  setActive(true);
  if (first) noteIn.value = cleanNote(noteIn.value + first);
  setTimeout(() => { noteIn.focus(); noteIn.setSelectionRange(noteIn.value.length, noteIn.value.length); }, 250); // after the panel shows
}

function finishNote(saved: boolean) {
  noteIn.blur();
  if (quick) closeTimer = window.setTimeout(() => { closeTimer = 0; hooks.close(); }, saved ? 700 : 0); // opened by the hotkey: close again and give the keyboard back
}

function addNote() {
  const text = cleanNote(noteIn.value);
  if (!text) return finishNote(false);
  invoke("shelf_add_note", { text }).then(() => { noteIn.value = ""; say(t("shelf.saved"), 1500); sounds.play("note"); finishNote(true); }, (e) => say(te(e).slice(0, 60)));
}

/** A click on the popped shelf keeps it open, like any panel. */
export function keep() {
  if (!on) setActive(true);
}

function say(text: string, ms = 4000, fixChip = false) {
  clearTimeout(msgTimer);
  note = text;
  fix.hidden = !fixChip;
  if (text) msgTimer = window.setTimeout(() => say(""), ms);
  paint();
}

const copyNote = (text: string) => invoke("clipboard_write", { text }).then(() => say(t("shelf.copied")), () => say(t("shelf.copy_failed")));
const delNote = (id: string) => { keep(); invoke("shelf_delete", { id }).catch(() => {}); };

function paint() {
  const n = items.length, pics = shots(), nts = notes();
  tile.textContent = formatCount(n);
  msg.textContent = note || (pics.length ? t("shelf.drag_hint") : "");
  const lay = shelfLayout(pics.length, nts.length);
  notesEl.replaceChildren(...nts.map((it) => noteEl(it, { copy: copyNote, del: delNote })));
  notesEl.style.maxHeight = lay.notesMax + "px";
  notesEl.hidden = !nts.length;
  if (dragId) return; // the thumbnail under the cursor must not be replaced mid-drag
  list.replaceChildren();
  list.hidden = !pics.length && !!nts.length; // notes only: no empty picture block
  if (!pics.length) {
    const e = document.createElement("div");
    e.className = "sh-empty t2";
    e.textContent = t("shelf.empty_hint");
    list.append(e);
    return;
  }
  for (const it of pics) {
    list.append(itemEl(it, { chip, pin, del, open, phone, press }, busy.has(it.id)));
  }
}

let refreshSeq = 0;
async function refresh() {
  const mine = ++refreshSeq;
  let next: Item[];
  try { next = await invoke<Item[]>("shelf_list"); } catch { next = []; }
  if (mine !== refreshSeq) return; // a newer refresh is on its way; never show an older list
  items = next;
  paint();
  hooks.layout(); // the notes can change the panel height
}

async function chip(id: string, c: Chip) {
  keep();
  if (busy.has(id)) return;
  if (c === "open") return open(id);
  busy.add(id);
  paint();
  try {
    if (c === "text") {
      const r = await invoke<{ chars: number }>("shelf_ocr", { id });
      say(ocrMessage(r.chars));
    } else {
      await invoke("shelf_convert", { id, target: c });
      say(c === "pdf" ? t("shelf.pdf_ready") : t("shelf.jpg_ready"));
    }
  } catch (e) {
    const s = String(e);
    s === "no-language" ? say(t("shelf.no_language"), 8000, true) : say(te(e).slice(0, 60));
  }
  busy.delete(id);
  paint();
}

const pin = (id: string, v: boolean) => { keep(); invoke("shelf_pin", { id, on: v }).catch(() => {}); };
const del = (id: string) => { keep(); invoke("shelf_delete", { id }).catch(() => {}); };
const phone = (id: string) => { keep(); void beam.begin({ id }); };
const open = (id: string) => { keep(); invoke("shelf_open", { id }).catch((e) => say(te(e).slice(0, 60))); };

/** Press on a thumbnail: a move of more than 8 px starts a real file drag to other programs. */
function press(id: string, e: PointerEvent) {
  keep();
  const [x0, y0] = [e.clientX, e.clientY];
  const move = (m: PointerEvent) => {
    if ((m.buttons & 1) === 0) return stop();
    if (Math.hypot(m.clientX - x0, m.clientY - y0) <= 8) return;
    stop();
    dragId = id;
    // Resolves when the drag ends (dropped or cancelled).
    invoke("shelf_drag", { id }).catch((er) => say(te(er).slice(0, 60))).finally(() => {
      dragId = "";
      presses.up(); // the OS drag loop swallowed the release: the press is over
      hooks.checkHover();
      void refresh();
    });
  };
  const stop = () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", stop); };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", stop);
}

/** Files dragged from Explorer onto the open shelf go to the phone (Rust sends "file-drag", src-tauri/src/drop.rs). */
function watchDrops() {
  const panel = $("#shelf");
  let off = 0;
  const clear = () => { clearTimeout(off); panel.classList.remove("drop"); say(""); };
  void listen<{ kind: "enter" | "over" | "leave" | "drop"; paths: string[] }>("file-drag", ({ payload: p }) => {
    if (!on || beam.active()) return;
    if (p.kind === "enter" || p.kind === "over") {
      clearTimeout(off);
      off = window.setTimeout(clear, 3000); // Rust repeats "over"; no "leave" means the drag is gone
      if (!panel.classList.contains("drop")) { panel.classList.add("drop"); say(t("beam.drop"), 60000); }
    } else {
      clear();
      const path = dropPath(p.paths);
      if (p.kind === "drop" && path) void beam.begin({ path });
    }
  });
}

function pop() {
  popUntil = Date.now() + POP_MS;
  hooks.layout();
  clearTimeout(popTimer);
  const end = () => {
    // The cursor over Mimi keeps the pop; it ends a second after the cursor leaves.
    if ((hooks.hovered() || dragId) && !on) { popUntil = Date.now() + 1000; popTimer = window.setTimeout(end, 1000); return; }
    popUntil = 0;
    hooks.layout();
  };
  popTimer = window.setTimeout(end, POP_MS);
}

export function init(h: typeof hooks) {
  hooks = h;
  beam.init({ say, layout: () => hooks.layout(), pop: () => { if (!on) pop(); } });
  $("#sh-back").addEventListener("click", () => (beam.active() ? beam.stop() : setActive(false)));
  $("#sh-from").addEventListener("click", () => { keep(); void beam.begin(); });
  watchDrops();
  fix.addEventListener("click", () => { invoke("shelf_ocr_fix").catch(() => {}); say(""); });
  noteIn.addEventListener("keydown", (e) => {
    if (e.key === "Enter") addNote();
    else if (e.key === "Escape") { noteIn.value = ""; finishNote(false); }
  });
  // Typing on the open menu starts a note (nothing else has the keyboard).
  document.addEventListener("keydown", (e) => {
    if (hooks.mode() !== "home" || document.activeElement !== document.body || e.ctrlKey || e.altKey || e.metaKey || e.key.length !== 1 || !e.key.trim()) return;
    e.preventDefault();
    openNote(e.key);
  });
  void listen("hotkey-note", () => openNote("", true)); // Ctrl+Alt+N (Rust, lib.rs)
  // The wheel scrolls the row sideways (more than 4 items).
  list.addEventListener("wheel", (e) => { list.scrollLeft += e.deltaY; e.preventDefault(); }, { passive: false });
  const enable = (v: boolean) => invoke("shelf_enable", { on: v }).catch(() => {});
  enable(prefs.getBool("shelf", true));
  window.addEventListener("mimi-pref", (e) => {
    const d = (e as CustomEvent<{ key: string; on: boolean }>).detail;
    if (d.key === "shelf") enable(d.on);
  });
  void listen("shelf", () => void refresh());
  void listen<string>("shelf-new", () => { sounds.play("capture"); void refresh().then(() => prefs.getBool("shelf", true) && pop()); });
  window.addEventListener("mimi-lang", paint); // a new language repaints the words JS set
  void refresh();
}
