// Ask Mimi panel: one short question, a short answer. Nothing is kept: closing the panel clears it.
// Rust (ask.rs) does the request, the checks and the key; this file only shows the result.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, te } from "./i18n";
import { escStep } from "./esc-rule";
import { PROMPT_MAX, clampPrompt, panelHeight, tileVisible, type AskStatus } from "./ask-util";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const tile = $("#m-ask"), input = $<HTMLInputElement>("#ak-in"), send = $<HTMLButtonElement>("#ak-send");
const out = $("#ak-out"), bar = $("#ak-bar"), host = $("#ak-host"), copy = $<HTMLButtonElement>("#ak-copy");

let hooks = { layout: () => {}, open: () => {} };
let on = false, waiting = false, answer = "", error = "", req = 0, status: AskStatus = { state: "off", host: "" }, hostMsg = "", hostTimer = 0;

export const active = () => on;
export const waitingNow = () => waiting;
export const available = () => tileVisible(status.state);
export const height = () => panelHeight(answer, waiting, error);

export function setActive(v: boolean) {
  if (on === v) return hooks.layout();
  on = v;
  if (v) { hooks.open(); setTimeout(() => input.focus(), 250); } // after the panel shows
  else { req++; waiting = false; answer = error = ""; input.value = ""; input.blur(); } // no history is kept
  paint();
  hooks.layout();
}

function say(text: string, ms = 1600) {
  clearTimeout(hostTimer);
  hostMsg = text;
  if (text) hostTimer = window.setTimeout(() => { hostMsg = ""; paint(); }, ms);
  paint();
}

function paint() {
  tile.hidden = !available();
  send.disabled = waiting;
  const text = answer || error;
  out.hidden = !waiting && !text;
  out.classList.toggle("bad", !!error && !answer);
  if (waiting) {
    const d = document.createElement("span");
    d.className = "dots";
    d.append(document.createElement("i"), document.createElement("i"), document.createElement("i"));
    out.replaceChildren(d);
  } else out.textContent = text; // text only: an answer is never HTML
  out.style.maxHeight = Math.max(40, height() - (answer ? 110 : 78)) + "px";
  bar.hidden = !answer || waiting;
  host.textContent = hostMsg || (status.host ? t("ask.via", { host: status.host }) : "");
}

async function ask() {
  const q = clampPrompt(input.value);
  if (!q || waiting) return;
  input.blur(); // the field gives the keyboard back
  const mine = ++req;
  waiting = true; answer = error = "";
  paint(); hooks.layout();
  try {
    const a = await invoke<string>("ask", { prompt: q });
    if (mine !== req) return; // cancelled (Esc, closed): the answer is dropped
    answer = a;
  } catch (e) {
    if (mine !== req) return;
    error = te(e).slice(0, 120);
  }
  waiting = false;
  paint(); hooks.layout();
}

export function init(h: typeof hooks) {
  hooks = h;
  input.maxLength = PROMPT_MAX;
  tile.addEventListener("click", () => setActive(true));
  $("#ak-back").addEventListener("click", () => setActive(false));
  send.addEventListener("click", () => void ask());
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") void ask(); });
  // On the document, so Esc also works after the field gave the keyboard back (while an answer is awaited).
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !on) return;
    if (waiting) { req++; waiting = false; paint(); hooks.layout(); } // cancel: the request's result is ignored
    else if (escStep(!!(e.target as Element | null)?.closest?.("input, textarea"), true) === "back") $("#ak-back").click(); // the same as the back key (Home); in the field the first Esc only leaves it
    input.blur();
  });
  copy.addEventListener("click", () => {
    invoke("clipboard_write", { text: answer }).then(() => say(t("ask.copied")), () => say(t("ask.copy_failed")));
  });
  $("#ak-clear").addEventListener("click", () => { answer = error = ""; paint(); hooks.layout(); setTimeout(() => input.focus(), 50); });
  void listen<AskStatus>("ask-status", ({ payload }) => { status = payload; paint(); hooks.layout(); });
  invoke<AskStatus>("ask_status").then((s) => { status = s; paint(); hooks.layout(); }, () => {});
  window.addEventListener("mimi-lang", paint);
  paint();
}
