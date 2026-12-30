// Ask Mimi panel, variation B "One card" (ask-view.ts draws it, ask-chat.ts holds the turns, ask-cmd.ts reads commands, ask-act.ts runs them).
// Rust (ask.rs, ask/*.rs) does the request, the checks and the key. The turns live in memory only: closing the panel, Clear, and a changed address, model or key empty them.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, te } from "./i18n";
import { escStep } from "./esc-rule";
import { clampPrompt, PANEL_H, PROMPT_MAX, tileVisible, type AskStatus } from "./ask-util";
import { Chat, type ActTurn, type Turn } from "./ask-chat";
import { alarmAt, bump, dayOf, stepAlarm, type AlarmStep, type Cmd } from "./ask-cmd";
import { route } from "./ask-route";
import * as act from "./ask-act";
import { createView, durText, errText, hhmm, localText } from "./ask-view";
import { S } from "./state";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const tile = $("#m-ask"), input = $<HTMLInputElement>("#ak-in"), send = $<HTMLButtonElement>("#ak-send"), stop = $<HTMLButtonElement>("#ak-stop"), live = $("#ak-live"), out = $("#ak-out");

let hooks = { layout: () => {}, open: () => {} };
let on = false, status: AskStatus = { state: "off", host: "" }, copied = false, copyTimer = 0;
/** The save or Undo that is running (0 = none). Each one has its own number: a late result of an older one (the panel was cleared meanwhile) never touches the new cards. */
let saving = 0, seq = 0, dayTimer = 0, dayShown = "";
/** The setup number from Rust (address, model, key). A question carries it; Rust refuses turns written for an older setup. */
let setup: number | null = null;
const chat = new Chat();
const deps: act.Deps = { invoke: invoke as unknown as act.Invoke, now: () => Date.now(), media: () => S.media, sleep: (ms) => new Promise((r) => setTimeout(r, ms)) };

export const active = () => on;
export const waitingNow = () => chat.busy;
export const available = () => tileVisible(status.state);
export const height = () => PANEL_H;

const shown = (): Turn | undefined => chat.turns[chat.at];
const say = (s: string) => { live.textContent = s; };
const cancelRun = (id: string) => { if (id) invoke("ask_cancel", { id }).catch(() => {}); };
/** Keyboard goes to the main key of a card, but after a short delay: the Enter that sent the text may still repeat, and it must not tap Set. */
const focusSoon = (tr: Turn, k: string) => setTimeout(() => { if (on && shown() === tr && (document.activeElement === document.body || document.activeElement === out || !document.activeElement)) focusKey(k); }, 400);
const focusKey = (k: string) => (document.querySelector(`#ask [data-k="${k}"]`) as HTMLElement | null)?.focus({ preventScroll: true });
/** Gives the keyboard back to the field when the card no longer needs it (an answer ended, a card closed). */
const backToInput = () => { if (on && !input.disabled && (document.activeElement === document.body || !document.activeElement)) input.focus(); };

const view = createView(
  { stack: $("#ak-stack"), card: $("#ak-card"), dots: $("#ak-dots"), copy: $("#ak-copy"), q: $("#ak-q"), out, chips: $("#ak-chips"), input, send, stop, clear: $("#ak-clear") },
  {
    example: (x) => submit(x), chip: (x) => submit(x), stop: () => stopRun(), copy: () => copyAnswer(),
    dot: (i) => { chat.view = i === chat.turns.length - 1 ? -1 : i; redraw(); focusKey("d" + i); },
    set: () => void setIt(), change: () => { const tr = actTurn(); if (tr && !saving) { tr.edit = true; redraw(); focusKey(tr.cmd.kind === "timer" ? "m+" : "h+"); } }, // never on Set: a held Enter must not save
    cancel: () => cancelCard(),
    undo: () => void undoIt(), step: (f, d) => step(f, d), askAi: () => askAi(),
  },
);
function redraw() {
  tile.hidden = !available();
  view.paint({ chat, now: Date.now(), copied, acting: saving !== 0 });
  watchDay();
}
/** A card left open past midnight: its day label ("Tomorrow") is drawn again when the day changes. The saved time is the one the card shows. */
function watchDay() {
  const l = chat.last, need = l?.kind === "act" && l.st === "confirm" && l.cmd.kind === "alarm" ? l : null;
  if (!need) { clearInterval(dayTimer); dayTimer = 0; return; }
  dayShown = dayOf(need.shownAt, Date.now());
  if (!dayTimer) dayTimer = window.setInterval(() => { const c = chat.last; if (c?.kind === "act" && c.st === "confirm" && dayOf(c.shownAt, Date.now()) !== dayShown) redraw(); }, 15_000);
}
function cancelCard() {
  const tr = actTurn() ?? (chat.last?.kind === "act" ? chat.last : null);
  if (tr?.st !== "confirm" || saving || tr.cmd.kind === "music") return false; // a music key is already sent: nothing to cancel
  tr.st = "canceled"; tr.edit = false; tr.msg = t("ask.canceled");
  say(tr.msg); redraw(); backToInput(); input.focus();
  return true;
}
/** Another number for the next save: the answer of an older one is dropped. */
const invalidate = () => { saving = 0; };
const actTurn = () => { const tr = shown(); return tr?.kind === "act" ? tr : null; };

