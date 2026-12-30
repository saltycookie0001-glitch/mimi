// Today: the input bar (live preview of what will be saved, the highlight of the words that were read) and the toast that sits in the same place.
// The preview and Enter use the same parseTask result, so what you see is what is saved. All text goes in through textContent.
import { t } from "./i18n";
import { dayName, normText, parseTask, type Parsed } from "./task-parse";
import { ico, h } from "./today-view";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const inp = $<HTMLInputElement>("#td-in"), mr = $("#td-mr"), pv = $("#td-pv"), add = $<HTMLButtonElement>("#td-add"), toastEl = $("#td-toast");
let submit: (p: Parsed) => boolean = () => false, toastTimer = 0;

export const field = () => inp;
export const draft = () => inp.value;

/** The preview: the day and time that will be saved (words, never a guess), and the words that were not read stay the title. */
export function preview(now = new Date(), edit?: string): Parsed | null {
  const raw = edit ?? inp.value, main = edit === undefined; // edit: the text of an inline edit field shows the same preview (no highlight layer there)
  const v = normText(raw); // the marks index the normalised text (composed letters, no hidden marks)
  pv.replaceChildren();
  if (main) { mr.replaceChildren(); add.disabled = !v.trim(); }
  if (!v.trim()) return null;
  const p = parseTask(v, now);
  let at = 0;
  if (main) {
    for (const [a, b] of p.marks) { if (a > at) mr.append(v.slice(at, a)); mr.append(Object.assign(document.createElement("mark"), { textContent: v.slice(a, b) })); at = b; }
    if (at < v.length) mr.append(v.slice(at));
  }
  if (!p.text && !(edit !== undefined && (p.hasTime || p.hasDay))) { pv.append(h("span", "pe", t("today.err_empty"))); if (main) add.disabled = true; return p; }
  const when = [p.hasDay || p.hasTime || p.rolled ? dayName(p.date, now) : "", p.time ?? ""].filter(Boolean).join(" · ");
  if (when) pv.append(h("span", "", ico("clock"), when));
  if (p.past) pv.append(h("span", "pe", t("today.passed")));
  pv.append(h("span", "pt", p.text));
  return p;
}

function send() {
  const p = preview();
  if (!p || !p.text) return;
  if (submit(p)) { inp.value = ""; preview(); }
}

export function setText(s: string) { inp.value = s.slice(0, 140); preview(); inp.focus(); }
export const clearDraft = () => { inp.value = ""; preview(); };

/** The toast replaces the input bar for a few seconds: a short text and up to two keys (Undo, Tomorrow). */
type Act = { label: string; run: () => void };
let shownActs: Act[] = [], toastEnd = 0;
const quiet = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
export function toast(text: string, acts: Act[] = [], ms = 6000, soft = 0) {
  // soft: a warning shows at once, but it must not take the keys (Undo) of the toast it replaces: it keeps them
  if (soft && !acts.length && !toastEl.hidden && shownActs.length) { acts = shownActs; ms = Math.max(ms, toastEnd - Date.now()); } // the kept Undo keeps its time
  shownActs = acts;
  clearTimeout(toastTimer);
  toastEl.replaceChildren(h("span", "tm", text));
  for (const a of acts) { const b = h("button", "k32" + (a === acts[acts.length - 1] ? " am" : "")); b.setAttribute("type", "button"); b.textContent = a.label; b.addEventListener("click", (e) => { e.stopPropagation(); a.run(); }); toastEl.append(b); }
  toastEl.hidden = false;
  if (!quiet()) toastEl.animate([{ opacity: 0, translate: "0 6px" }, { opacity: 1, translate: "0 0" }], { duration: 170, easing: "cubic-bezier(.2,.8,.2,1)" }); // a swap fades in too
  toastEnd = Date.now() + ms;
  toastTimer = window.setTimeout(hideToast, ms);
}
export function hideToast() { clearTimeout(toastTimer); shownActs = []; toastEl.hidden = true; toastEl.replaceChildren(); }
export const toastShown = () => !toastEl.hidden;
export const clearPreview = () => { pv.replaceChildren(); };

export function init(onSubmit: (p: Parsed) => boolean) {
  submit = onSubmit;
  inp.addEventListener("input", () => { hideToast(); preview(); });
  inp.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); send(); } });
  add.addEventListener("click", send);
  toastEl.addEventListener("click", () => { hideToast(); inp.focus(); });
  window.addEventListener("mimi-lang", () => preview());
}
