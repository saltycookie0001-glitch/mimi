// Today: the to-do panel (mode "today"). Rust (todo.rs) owns the file, the day change and the due time; this file keeps the working copy, sends the whole list after every change and shows it.
// A change is final at once; the animations only show it. Save results are adopted only when no newer change is waiting, so a fast second tap is never lost.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { S } from "./state";
import { t, tp } from "./i18n";
import { tell } from "./tell";
import * as focus from "./focus";
import { dayName, parseTask, ymd, type Parsed } from "./task-parse";
import { MAX_OPEN, addTask, cleanDoc, doneList, edit, emptyDoc, finish, find, hero, isDue, isOpen, later, openCount, pin, pop, push, remove, snapshot, snooze, toTomorrow, unfinish, type Doc, type Snap, type Task } from "./today-store";
import { bar, draw, type Ctx } from "./today-view";
import * as input from "./today-input";
import { FLY_MS, fly, squash } from "./today-moment";
import { fmtCd, tileText } from "./today-util";
import { led } from "./led";

type Out = { doc: unknown; moved: number; state: string; note: string; rev?: number; merged?: number };
const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mark = $("#td-dot"), root = $("#today"), body = $("#td-body"), ttl = $("#td-title"), chip = $<HTMLButtonElement>("#td-see"), sback = $("#td-sback"), back = $("#td-back"), live = $("#td-live"), tileN = $("#m-today-n"), dot = $("#m-today .tdot");
const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const warn: Record<string, "today.w_newer" | "today.w_unreadable" | "today.w_failed"> = { newer: "today.w_newer", unreadable: "today.w_unreadable", failed: "today.w_failed" };
const notes: Record<string, "today.w_restored" | "today.w_damaged" | "today.w_repaired"> = { restored: "today.w_restored", damaged: "today.w_damaged", repaired: "today.w_repaired" };

let doc: Doc = emptyDoc(), loaded = false, status = "ok", on = false, view: "main" | "all" = "main", editId: string | null = null, newId: string | null = null, showDone = false, heroIn = false;
let undo: Snap[] = [], rev = 0, pending = 0, chain: Promise<unknown> = Promise.resolve(), starting = false, endWaiting = false, msg = "", happyUntil = 0, sig = "", tickId = 0;
let lastDone: { id: string; text: string; time: string | null } | null = null, hooks = { layout: () => {}, open: () => {}, blocked: () => false, reveal: () => {} };
let flip = false, knownRev = 0, joined: Task[] = [], dirty = false, retryMs = 2000, retryTimer = 0, quick = false, held = false, late = 0;
type Told = { id: string | null; kind: string; count: number; sentAt: number; shown: boolean; when: string };
let told: Told[] = [];

export const active = () => on;
/** Mood for her face while the Done moment shows. */
export const mood = () => (on && Date.now() < happyUntil ? "m-happy" : "");
const now = () => new Date();
const runOf = () => { const f = focus.info(); return doc.bind?.state === "run" && f?.end_at && f.end_at > Date.now() ? { left: Math.ceil((f.end_at - Date.now()) / 1000), len: f.len_min * 60 } : null; };