/** A notice or a ring covered the panel and is gone: the chat, the typed text and a running answer were kept. The keyboard goes back. */
export function resume() {
  if (!on) return;
  redraw();
  const l = chat.last;
  if (l?.kind === "act" && l.st === "confirm") focusSoon(l, "set");
  else setTimeout(() => { if (on && S.mode === "ask" && !input.disabled && !chat.busy) input.focus(); }, 250);
}

let parked = { text: "", at: 0 };
/** Ctrl+Alt+T closes Ask: the half-typed question waits in memory (10 minutes, never on disk) and comes back when Ask opens again. */
export function park() { if (on && input.value) parked = { text: input.value, at: Date.now() }; }
export function setActive(v: boolean) {
  if (on === v) return hooks.layout();
  on = v;
  if (v) { hooks.open(); if (parked.text && Date.now() - parked.at < 600000) input.value = parked.text; parked = { text: "", at: 0 }; setTimeout(() => { if (on) input.focus(); }, 250); } // after the panel shows
  else { cancelRun(chat.close()); invalidate(); copied = false; input.value = ""; input.blur(); say(""); } // nothing is kept
  redraw();
  hooks.layout();
}

function submit(raw: string) {
  const q = clampPrompt(raw);
  const last = chat.last;
  if (!q || chat.busy || saving || (last?.kind === "act" && last.st === "confirm")) return;
  input.value = "";
  const rt = route(q, Date.now(), afterDone());
  if (rt && "cmd" in rt) return void command(q, rt.cmd);
  if (rt) { chat.addLocal(q, rt.local); redraw(); say(localText(rt.local)); return; } // looks like a command, cannot be set exactly: a local card with an "Ask the AI" key
  sendQuestion(q);
}
/** The newest card is a Done alarm or timer: only then "undo", "cancel" and "make it 8" are about it. */
function afterDone(): boolean | "gone" { const l = chat.last; if (l?.kind !== "act" || l.st !== "done" || l.cmd.kind === "music") return false; return l.made ? true : l.gone ? "gone" : false; } // "gone": its alarm left the list, so "undo" is answered locally (not sent to the AI)
/** The "Ask the AI" key of a local card: the same text, once, as a normal question (it is not read as a command again). */
function askAi() {
  const tr = shown();
  const last = chat.last;
  if (tr?.kind !== "local" || tr.sent || chat.busy || saving || (last?.kind === "act" && last.st === "confirm")) return; // same guard as submit(): a waiting confirm card is not cancelled
  tr.sent = true;
  sendQuestion(tr.q);
}
function sendQuestion(q: string) {
  const { id, history } = chat.addQa(q);
  input.blur(); // the field gives the keyboard back
  redraw();
  void start(id, q, history);
}
async function start(id: string, q: string, history: unknown) {
  try {
    if (setup === null) setup = await invoke<number>("ask_gen");
    await invoke("ask_start", { id, prompt: q, history, setup });
  } catch (e) {
    invoke<number>("ask_gen").then((g) => { setup = g; }, () => {}); // a refused setup number: read it again, the next question is sent with the new one
    if (chat.end(id, "error", "", String(e))) { redraw(); backToInput(); }
  }
}

