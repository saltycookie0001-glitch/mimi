// Ask Mimi: draws the card (variation B "One card"). Everything is built with createElement and textContent: an answer is text, never HTML.
// The state is read from ask-chat.ts; every key calls a handler that ask.ts passes in.
import { t, te } from "./i18n";
import { led } from "./led";
import { dayOf, type Cmd } from "./ask-cmd";
import type { ActTurn, Chat, Turn } from "./ask-chat";

export type Handlers = {
  example(text: string): void; chip(text: string): void; stop(): void; copy(): void; dot(i: number): void;
  set(): void; change(): void; cancel(): void; undo(): void; step(field: "h" | "min", dir: 1 | -1): void; askAi(): void;
};
export type ViewState = { chat: Chat; now: number; copied: boolean; acting: boolean };

type Dur = { minutes: number; secs?: number };
/** "25 min", "30 sec", "1:30 min": the length of a timer in words. */
export const durText = (c: Dur) => (c.secs ? (c.minutes ? `${c.minutes}:${String(c.secs).padStart(2, "0")} ${t("ask.min")}` : `${c.secs} ${t("ask.sec")}`) : `${c.minutes} ${t("ask.min")}`);
const ledOf = (c: Dur) => (c.secs ? (c.minutes ? `${c.minutes}:${String(c.secs).padStart(2, "0")}` : String(c.secs)) : String(c.minutes));
export const timerWhen = (c: Cmd) => (c.kind === "timer" ? durText(c) : "");

const NS = "http://www.w3.org/2000/svg";
const ICON: Record<string, string[]> = {
  stop: ["M7 7h10v10H7z"], copy: ["M9 9h10v10H9z", "M5 15V5h10"], check: ["M5 12.5l4.5 4.5L19 7"], plus: ["M12 6v12M6 12h12"], minus: ["M6 12h12"],
  timer: ["M12 8v5l3 2", "M9.5 2.5h5", "M12 5.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15z"], alarm: ["M12 9v4l2.5 2", "M5 3 2 6M19 3l3 3", "M12 5a8 8 0 1 0 0 16 8 8 0 0 0 0-16z"],
  ask: ["M21 12a8 8 0 0 1-11.6 7.1L4 20l1-4.6A8 8 0 1 1 21 12z"],
};
function icon(name: string): SVGElement {
  const s = document.createElementNS(NS, "svg");
  s.setAttribute("viewBox", "0 0 24 24");
  s.setAttribute("aria-hidden", "true");
  s.setAttribute("fill", name === "stop" ? "currentColor" : "none");
  s.setAttribute("stroke", "currentColor");
  s.setAttribute("stroke-width", name === "check" ? "3" : "2.2");
  s.setAttribute("stroke-linecap", "round");
  s.setAttribute("stroke-linejoin", "round");
  for (const d of ICON[name]) { const p = document.createElementNS(NS, "path"); p.setAttribute("d", d); s.append(p); }
  return s;
}
function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}
function btn(cls: string, label: string, key: string, on: () => void, ic?: string): HTMLButtonElement {
  const b = h("button", cls);
  b.type = "button";
  b.dataset.k = key;
  if (ic) b.append(icon(ic));
  b.append(label);
  b.addEventListener("click", on);
  return b;
}
const pad = (n: number) => String(n).padStart(2, "0");
/** 24-hour clock text, the same as the LED. */
export const hhmm = (ms: number) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };
const ledEl = (text: string) => { const l = h("span", "lw"); led(l, text); return l; };

/** The words under a turn that ran to an end without a full answer. */
const note = (tr: Turn & { kind: "qa" }) => (tr.st === "stopped" ? t("ask.stopped") : tr.st === "cut" ? t("ask.cut") : "");
export const errText = (e: string) => (e === "empty" ? t("ask.err_empty") : te(e));

