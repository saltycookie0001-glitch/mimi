// Focus timer: the chip on the main menu starts a session (25 min by default); Rust (focus.rs) keeps the time.
// While it runs: focused eyes, a thin line that fills under the island, the minutes left on the chip.
// At the end: "Time for a break!" with today's stars. Seven days in a row put a crown on Mimi.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as prefs from "./prefs";
import { tell } from "./tell";
import type { NoticeExtra } from "./alarm";
import { t } from "./i18n";
import { fmtLeft, lenOr, progress, starsText, streakText, type Focus } from "./focus-util";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mimi = $("#mimi"), chip = $("#home-focus"), stop = $("#home-focus-x"), bar = $("#focus-bar"), txt = chip.querySelector("span")!;
let st: Focus | null = null, timer = 0, layout = () => {};
// Today (today.ts) binds a session to a task: when one ends it answers with the Done / Not yet keys for the break notice (one question, one notice).
let endHook: (unseen: boolean) => NoticeExtra | undefined = () => undefined;
/** today.ts: called when a session ended (also one that ended while Mimi was closed: unseen); the answer goes on the break notice. */
export const onEnd = (f: typeof endHook) => { endHook = f; };

export const running = () => !!st?.end_at && st.end_at > Date.now();
export const length = () => lenOr(prefs.getStr("focuslen", "25"));
export const info = () => st;
export const start = () => invoke<Focus>("focus_start", { minutes: length() }).then(set, () => {}); // the chip and the Kiln start it
export const halt = () => invoke<Focus>("focus_stop").then(set, () => {});

function paint(notify = true) {
  const run = running();
  mimi.classList.toggle("focusing", run);
  mimi.classList.toggle("has-crown", !!st?.crown);
  stop.hidden = !run;
  txt.textContent = run ? fmtLeft(st!.end_at! - Date.now()) : "";
  chip.classList.toggle("on", run);
  chip.setAttribute("aria-label", run ? t("focus.chip_run") : t("focus.chip_idle", { n: length(), streak: streakText(st?.streak ?? 0, st?.best ?? 0) })); // aria-label, not a title: a tooltip at the right edge is cut by the window
  bar.style.setProperty("--p", run ? progress(st!.end_at!, st!.len_min, Date.now()).toFixed(3) : "0"); // the line grows with transform (focus.css)
  if (notify) window.dispatchEvent(new CustomEvent("mimi-focus", { detail: st })); // the 1 s tick only moves the chip and the line
  if (run && !timer) timer = window.setInterval(() => paint(false), 1000);
  if (!run && timer) { clearInterval(timer); timer = 0; if (st?.end_at) { st = { ...st, end_at: null }; layout(); } }
}

function set(s: Focus) {
  const was = running();
  st = s;
  paint();
  if (was !== running()) layout(); // the eyes change with the session
}

export function init(render: () => void) {
  layout = render;
  chip.addEventListener("click", () => {
    if (running()) tell(t("focus.left_notice", { left: fmtLeft(st!.end_at! - Date.now()) }), "soon", 4000);
    else void start();
  });
  stop.addEventListener("click", () => void halt());
  void listen<Focus>("focus-done", ({ payload }) => {
    const extra = endHook(false); // before set(): the binding changes first, so the stop rule of today.ts does not see a plain stop
    set(payload);
    tell(t("focus.break_done", { stars: starsText(payload.stars_today) }), "go", 9000, extra, true);
  });
  void listen<Focus>("focus-state", ({ payload }) => set(payload)); // focus.json was held at start and is read now
  window.addEventListener("mimi-lang", () => paint(false));
  window.addEventListener("mimi-pref", ((e: CustomEvent<{ key: string }>) => { if (e.detail.key === "focuslen") paint(); }) as EventListener);
  invoke<Focus>("focus_status").then((s) => {
    const extra = s.unseen ? endHook(true) : undefined;
    set(s);
    if (s.unseen) tell(t("focus.break_done", { stars: starsText(s.stars_today) }), "go", 9000, extra, true); // it ended while Mimi was closed
  }, () => {});
}

/** Settings "Reset streak". */
export const reset = () => invoke<Focus>("focus_reset").then(set, () => {});