function paint(keepFocus = true) {
  tileText$();
  if (!on) return;
  if (held) { late = 1; return; } // a press is on: no repaint between press and release, or the click would land on a new element
  const tops = new Map<string, number>();
  if (flip) for (const r of body.querySelectorAll<HTMLElement>("[data-task][data-id]")) tops.set(r.dataset.id!, r.getBoundingClientRect().top);
  const scroll = view === "all" ? body.querySelector<HTMLElement>(".all")?.scrollTop ?? 0 : 0;
  const c: Ctx = { doc, now: now(), view, editId, newId, showDone, run: runOf(), heroIn, stars: 0 };
  const edField = body.querySelector<HTMLInputElement>(".ed"), kept = edField && editId === edField.dataset.id ? { v: edField.value, a: edField.selectionStart ?? 0, b: edField.selectionEnd ?? 0 } : null; // a repaint (the minute, a save answer) must not eat what is being typed
  const ae = document.activeElement as HTMLElement | null, id = ae && body.contains(ae) ? ae.closest<HTMLElement>("[data-id]")?.dataset.id : null, act = ae?.dataset.act ?? null;
  draw(body, c);
  bar(c, ttl, chip);
  sback.hidden = view !== "all";
  back.hidden = view === "all";
  root.dataset.view = view;
  heroIn = false;
  sig = signature();
  if (flip) { // the rows that stay slide to their new place (transform only), they do not jump
    flip = false;
    if (!reduced()) for (const r of body.querySelectorAll<HTMLElement>("[data-task][data-id]")) { const was = tops.get(r.dataset.id!), d = was === undefined ? 0 : was - r.getBoundingClientRect().top; if (Math.abs(d) > 1 && !r.classList.contains("hero")) r.animate([{ translate: `0 ${d}px` }, { translate: "0 0" }], { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" }); }
  }
  if (scroll) body.querySelector<HTMLElement>(".all")!.scrollTop = scroll;
  fadeHeads();
  if (editId) { const ed = body.querySelector<HTMLInputElement>(".ed"); if (ed && kept) { ed.value = kept.v; ed.focus(); ed.setSelectionRange(kept.a, kept.b); } else if (ed) { ed.focus(); ed.select(); } }
  else if (keepFocus && id) (body.querySelector<HTMLElement>(act ? `[data-id="${id}"][data-act="${act}"]` : `[data-task][data-id="${id}"]`) ?? body.querySelector<HTMLElement>("[data-task]"))?.focus({ preventScroll: true });
}
/** See all: a section header that sits in the fade at the bottom is hidden (a half-cut header reads badly). */
function fadeHeads() {
  const box = body.querySelector<HTMLElement>(".all");
  if (!box) return;
  const lim = box.getBoundingClientRect().bottom - 24;
  for (const s of box.querySelectorAll<HTMLElement>(".sec:not(.fold)")) s.classList.toggle("fade", s.getBoundingClientRect().bottom > lim);
  // a soft sign that more is below (the fade hides a header, so nothing else shows it): "+N more", the count of rows not seen yet
  const below = [...box.querySelectorAll<HTMLElement>("[data-task]")].filter((r) => r.getBoundingClientRect().top >= lim).length;
  let m = box.querySelector<HTMLElement>(".moreb");
  if (!m) { m = Object.assign(document.createElement("div"), { className: "moreb" }); m.append(document.createElement("span")); m.setAttribute("aria-hidden", "true"); box.append(m); }
  m.hidden = below === 0;
  m.firstElementChild!.textContent = t("today.more", { n: below });
}
function tileText$() {
  tileN.textContent = tileText(openCount(doc), doneList(doc).length);
  const due = doc.tasks.some((x) => isDue(x, now()));
  dot.hidden = !due;
  mark.hidden = !due; // a quiet mark on the closed pill while a task is due
}
const signature = () => { const n = now(), h = hero(doc, n); return [n.getHours() * 60 + n.getMinutes(), h?.id, h && isDue(h, n), !!runOf(), view].join("|"); };

// ---- saving ----
/** A failed or unreadable save keeps the list dirty and tries again (2 s, 4 s ... 30 s), so the warning is true; Back or Esc tries once more. */
function fail() {
  const first = !dirty; // one warning for one problem, not one per retry
  dirty = true;
  if (on && first) input.toast(t("today.w_failed"), [], 8000, 1);
  clearTimeout(retryTimer);
  retryTimer = window.setTimeout(() => { if (dirty && pending === 0) persist(); else if (dirty) fail(); }, retryMs);
  retryMs = Math.min(retryMs * 2, 30000);
}
function adopt(o: Out, sent: number) {
  status = o.state;
  if (o.state === "ok" && msg === t(warn.unreadable)) msg = ""; // the held file was read: its warning is old
  knownRev = Math.max(knownRev, o.rev ?? 0);
  if (o.state === "failed" || o.state === "unreadable") fail();
  else if (dirty && o.state === "ok") { dirty = false; retryMs = 2000; clearTimeout(retryTimer); if (on) input.toast(t("today.t_edited"), [], 3000, 1); }
  if (o.moved > 0) { undo = []; input.hideToast(); lastDone = null; } // a rollover ends the old Undo steps: their toast goes too
  if (o.merged) { // tasks that joined from a file that could not be read at start: added even when a newer change is waiting, so the next save keeps them
    const d = cleanDoc(o.doc, now());
    for (const x of d.tasks) if (!doc.tasks.some((y) => y.id === x.id)) { doc.tasks.push(x); joined.push(x); }
    doc.seq = Math.max(doc.seq, d.seq);
    paint();
  }
  if (pending > 0 || sent !== rev) return; // a newer change is on its way: its answer decides
  const d = cleanDoc(o.doc, now());
  if (JSON.stringify({ ...d, seq: 0 }) !== JSON.stringify({ ...doc, seq: 0 })) { doc = d; paint(); } else doc.seq = Math.max(doc.seq, d.seq);
  if (on && status === "newer") input.toast(t(warn[status]), [], 8000, 1);
}
function persist() {
  const sent = ++rev, payload = { ...JSON.parse(JSON.stringify(doc)), rev: knownRev } as Doc;
  pending++;
  chain = chain.then(() => invoke<Out>("today_save", { doc: payload })).then((o) => { pending--; adopt(o, sent); }, () => { pending--; status = "failed"; fail(); });
  tileText$();
}
/** One change: snapshot, change, save, draw. Returns whether anything changed. */
function mutate(fn: (d: Doc) => unknown): boolean {
  if (!loaded) { if (on) input.toast(t("today.w_unreadable"), [], 4000); return false; } // the list has not arrived yet: a save of an empty list would replace the real one
  const before = snapshot(doc);
  if (!fn(doc)) return false;
  flip = true;
  input.hideToast(); lastDone = null; // an Undo key only ever undoes the action its toast names: an older toast with Undo must not stay over a newer change
  push(undo, before);
  persist();
  paint();
  return true;
}

function load(o: Out) {
  doc = cleanDoc(o.doc, now());
  loaded = true; status = o.state; knownRev = o.rev ?? 0;
  msg = o.state !== "ok" && warn[o.state] ? t(warn[o.state]) : o.note && notes[o.note] ? t(notes[o.note]) : o.moved > 0 ? t("today.t_moved", { n: o.moved }) : "";
  if (o.state === "unreadable") fail(); // held at start: the retry brings the list and the reminders back without a tap
  const f = focus.info();
  if (endWaiting && doc.bind?.state === "run") { doc.bind.state = "ask"; persist(); }
  else if (doc.bind?.state === "run" && f && !focus.running() && !f.unseen) { doc.bind = null; persist(); } // a session that ended or stopped while Mimi was closed: the old link goes
  endWaiting = false;
  paint();
  if (on) flushMsg();
}
/** Shows the due notices that were not shown yet. Rust marked them as told, so none may be lost: a notice that tell.ts dropped (tucked, Settings or Ask open for over 60 s) is told again. */
const whenOf = (id: string | null) => { const k = id ? find(doc, id) : null; return k ? k.date + " " + (k.time ?? "") + " " + k.text : ""; };
function announce() {
  const n = Date.now();
  told = told.filter((x) => !x.shown && (!x.id || (isOpen(find(doc, x.id) ?? ({ done: "x" } as Task)) && whenOf(x.id) === x.when))); // a task that was snoozed, edited, finished or removed leaves the queue
  for (const x of told) {
    if (x.sentAt && n - x.sentAt < 61000) continue; // still in the queue of tell.ts (it drops an entry after 60 s)
    x.sentAt = n;
    const shown = () => { x.shown = true; };
    if (x.kind === "one" && x.id) { const k = find(doc, x.id); if (k) tell((k.time ? k.time + " · " : "") + k.text, "go", 14000, { silent: true, actions: [{ label: t("today.done"), run: () => done(k.id) }, { label: t("today.later10"), run: () => act("snooze", k.id) }] }, false, shown); }
    else tell(tp(x.kind === "several" ? "today.n_due" : "today.n_many", x.count, { n: x.count }), "go", 12000, { silent: true, action: { label: t("today.open"), run: open } }, false, shown);
  }
}
function flushMsg() { if (msg) { input.toast(msg, [], 8000); msg = ""; } }

// ---- actions ----
const rectOf = (id: string) => { const r = body.querySelector<HTMLElement>(`[data-task][data-id="${id}"]`); return (r?.querySelector(".ttl, .tx") ?? r)?.getBoundingClientRect(); };
function happy() { happyUntil = Date.now() + 600; hooks.layout(); setTimeout(hooks.layout, 650); squash(); }
function doUndo() {
  const had = lastDone;
  const keep = joined.map((x) => find(doc, x.id)).filter((c): c is Task => !!c && isOpen(c)).map((c) => ({ ...c })); // joined tasks that are still open now (not deleted, not finished)
  if (!pop(undo, doc)) return;
  for (const x of keep) if (!doc.tasks.some((y) => y.id === x.id)) doc.tasks.push(x); // they joined after the snapshot: Undo of another action must not remove them
  joined = joined.filter((x) => doc.tasks.some((y) => y.id === x.id)); // a task that is gone leaves the list for good
  lastDone = null; input.hideToast();
  flip = true; // the rows slide back
  persist(); paint();
  const x = had && find(doc, had.id);
  if (x && isOpen(x)) { const r = rectOf(x.id); const face = document.querySelector("#mimi > .face-wrap")?.getBoundingClientRect(); if (r && face) void fly(r, x.text, x.time, true, true); }
}
const undoKey = () => ({ label: t("today.undo"), run: doUndo });
function done(id: string) {
  const x = find(doc, id), r = rectOf(id), small = !!body.querySelector(`.crow[data-id="${id}"], .arow[data-id="${id}"]`);
  if (!x || x.done) return;
  if (!reduced() && hero(doc, now())?.id === id) { heroIn = true; root.dataset.late = "1"; setTimeout(() => delete root.dataset.late, 900); } // the new title comes in after the tag has left
  if (!mutate((d) => finish(d, id, now()))) { heroIn = false; delete root.dataset.late; return; }
  lastDone = { id, text: x.text, time: x.time };
  input.toast(t("today.t_done"), [undoKey()]);
  live.textContent = t("today.t_done") + " " + x.text;
  void fly(r, x.text, x.time, small);
  setTimeout(happy, reduced() ? 0 : Math.round(FLY_MS * 0.8)); // she squashes and smiles when the tag arrives
}
function startFocus(id: string) {
  if (focus.running()) return input.toast(t("today.t_busy"));
  if (!loaded || !find(doc, id)) return;
  doc.bind = { id, state: "run" };
  persist(); paint();
  starting = true;
  void focus.start().then(() => { starting = false; if (!focus.running()) { doc.bind = null; persist(); } paint(); });
  input.toast(t("today.t_focus", { n: focus.length() }));
}
const clearBind = () => { if (doc.bind) { doc.bind = null; persist(); paint(); } };
function answer(yes: boolean) { const b = doc.bind; if (b?.state !== "ask") return; if (yes) { if (!mutate((d) => finish(d, b.id, now()))) clearBind(); else input.toast(t("today.t_done"), [undoKey()]); } else clearBind(); }

function act(a: string, id: string | null) {
  const n = now(), ed = body.querySelector<HTMLInputElement>(".ed");
  if (a === "done" && id) done(id);
  else if (a === "untick" && id) mutate((d) => unfinish(d, id, n));
  else if (a === "focus" && id) startFocus(id);
  else if (a === "stop") { void focus.halt(); clearBind(); input.toast(t("today.t_stop")); }
  else if (a === "later" && id) { let r: string | null = null; if (mutate((d) => (r = later(d, id, n)))) input.toast(t(r === "tomorrow" ? "today.t_tom" : "today.t_end"), r === "end" ? [{ label: t("today.tomorrow_key"), run: () => act("tomorrow", id) }, undoKey()] : [undoKey()]); }
  else if (a === "tomorrow" && id) { if (mutate((d) => toTomorrow(d, id, n))) input.toast(t("today.t_tom"), [undoKey()]); }
  else if (a === "snooze" && id) { let at: string | null = null; if (mutate((d) => (at = snooze(d, id, n)))) input.toast(t("today.t_snooze", { time: at ?? "" }), [undoKey()]); }
  else if (a === "edit" && id) { editId = id; paint(); input.preview(n, find(doc, id)?.text ?? ""); }
  else if (a === "cancel") { editId = null; paint(); input.preview(); }
  else if (a === "save" && id && ed) { const p = parseTask(ed.value, n); editId = null; input.preview(); if (p.text || p.hasTime || p.hasDay) mutate((d) => edit(d, id, p)); else paint(); }
  else if (a === "del" && id) { if (mutate((d) => remove(d, id))) input.toast(t("today.t_removed"), [undoKey()]); }
  else if (a === "pin" && id) mutate((d) => pin(d, id, n));
  else if (a === "all") { view = "all"; paint(false); }
  else if (a === "showdone") { showDone = !showDone; paint(); }
  else if (a === "notyet") clearBind();
  else if (a === "ex" && id) input.setText(t(("today.ex" + id) as "today.ex1"));
}

function submit(p: Parsed): boolean {
  if (openCount(doc) >= MAX_OPEN) { input.toast(t("today.t_full", { n: MAX_OPEN })); return false; }
  let task = null as ReturnType<typeof addTask>;
  if (!mutate((d) => (task = addTask(d, p)))) return false;
  newId = task!.id; heroIn = !hero(doc, now()) || hero(doc, now())?.id === task!.id;
  paint();
  const when = p.date !== ymd(now()) || p.time ? [dayName(p.date, now()), p.time ?? ""].filter(Boolean).join(" ") : "";
  input.toast(when ? t("today.t_added_for", { d: when }) : t("today.t_added"), [undoKey()]);
  setTimeout(() => { if (newId === task!.id) newId = null; }, 600);
  return true;
}

// ---- keyboard ----
function key(e: KeyboardEvent) {
  const tg = e.target as HTMLElement, inField = tg instanceof HTMLInputElement;
  if (!on || S.mode !== "today" || (tg !== document.body && !root.contains(tg))) return; // not while a notice or a ring covers the panel, nor in another field
  if (e.key === "Escape") {
    e.preventDefault(); e.stopPropagation();
    if (tg.classList.contains("ed")) return act("cancel", null);
    if (tg === input.field()) { if (input.draft()) input.clearDraft(); else tg.blur(); return; }
    (document.querySelector<HTMLElement>(view === "all" ? "#td-sback" : "#td-back"))?.click(); // Esc is Back: Today, then the menu
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !(inField && (tg as HTMLInputElement).value)) { e.preventDefault(); doUndo(); }
  else if (e.key === "Enter" && tg.classList.contains("ed")) { e.preventDefault(); act("save", tg.dataset.id!); }
  else if (!inField && e.key === "/") { e.preventDefault(); input.field().focus(); }
  else if (!inField && !e.ctrlKey && !e.altKey && e.key.toLowerCase() === "l" && tg.dataset.id && tg.hasAttribute("data-task")) act("later", tg.dataset.id);
  else if (!inField && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
    const rows = [...body.querySelectorAll<HTMLElement>("[data-task]")], i = rows.indexOf(tg.closest<HTMLElement>("[data-task]")!);
    if (i < 0 && e.key === "ArrowUp") return;
    const to = rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))];
    if (to) { e.preventDefault(); to.focus(); }
  }
}

