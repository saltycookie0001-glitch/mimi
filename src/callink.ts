// "Connect calendar" dialog (a view of the #gcal panel). Rust (calendar/watch.rs) watches the clipboard while this is
// open and keeps the raw link in memory: this page only gets the provider and a masked preview ("host…abcd").
// The one place a link crosses to Rust from here is the paste field below, and the field is cleared at once.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, tp, te } from "./i18n";
import { dayLabel } from "./alarm-parse";
import { clock } from "./alarm-util";
import { PICK_H, PROVIDERS, STEPS_H, canOpen, daysAhead, noteKey, stepKeys, type Linked, type ProviderKey } from "./callink-util";

type State = "wait" | "found" | "busy" | "done" | "err";
const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const pickEl = $("#cl-pick"), stepsEl = $("#cl-steps"), titleEl = $("#cl-title"), noteEl = $("#cl-note"), openBtn = $("#cl-open");
const input = $<HTMLInputElement>("#cl-in"), msg = $("#cl-msg"), yes = $<HTMLButtonElement>("#cl-yes"), no = $<HTMLButtonElement>("#cl-no");

let hooks = { layout: () => {}, close: () => {} };
let shown = false, choice: ProviderKey | null = null, state: State = "wait", masked = "", said = "", done: Linked | null = null, idle = false, idleTimer = 0, paused = false;

export const height = () => (choice ? STEPS_H : PICK_H);
const label = (k: ProviderKey) => { const p = PROVIDERS.find((x) => x.key === k)!; return p.label ?? t(p.labelKey!); };

function stop() {
  clearTimeout(idleTimer);
  if (choice) void invoke("calink_stop").catch(() => {});
}

/** The panel shows or hides this view. Hiding stops the clipboard watcher and forgets the link. */
export function setShown(v: boolean) {
  if (v === shown) return;
  shown = v;
  if (!v) { stop(); choice = null; input.value = ""; }
  paint();
}

/** Back: from the steps to the list of services; from the list the panel closes. */
export function back() {
  if (!choice) return hooks.close();
  stop(); choice = null; input.value = "";
  paint(); hooks.layout();
}

function pick(k: ProviderKey) {
  choice = k; state = "wait"; masked = ""; said = ""; done = null; idle = false; paused = false;
  invoke("calink_start", { provider: k }).catch((e) => fail(e));
  clearTimeout(idleTimer);
  idleTimer = window.setTimeout(() => { idle = true; paint(); }, 180_000); // Rust stops watching after 3 minutes too
  paint(); hooks.layout();
}

function fail(e: unknown) { state = "err"; said = (typeof e === "string" && e === t("cl.timeout") ? e : te(e)).slice(0, 120); paint(); }

function nextText(d: Linked) {
  if (!d.count || d.next_at == null) return t("cl.done_none");
  const when = d.next_at, now = Date.now();
  return tp("cl.done", d.count, { next: `${d.next_title ?? ""}, ${dayLabel(new Date(when), daysAhead(when, now))} ${clock(when)}` });
}

function paint() {
  const on = shown;
  pickEl.hidden = !on || !!choice;
  stepsEl.hidden = !on || !choice;
  $("#cl-pick-hint").hidden = !on || !!choice;
  if (!on) return;
  titleEl.textContent = choice ? label(choice) : t("cl.title");
  if (!choice) return;
  const lis = stepsEl.querySelectorAll("li span");
  stepKeys(choice).forEach((k, i) => { lis[i].textContent = t(k); });
  const nk = noteKey(choice);
  noteEl.textContent = nk ? t(nk) : "";
  openBtn.hidden = !canOpen(choice);
  msg.textContent = state === "found" ? t("cl.found", { masked }) : state === "busy" ? t("cl.checking") : state === "done" && done ? nextText(done) + (done.cleared ? " " + t("cl.cleared") : "") : state === "err" ? said : paused ? t("cl.paused") : idle ? t("cl.idle") : choice === "other" ? "" : t("cl.waiting");
  const retry = state === "err" && !!masked; // a failed Connect can be tried again
  yes.hidden = !(state === "found" || state === "done" || retry);
  no.hidden = !(state === "found" || retry);
  yes.textContent = state === "done" ? t("cl.done_btn") : t("alarm.connect");
  input.hidden = state === "done";
}

async function paste() {
  const text = input.value;
  input.value = ""; // the link lives in Rust from here
  if (!text.trim() || !choice || state === "busy") return;
  try {
    const f = await invoke<{ masked: string }>("calink_paste", { text });
    state = "found"; masked = f.masked;
  } catch (e) { masked = ""; return fail(e); }
  paint();
}

async function connect() {
  if (state === "done") return hooks.close();
  if (state !== "found" && !(state === "err" && masked)) return;
  state = "busy"; paint();
  // Never wait for ever: after 30 s the error shows and the buttons come back.
  const limit = new Promise<never>((_, no) => window.setTimeout(() => no(new Error("timeout")), 30_000));
  try { done = await Promise.race([invoke<Linked>("calink_connect"), limit]); state = "done"; }
  catch (e) { return fail(e instanceof Error && e.message === "timeout" ? t("cl.timeout") : e); }
  paint(); hooks.layout();
}

export function init(h: typeof hooks) {
  hooks = h;
  pickEl.replaceChildren(...PROVIDERS.map((p) => {
    const b = document.createElement("button");
    b.className = "chip wide"; b.dataset.k = p.key;
    b.addEventListener("click", () => pick(p.key));
    return b;
  }));
  const text = () => { for (const b of pickEl.querySelectorAll<HTMLElement>("button")) b.textContent = label(b.dataset.k as ProviderKey); };
  text();
  window.addEventListener("mimi-lang", () => { text(); paint(); });
  $("#cl-back").addEventListener("click", back);
  openBtn.addEventListener("click", () => choice && invoke("calink_open", { provider: choice }).catch((e) => fail(e)));
  yes.addEventListener("click", () => void connect());
  no.addEventListener("click", () => { invoke("calink_reject").catch(() => {}); state = "wait"; paint(); });
  input.addEventListener("keydown", (e) => e.key === "Enter" && void paste());
  input.addEventListener("paste", () => setTimeout(() => void paste(), 0));
  msg.addEventListener("click", () => { if (paused && choice && state === "wait") pick(choice); }); // "look again"
  void listen("calink-paused", () => { if (shown && choice && state !== "busy" && state !== "done") { paused = true; if (state === "found") state = "wait"; paint(); } });
  void listen<{ provider: string; masked: string }>("calink-found", ({ payload }) => {
    if (!shown || !choice || state === "busy" || state === "done") return;
    state = "found"; masked = payload.masked; paint();
  });
}
