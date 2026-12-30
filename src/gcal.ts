// Google account and Meeting form (one panel, two views). Rust (gcal.rs) does the login, the tokens and every
// request; this page only shows state and sends the form. The Client secret is cleared from the field once sent.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as prefs from "./prefs";
import { dayLabel } from "./alarm-parse";
import { t, te } from "./i18n";
import * as meetings from "./meetings";
import { escStep } from "./esc-rule";
import * as link from "./callink";
import { DONE_EXTRA, FORM_H, SETUP_H, TITLE_MAX, bump, buttonKey, defaultWhen, newEventId, payload, stateKey, type Gs, type Unit, type When } from "./gcal-util";

type Created = { link: string; meet: string | null };
type View = "setup" | "form" | "list" | "link";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const setup = $("#gc-setup"), form = $("#gc-form"), tile = $("#m-meet");
const idIn = $<HTMLInputElement>("#gc-id"), secIn = $<HTMLInputElement>("#gc-secret"), go = $<HTMLButtonElement>("#gc-go"), setupMsg = $("#gc-msg");
const title = $<HTMLInputElement>("#gc-title"), meetSw = $<HTMLInputElement>("#gc-meet"), save = $<HTMLButtonElement>("#gc-save"), formMsg = $("#gc-fmsg");
const foot = $("#gc-foot"), done = $("#gc-done"), doneText = $("#gc-done-t"), copyBtn = $<HTMLButtonElement>("#gc-copy");
const listEl = $("#gc-list"), listBtn = $("#gc-meetings"), linkEl = $("#gc-link");
const rowState = $("#st-gc-state"), rowBtn = $<HTMLButtonElement>("#st-gc");

let hooks = { layout: () => {}, open: () => {}, alarms: () => {}, closeAlarms: () => {} }; // alarms: shows the Alarms panel again; closeAlarms: hides it
let on = false, fromAlarms = false, view: View = "form", back: View | "" = "", state: Gs = "off", loginBusy = false, saveBusy = false, rowBusy = false;
let eventId = newEventId(); // kept through edits and failed tries, new after a confirmed save or a fresh form
let when: When = defaultWhen(), len = 30, result: Created | null = null, rowMsg = "", setupSaid: (() => string) | null = null, copyTimer = 0;

export const active = () => on;
export const height = () => (view === "setup" ? SETUP_H : view === "link" ? link.height() : view === "list" ? meetings.height() : FORM_H + (result ? DONE_EXTRA : 0));

export function setActive(v: boolean) {
  if (on === v) return hooks.layout();
  on = v;
  if (v) hooks.open();
  else { secIn.value = ""; fromAlarms = false; }
  paint();
  hooks.layout();
}

function open(v: View, returnTo: View | "" = "") {
  if (!on) { if (v === "form") reset(); hooks.open(); }
  view = v; back = returnTo;
  if (v === "setup") sayStep(() => t("gc.note_testing"));
  on = true;
  paint();
  hooks.layout();
  if (v === "form") setTimeout(() => title.focus(), 250); // after the panel shows
}

/** Back from the setup goes to the form it came from; the list goes back to the form; otherwise the panel closes (Settings or the menu shows again). */
function leave() {
  if (view === "link") return link.back();
  if (view === "list" || (view === "setup" && back === "form")) { view = "form"; paint(); hooks.layout(); } else setActive(false);
}

function reset() {
  when = defaultWhen(); len = 30; result = null; eventId = newEventId();
  title.value = ""; formMsg.textContent = "";
}

function sayStep(f: (() => string) | null) { setupSaid = f; setupMsg.textContent = f ? f() : ""; }