// ---- time ----
function tick() {
  if (!on) return;
  const r = runOf(), cd = body.querySelector<HTMLElement>("#td-cd");
  if (r && cd) { led(cd, fmtCd(r.left)); body.querySelector<HTMLElement>("#td-prog")?.style.setProperty("--p", (1 - r.left / Math.max(1, r.len)).toFixed(3)); }
  if (signature() !== sig) paint();
}

/** Ctrl+Alt+N while Today is open: Today closes, but the keyboard stays with the note field (the note gives it back when it is done). */
export function handOff() { quick = false; setActive(false); }
export function setActive(v: boolean) {
  if (on === v) return hooks.layout();
  on = v;
  if (v) { view = "main"; editId = null; heroIn = !reduced(); hooks.open(); tickId = window.setInterval(tick, 1000); paint(false); flushMsg(); void boot(); }
  else {
    clearInterval(tickId); editId = null; input.hideToast(); input.clearPreview();
    if (dirty && pending === 0) persist(); // one more try at close
    if (quick) { quick = false; void invoke("note_release").catch(() => {}); } // opened by the hotkey: the keyboard goes back to the last app
  }
  hooks.layout();
}
/** main.ts: the panel is on screen (also after a notice covered it). */
export function shown() { paint(); flushMsg(); }
export const open = () => setActive(true);
let booted: Promise<void> | null = null;
/** Loads the list once. today_load tells Rust the page is ready for due events, so it waits until every listener below is registered (a due event before that would be lost). */
function boot(wait: Promise<unknown> = Promise.resolve()) { return (booted ??= wait.then(() => invoke<Out>("today_load")).then(load, () => { /* no Rust (a test page): the empty list stays */ })); }