/** The text of a local card. "gone": the alarm of the newest card is already gone (the answer to "undo"). */
export const localText = (why: string) => (why === "gone" ? t("ask.gone") : t(`ask.l_${why}` as "ask.l_unparsed"));
export function createView(r: { stack: HTMLElement; card: HTMLElement; dots: HTMLElement; copy: HTMLButtonElement; q: HTMLElement; out: HTMLElement; chips: HTMLElement;
  input: HTMLInputElement; send: HTMLButtonElement; stop: HTMLButtonElement; clear: HTMLButtonElement }, hd: Handlers) {
  let shownKey = "", atNode: HTMLElement | null = null;
  const stopLabel = () => { r.stop.replaceChildren(icon("stop"), t("ask.stop")); r.stop.setAttribute("aria-label", t("ask.stop")); };
  r.stop.addEventListener("click", hd.stop); r.copy.addEventListener("click", hd.copy);

  function confirm(tr: Turn & { kind: "act" }, s: ViewState): HTMLElement {
    const c = tr.cmd, cf = h("div", "cf");
    const timer = c.kind === "timer", label = t(timer ? "ask.set_timer" : "ask.set_alarm");
    const step = (key: string, lab: string, ic: string, f: () => void) => { const b = btn("rk", "", key, f, ic); b.setAttribute("aria-label", lab); b.disabled = s.acting; return b; };
    if (c.kind === "alarm") {
      const day = h("span", "cfd", dayOf(tr.shownAt, s.now));
      if (!tr.edit) { const row = h("div", "led"); row.append(ledEl(`${pad(c.h)}:${pad(c.min)}`), day); cf.append(row); }
      else {
        const row = h("div", "ed");
        row.append(step("h-", t("ask.hour_down"), "minus", () => hd.step("h", -1)), ledEl(pad(c.h)), step("h+", t("ask.hour_up"), "plus", () => hd.step("h", 1)), ":",
          step("m-", t("ask.min_down"), "minus", () => hd.step("min", -1)), ledEl(pad(c.min)), step("m+", t("ask.min_up"), "plus", () => hd.step("min", 1)), day);
        cf.append(row);
      }
    } else if (c.kind === "timer") {
      if (!tr.edit) { const row = h("div", "led"); row.append(ledEl(ledOf(c)), h("span", "cfd", c.minutes ? t("ask.min") : t("ask.sec"))); cf.append(row); }
      else {
        const row = h("div", "ed");
        row.append(step("m-", t("ask.len_down"), "minus", () => hd.step("min", -1)), ledEl(ledOf(c)), h("span", "cfd", c.minutes ? t("ask.min") : t("ask.sec")), step("m+", t("ask.len_up"), "plus", () => hd.step("min", 1)));
        cf.append(row);
      }
    }
    const row = h("div", "cfb"), set = btn("btn36 gok", label, "set", hd.set);
    set.disabled = s.acting;
    row.append(set);
    const ch = btn("btn36", t("ask.change"), "change", hd.change), cn = btn("btn36", t("ask.cancel"), "cancel", hd.cancel);
    ch.disabled = cn.disabled = s.acting; // while it saves, the card cannot be changed or cancelled
    if (!tr.edit) row.append(ch);
    row.append(cn);
    cf.append(row, h("div", "cfn", tr.msg || t("ask.note", { key: label })));
    return cf;
  }

  function actBody(tr: ActTurn, s: ViewState): HTMLElement {
    if (tr.st === "confirm" && tr.cmd.kind === "music") { const d = h("span", "dots"); d.append(h("i"), h("i"), h("i")); return d; } // the key was sent: waiting for the player
    if (tr.st === "confirm") return confirm(tr, s);
    const dn = h("div", "dn"), msg = h("div", "cfd", tr.gone ? t("ask.gone") : tr.msg);
    if (tr.st === "done" && tr.gone) { dn.classList.add("gone"); dn.append(msg); } // not active any more: no tick, no Undo, dimmed
    else if (tr.st === "done") {
      const tick = h("span", "tick"); tick.append(icon("check"));
      dn.append(tick, msg);
      if (tr.cmd.kind !== "music" && tr.made) { const u = btn("btn36", t("ask.undo"), "undo", hd.undo); u.disabled = s.acting; dn.append(u); }
    } else { if (tr.st === "failed") dn.classList.add("bad"); dn.append(msg); }
    if (!tr.warn) return dn;
    const cf = h("div", "cf"); // a failed Undo: the card stays Done, with its Undo key, and says so
    cf.append(dn, h("div", "cfn bad", tr.warn));
    return cf;
  }

  function paint(s: ViewState) {
    const { chat } = s, n = chat.turns.length, cur = chat.at, tr: Turn | undefined = chat.turns[cur], newest = cur === n - 1;
    const focusKey = r.card.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.k : undefined; // the dots too: they are rebuilt below
    r.stack.classList.toggle("one", n < 2);
    r.dots.replaceChildren(...(n < 2 ? [] : chat.turns.map((_, i) => {
      const b = h("button"); b.type = "button"; b.dataset.k = "d" + i;
      b.setAttribute("aria-label", t("ask.turn_n", { n: i + 1, total: n }));
      if (i === cur) b.setAttribute("aria-current", "true");
      b.append(h("i"));
      b.addEventListener("click", () => hd.dot(i));
      return b;
    })));
    const key = `${n}:${cur}:${tr?.kind ?? ""}`;
    if (key !== shownKey) { shownKey = key; r.card.classList.remove("pop"); void r.card.offsetWidth; r.card.classList.add("pop"); }
    stopLabel();
    r.card.classList.toggle("emp", !tr);
    r.q.textContent = tr?.q ?? "";
    r.out.className = "big";
    atNode = null;
    const qa = tr?.kind === "qa" ? tr : null;
    if (!tr) {
      r.out.classList.add("e");
      const ex = h("div", "exs");
      for (const [ic, k] of [["timer", "ask.ex_timer"], ["alarm", "ask.ex_alarm"], ["ask", "ask.ex_vpn"]] as const) { const b = btn("pr", "", "ex", () => hd.example(t(k)), ic); b.append(h("span", "", t(k))); ex.append(b); }
      r.out.replaceChildren(h("div", "", t("ask.empty_title")), ex);
    } else if (qa) {
      const text = qa.a;
      if (qa.st === "wait") { const d = h("span", "dots"); d.setAttribute("role", "img"); d.setAttribute("aria-label", t("ask.thinking")); d.append(h("i"), h("i"), h("i")); r.out.replaceChildren(d); }
      else if (qa.st === "error") { r.out.classList.add("bad"); r.out.replaceChildren(errText(qa.err)); }
      else {
        atNode = h("span", "at", text);
        r.out.replaceChildren(atNode);
        if (note(qa)) r.out.append(h("span", "nt", qa.st === "cut" && qa.err ? `${note(qa)} ${errText(qa.err)}` : note(qa)));
      }
    } else if (tr.kind === "act") r.out.replaceChildren(actBody(tr, s));
    else if (tr.kind === "local") { // text that looks like a command: nothing was set. One tap sends the same text to the AI.
      const cf = h("div", "cf");
      cf.append(h("div", "cfd", localText(tr.why)));
      if (!tr.sent && tr.why !== "gone") { const b = btn("btn36", t("ask.ask_ai"), "askai", hd.askAi); const nl = chat.last; b.disabled = chat.busy || s.acting || (nl?.kind === "act" && nl.st === "confirm"); const row = h("div", "cfb"); row.append(b); cf.append(row); }
      r.out.replaceChildren(cf);
    }
    const done = qa && (qa.st === "done" || qa.st === "stopped" || qa.st === "cut") && qa.a.trim();
    r.copy.hidden = !done;
    r.copy.replaceChildren(icon("copy"), s.copied ? t("ask.copied") : t("ssu.copy"));
    const chips = !!(newest && qa && !chat.busy && (qa.st === "done" || qa.st === "stopped" || qa.st === "cut") && qa.a.trim());
    r.chips.hidden = !chips;
    r.chips.replaceChildren(...(chips ? (["ask.chip_simpler", "ask.chip_example"] as const).map((k) => btn("pr", t(k), "chip", () => hd.chip(t(k)))) : []));
    const last = chat.last, pending = last?.kind === "act" && last.st === "confirm"; // the card waits for a tap: no new question meanwhile
    r.send.hidden = chat.busy; r.stop.hidden = !chat.busy;
    r.send.disabled = pending; r.input.disabled = pending;
    r.clear.disabled = n === 0 && !chat.busy;
    if (focusKey) (r.card.querySelector(`[data-k="${focusKey}"]`) as HTMLElement | null)?.focus({ preventScroll: true });
  }

  /** The streamed text changed: only the text node is written. The card follows the end of the text unless the reader scrolled up. */
  function paintText(text: string) {
    if (!atNode) return;
    const near = r.out.scrollHeight - r.out.scrollTop - r.out.clientHeight < 30;
    atNode.textContent = text;
    if (near) r.out.scrollTop = r.out.scrollHeight;
  }
  return { paint, paintText };
}