/** A command never goes to the AI. Alarm and timer wait for the tap; music acts at once. */
async function command(q: string, cmd: Cmd) {
  if (cmd.kind === "music") {
    const tr = chat.addAct(q, cmd, "confirm");
    input.blur();
    redraw();
    const r = await act.music(deps, cmd.action);
    if (!chat.turns.includes(tr)) return; // the panel closed meanwhile
    if (r.ok) { tr.st = "done"; tr.msg = t(r.already ? (cmd.action === "pause" ? "ask.m_already_paused" : "ask.m_already_playing") : (`ask.m_${cmd.action}` as "ask.m_pause")); }
    else { tr.st = "failed"; tr.msg = r.reason === "no_player" ? t("ask.m_noplayer") : r.reason === "no_answer" ? t("ask.m_noanswer") : t("ask.m_failed", { why: te(r.error) }); }
    say(tr.msg); redraw(); backToInput(); input.focus();
    return;
  }
  const tr = chat.addAct(q, cmd, "confirm", cmd.kind === "alarm" ? alarmAt(cmd, Date.now()) : 0);
  input.blur();
  redraw();
  say(cardLine(tr));
  focusSoon(tr, "set");
}

/** The screen-reader line of a confirm card. */
const cardLine = (tr: ActTurn) => { const c = tr.cmd; return `${t(c.kind === "timer" ? "ask.set_timer" : "ask.set_alarm")}: ${c.kind === "timer" ? durText(c) : `${dayOf(tr.shownAt, Date.now())}, ${hhmm(tr.shownAt)}`}`; };
const doneText = (c: Cmd, at: number) => (c.kind === "timer" ? t("ask.done_timer", { n: durText(c), time: hhmm(at) }) : t("ask.done_alarm", { day: dayOf(at, Date.now()), time: hhmm(at) }));

async function setIt() {
  const tr = actTurn();
  if (!tr || tr.st !== "confirm" || saving || tr.cmd.kind === "music") return;
  const timer = tr.cmd.kind === "timer", cmd = tr.cmd, tok = ++seq;
  saving = tok; redraw(); // Change and Cancel are disabled until it ends
  const r = await act.commit(deps, cmd, tr.shownAt, t(timer ? "alarm.timer" : "alarm.default_label"));
  const mine = saving === tok;
  if (mine) saving = 0;
  if (!mine || !chat.turns.includes(tr) || tr.st !== "confirm") { if ("id" in r) say(doneText(cmd, r.at)); if (mine) redraw(); return; } // the panel was closed or cleared after the tap: the alarm is saved, say so
  if ("id" in r) {
    tr.st = "done"; tr.made = { id: r.id, at: r.at };
    tr.msg = doneText(tr.cmd, r.at);
    say(tr.msg); redraw(); backToInput(); input.focus();
  } else if ("stale" in r) { tr.shownAt = r.stale; tr.msg = t("ask.stale"); redraw(); focusSoon(tr, "set"); } // the shown time has passed: nothing was saved, the card shows the new time
  else { tr.st = "failed"; tr.msg = t("ask.not_saved", { why: te(r.error) }); say(tr.msg); redraw(); }
}

async function undoIt() {
  const tr = actTurn();
  if (!tr || tr.st !== "done" || !tr.made || saving) return;
  const tok = ++seq;
  saving = tok; redraw();
  const r = await act.undo(deps, tr.made.id); // exactly this alarm, found by its id
  const mine = saving === tok;
  if (mine) saving = 0;
  if (!mine || !chat.turns.includes(tr)) return;
  if (r.ok) { tr.st = "undone"; tr.msg = t("ask.undone"); tr.made = null; }
  else if (r.gone) { tr.st = "undone"; tr.msg = t("ask.gone"); tr.made = null; }
  else tr.warn = t("ask.undo_failed"); // still saved: the card stays Done and keeps its Undo key
  say(tr.warn || tr.msg); redraw(); if (!tr.warn) { backToInput(); input.focus(); } else focusKey("undo");
}

const steps = new WeakMap<ActTurn, AlarmStep & { at: number }>();
function step(field: "h" | "min", dir: 1 | -1) {
  const tr = actTurn();
  if (!tr || tr.st !== "confirm" || saving) return;
  if (tr.cmd.kind === "alarm") { // the original time and one total offset: minus then plus returns to the start; a day later only when the shown time has passed
    let s = steps.get(tr);
    if (!s || s.at !== tr.shownAt) s = { base: tr.shownAt, off: 0, at: tr.shownAt }; // a new card, or the time was set again (stale): start from what the card shows
    const r = stepAlarm(s, field, dir, Date.now());
    tr.cmd = r.cmd; tr.shownAt = r.at; steps.set(tr, { base: r.base, off: r.off, at: r.at });
  }
  else tr.cmd = bump(tr.cmd, field, dir);
  tr.msg = "";
  redraw();
}