export function init(h: typeof hooks) {
  hooks = h;
  $("#m-today").addEventListener("click", () => setActive(true));
  $("#td-back").addEventListener("click", () => setActive(false)); // main.ts has already opened the menu (HOME_BACKS)
  $("#td-sback").addEventListener("click", () => { view = "main"; paint(false); (document.querySelector("#td-see") as HTMLElement | null)?.focus(); });
  chip.addEventListener("click", () => act("all", null));
  body.addEventListener("click", (e) => { const b = (e.target as Element).closest<HTMLElement>("[data-act]"); if (b) act(b.dataset.act!, b.dataset.id ?? null); });
  document.addEventListener("keydown", key); // on the document: Esc works with the focus on the body too
  input.init(submit);
  focus.onEnd((unseen) => {
    const b = doc.bind;
    if (!loaded) { endWaiting = true; return undefined; }
    if (!b || b.state !== "run") return undefined;
    const x = find(doc, b.id);
    if (!x || x.done) { clearBind(); return undefined; }
    b.state = "ask"; persist(); paint();
    void unseen;
    return { actions: [{ label: t("today.done"), run: () => answer(true) }, { label: t("today.notyet"), run: () => answer(false) }] };
  });
  window.addEventListener("mimi-focus", () => {
    const f = focus.info();
    if (!starting && f && doc.bind?.state === "run" && !focus.running() && !f.unseen) clearBind(); // stopped elsewhere (the chip): the link goes
    else if (on) paint();
  });
  window.addEventListener("mimi-lang", () => paint());
  // a press on a task or a key: no repaint until the release (and the click after it)
  body.addEventListener("pointerdown", () => { held = true; });
  for (const ev of ["pointerup", "pointercancel"]) document.addEventListener(ev, () => { if (!held) return; held = false; if (late) setTimeout(() => { if (!held && late) { late = 0; paint(); } }, 60); }, true);
  body.addEventListener("input", (e) => { const el = e.target as HTMLInputElement; if (el.classList?.contains("ed")) input.preview(now(), el.value); });
  body.addEventListener("scroll", fadeHeads, true);
  const ls = [listen<Out>("today-day", ({ payload }) => { // the day changed: Undo steps of the old day are gone; the list is taken when no save is waiting (a save answer carries the rolled list too)
    undo = []; input.hideToast(); lastDone = null; // the old day's Undo toast would do nothing
    if (payload.moved > 0 && on) input.toast(t("today.t_moved", { n: payload.moved }), [], 8000);
    if (pending > 0) return paint();
    doc = cleanDoc(payload.doc, now()); knownRev = Math.max(knownRev, payload.rev ?? 0); paint();
  }),
  listen<{ kind: string; id: string | null; count: number }>("today-due", ({ payload }) => {
    live.textContent = t("today.due") + (payload.id ? ": " + (find(doc, payload.id)?.text ?? "") : "");
    if (on && S.mode === "today") return paint();
    told.push({ id: payload.id, kind: payload.kind, count: payload.count, sentAt: 0, shown: false, when: whenOf(payload.id) });
    announce();
  }),
  listen("hotkey-today", () => {
    if (hooks.blocked()) { void invoke("note_release").catch(() => {}); return; } // a ring or the first-start tips stay on top: the keyboard goes back
    hooks.reveal();
    quick = true; hooks.open();
    if (!on) setActive(true); else hooks.layout();
    setTimeout(() => input.field().focus(), 250); // after the panel shows
  })];
  setInterval(() => { tileText$(); announce(); }, 20000);
  void boot(Promise.all(ls));
}
