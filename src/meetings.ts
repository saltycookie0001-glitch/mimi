// Meetings list: the meetings of the next 2 days with a Join button (Rust: meeting.rs). The page never sees a link;
// Join sends the meeting id and Rust opens the link after its own check.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, te } from "./i18n";
import { clockText, dayText, listHeight, type Row } from "./meetings-util";

const rowsEl = document.querySelector("#gc-rows") as HTMLElement, msg = document.querySelector("#gc-lmsg") as HTMLElement;
let rows: Row[] = [], shown = false, onChange = () => {}, msgTimer = 0;

export const height = () => listHeight(rows.length);

function say(text: string) {
  msg.textContent = text;
  clearTimeout(msgTimer);
  msgTimer = window.setTimeout(() => { msg.textContent = ""; }, 3500);
}

function join(id: string) {
  invoke("meeting_join", { id }).then(() => say(t("join.opening")), (e) => say(te(e).slice(0, 40)));
}

export function paint() {
  const els = rows.map((r) => {
    const el = document.createElement("div"), tm = document.createElement("b"), txt = document.createElement("span"), name = document.createElement("b"), sub = document.createElement("small");
    el.className = "li";
    tm.className = "al-time"; tm.textContent = clockText(r.at);
    txt.className = "grow"; name.textContent = r.title; sub.textContent = dayText(r.at);
    txt.append(name, sub);
    el.append(tm, txt);
    if (r.join) {
      const b = document.createElement("button");
      b.className = "chip wide gc-join"; b.textContent = t("gc.join");
      b.addEventListener("click", () => join(r.id));
      el.append(b);
    }
    return el;
  });
  if (!els.length) els.push(Object.assign(document.createElement("div"), { className: "empty", textContent: t("gc.no_meetings") }));
  rowsEl.replaceChildren(...els);
}

/** Reads the list from Rust (the last calendar read) and repaints. */
export function load() {
  return invoke<Row[]>("meetings_list").then((r) => { rows = r; paint(); onChange(); }, () => {});
}

export function setShown(v: boolean) { shown = v; if (v) { msg.textContent = ""; void load(); } }

export function init(layout: () => void) {
  onChange = layout;
  void listen("calendar", () => { if (shown) void load(); }); // a new calendar read
  window.setInterval(() => { if (shown) void load(); }, 60_000); // meetings leave the window by the clock
  window.addEventListener("mimi-lang", () => paint());
}