function paint() {
  setup.hidden = view !== "setup" || !on;
  form.hidden = view !== "form" || !on;
  listEl.hidden = view !== "list" || !on;
  linkEl.hidden = view !== "link" || !on;
  link.setShown(view === "link" && on);
  meetings.setShown(view === "list" && on);
  rowState.textContent = rowMsg || t(stateKey(state));
  rowBtn.textContent = t(buttonKey(state));
  go.textContent = t(state === "expired" ? "gc.log_in_again" : "alarm.connect");
  const d = new Date(); d.setDate(d.getDate() + when.day);
  $("#gc-day b").textContent = dayLabel(d, when.day);
  $("#gc-h b").textContent = String(Math.floor(when.mins / 60)).padStart(2, "0");
  $("#gc-m b").textContent = String(when.mins % 60).padStart(2, "0");
  for (const b of document.querySelectorAll<HTMLButtonElement>("#gc-len .chip")) {
    b.textContent = t("gc.len", { n: b.dataset.min! });
    b.setAttribute("aria-pressed", String(Number(b.dataset.min) === len));
  }
  foot.hidden = !!result;
  done.hidden = !result;
  copyBtn.hidden = !result?.meet;
  if (result && !copyTimer) doneText.textContent = t(meetSw.checked && !result.meet ? "gc.saved_no_meet" : "gc.saved");
}

function refresh() { paint(); hooks.layout(); }

function step(u: Unit, dir: number) { when = bump(when, u, dir); result = null; refresh(); }

async function login() {
  if (loginBusy) return;
  loginBusy = true; go.disabled = true;
  sayStep(() => t("gc.continue"));
  try {
    await invoke("gcal_login", { id: idIn.value.trim() || null, secret: secIn.value.trim() || null });
    idIn.value = secIn.value = "";
    sayStep(null);
    if (on && view === "setup") leave();
  } catch (e) {
    secIn.value = "";
    sayStep(() => te(e).slice(0, 110));
  }
  loginBusy = false; go.disabled = false;
}

async function create() {
  if (saveBusy || result) return; // a saved event is not saved twice
  const name = title.value.trim();
  if (!name) { formMsg.textContent = t("gc.need_title"); title.focus(); return; }
  if (state !== "on") { open("setup", "form"); sayStep(() => t("gc.need_login")); return; }
  saveBusy = true; save.disabled = true; form.inert = true; // no edits while the request runs
  formMsg.textContent = t("gc.saving");
  try {
    result = await invoke<Created>("gcal_create", { event: payload(name, when, len, meetSw.checked, eventId) });
    eventId = newEventId(); // a change after this Save makes a new event, as before
    formMsg.textContent = "";
  } catch (e) {
    formMsg.textContent = te(e).slice(0, 80);
  }
  saveBusy = false; save.disabled = false; form.inert = false;
  refresh();
}

function wheel(el: HTMLElement, u: Unit) {
  let acc = 0;
  el.addEventListener("wheel", (e) => {
    e.preventDefault();
    e.stopPropagation(); // not the volume wheel (music.ts)
    let dir = 0;
    if (Math.abs(e.deltaY) >= 40) dir = Math.sign(e.deltaY); // one mouse notch = one step; touchpads add up to 50
    else { acc += e.deltaY; if (Math.abs(acc) >= 50) { dir = Math.sign(acc); acc = 0; } }
    if (dir) step(u, dir);
  }, { passive: false });
}