/** Stop, Esc: the request ends at once (Rust drops the connection, also for a silent server); the text so far stays, marked as stopped. */
function stopRun() {
  const id = chat.stop();
  if (!id) return;
  cancelRun(id);
  say(t("ask.stopped")); redraw(); input.focus();
}

function copyAnswer() {
  const tr = shown();
  if (tr?.kind !== "qa" || !tr.a) return;
  invoke("clipboard_write", { text: tr.a }).then(() => { copied = true; }, () => { copied = false; say(t("ask.copy_failed")); }).then(() => {
    redraw(); clearTimeout(copyTimer);
    copyTimer = window.setTimeout(() => { copied = false; redraw(); }, 1600);
  });
}

export function init(h: typeof hooks) {
  hooks = h;
  input.maxLength = PROMPT_MAX;
  tile.addEventListener("click", () => setActive(true));
  $("#ak-back").addEventListener("click", () => { if (!saving) setActive(false); });
  send.addEventListener("click", () => submit(input.value));
  input.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.repeat) submit(input.value); });
  // A held Enter or Space must not tap a card button again and again (it could save an alarm the reader never saw).
  out.addEventListener("keydown", (e) => { if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault(); }, true);
  $("#ak-clear").addEventListener("click", () => { cancelRun(chat.close()); invalidate(); redraw(); input.focus(); });
  // On the document, so Esc also works after the field gave the keyboard back (while an answer is awaited).
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !on || S.mode !== "ask" || saving) return; // not while a notice or a ring covers the panel, nor while a save runs (the panel would close on a saved alarm)
    if (chat.busy) { stopRun(); input.blur(); return; } // Esc stops the answer and stays here
    const tr = actTurn();
    if (tr?.edit && tr.st === "confirm" && !saving) { tr.edit = false; say(cardLine(tr)); redraw(); focusSoon(tr, "set"); return; }
    if (cancelCard()) return; // a confirm card waiting for a tap: Esc cancels that card first, the next Esc goes back
    if (escStep(!!(e.target as Element | null)?.closest?.("input, textarea"), true) === "back") $("#ak-back").click(); // the same as the back key (Home); in the field the first Esc only leaves it
    input.blur();
  });
  // Typed events carry the id of their request: a late piece of a stopped or older question is dropped by ask-chat.ts.
  void listen<{ id: string; text: string }>("ask-chunk", ({ payload }) => {
    const first = chat.last?.kind === "qa" && chat.last.st === "wait";
    if (!chat.chunk(payload.id, payload.text)) return;
    const tr = chat.last;
    if (first) redraw(); else if (tr?.kind === "qa" && chat.at === chat.turns.length - 1) view.paintText(tr.a);
  });
  void listen<{ id: string; state: "done" | "stopped" | "error"; text: string; error: string }>("ask-end", ({ payload: p }) => {
    if (!chat.end(p.id, p.state, p.text, p.error)) return;
    const tr = chat.last;
    say(tr?.kind === "qa" ? (tr.st === "error" ? errText(tr.err) : tr.a.slice(0, 160)) : t("ask.live_ready"));
    redraw(); backToInput();
  });
  // The alarm list changed (an alarm rang, or was removed in Alarms): a Done card of an alarm that is gone loses its Undo key. Not while a save or Undo runs (that card is not Done yet).
  void listen<{ id: string }[]>("alarms", ({ payload }) => {
    if (saving || !Array.isArray(payload)) return;
    if (chat.dropGone(new Set(payload.map((x) => x.id)))) redraw();
  });
  void listen<number>("ask-config", ({ payload }) => { // the address, model or key changed: the turns belong to the old setup
    if (typeof payload === "number") setup = Math.max(setup ?? 0, payload);
    cancelRun(chat.close()); invalidate(); redraw();
  });
  const newStatus = (s: AskStatus) => { if (s.state === status.state && s.host === status.host) return; status = s; redraw(); hooks.layout(); }; // the same status again (every minute): no redraw, it would end a text selection
  void listen<AskStatus>("ask-status", ({ payload }) => newStatus(payload));
  invoke<AskStatus>("ask_status").then(newStatus, () => {});
  invoke<number>("ask_gen").then((g) => { setup = Math.max(setup ?? 0, g); }, () => {});
  window.addEventListener("mimi-lang", redraw);
  redraw();
}