export function init(h: typeof hooks) {
  hooks = h;
  title.maxLength = TITLE_MAX;
  meetSw.checked = prefs.getBool("gcal_meet", true);
  tile.addEventListener("click", () => open("form"));
  meetings.init(() => { if (view === "list") hooks.layout(); });
  // Back from the link dialog returns to the Alarms panel when it was opened from there (Esc is the same key), else to Settings or Home.
  link.init({ layout: () => hooks.layout(), close: () => { const a = fromAlarms; setActive(false); if (a) hooks.alarms(); } });
  window.addEventListener("mimi-open-calink", (e) => { // Settings and the alarm panel ask for it
    fromAlarms = (e as CustomEvent).detail === "alarms";
    if (fromAlarms) hooks.closeAlarms(); // the Alarms panel is always on top: it must give way to the dialog
    open("link");
  });
  listBtn.addEventListener("click", () => { view = "list"; back = "form"; paint(); hooks.layout(); });
  $("#gc-lback").addEventListener("click", leave);
  $("#gc-sback").addEventListener("click", leave);
  $("#gc-fback").addEventListener("click", () => setActive(false));
  for (const b of document.querySelectorAll<HTMLElement>("[data-gc-open]")) b.addEventListener("click", () => invoke("gcal_open_page", { step: Number(b.dataset.gcOpen) }).catch((e) => sayStep(() => te(e))));
  go.addEventListener("click", () => {
    if (state !== "expired" && (!idIn.value.trim() || !secIn.value.trim())) return sayStep(() => t("gc.need_fields"));
    void login();
  });
  for (const i of [idIn, secIn]) i.addEventListener("keydown", (e) => e.key === "Enter" && go.click());
  title.addEventListener("keydown", (e) => e.key === "Enter" && void create());
  save.addEventListener("click", () => void create());
  meetSw.addEventListener("change", () => { prefs.setBool("gcal_meet", meetSw.checked); result = null; refresh(); });
  for (const u of ["d", "h", "m"] as Unit[]) {
    const el = $("#gc-" + u + (u === "d" ? "ay" : ""));
    const [minus, , plus] = el.children as unknown as HTMLElement[];
    minus.addEventListener("click", () => step(u, -1));
    plus.addEventListener("click", () => step(u, 1));
    wheel(el, u);
  }
  for (const b of document.querySelectorAll<HTMLElement>("#gc-len .chip")) b.addEventListener("click", () => { len = Number(b.dataset.min); result = null; refresh(); });
  $("#gc-open").addEventListener("click", () => result && invoke("gcal_open_link", { url: result.link }).catch((e) => { formMsg.textContent = te(e).slice(0, 80); }));
  copyBtn.addEventListener("click", () => {
    if (!result?.meet) return;
    invoke("clipboard_write", { text: result.meet }).then(() => t("ask.copied"), () => t("ask.copy_failed")).then((m) => {
      doneText.textContent = m;
      clearTimeout(copyTimer);
      copyTimer = window.setTimeout(() => { copyTimer = 0; paint(); }, 1600);
    });
  });
  $("#gc-new").addEventListener("click", () => { reset(); refresh(); title.focus(); });
  document.addEventListener("keydown", (e) => { // Esc presses the back key of the view that shows
    if (e.key !== "Escape" || !on) return;
    e.preventDefault();
    if (escStep(!!(e.target as Element | null)?.closest?.("input, textarea"), true) === "blur") return (e.target as HTMLElement).blur(); // typed text stays; the next Esc is Back
    [...document.querySelectorAll<HTMLElement>("#gc-sback, #gc-fback, #gc-lback, #cl-back")].find((b) => b.offsetParent)?.click();
  });
  // Settings row: Connect opens the setup (or logs in again with the saved client); Disconnect forgets the account.
  rowBtn.addEventListener("click", () => {
    if (state === "on") { invoke("gcal_logout").catch(() => {}); return; }
    if (state === "off") return open("setup", "");
    if (rowBusy) return;
    rowBusy = true; rowMsg = t("set.finish_browser"); paint();
    invoke("gcal_login", { id: null, secret: null }).then(() => { rowMsg = ""; }, (e) => { rowMsg = te(e).slice(0, 70); setTimeout(() => { rowMsg = ""; paint(); }, 4000); }).then(() => { rowBusy = false; paint(); });
  });
  void listen<{ state: Gs }>("gcal-status", ({ payload: p }) => { state = p.state; rowMsg = ""; paint(); });
  invoke<{ state: Gs }>("gcal_status").then((s) => { state = s.state; paint(); }, () => {});
  window.addEventListener("mimi-lang", () => { if (setupSaid) setupMsg.textContent = setupSaid(); paint(); });
  paint();
}
