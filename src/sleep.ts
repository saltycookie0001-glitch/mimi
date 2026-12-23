// Music sleep timer button on the music card. Each click goes to the next step:
// off -> 15 -> 30 -> 60 min -> off. Rust keeps the time and pauses the music.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n";

const STEPS = [15, 30, 60];
const btn = document.querySelector("#c-sleep") as HTMLButtonElement;
let endsAt = 0;
/** The step the owner picked (0 = off). The time left alone cannot tell it after the first minute. */
let step = 0;

const minutesLeft = () => (endsAt ? Math.max(0, Math.ceil((endsAt - Date.now()) / 60_000)) : 0);

function show() {
  const left = minutesLeft();
  btn.classList.toggle("on", left > 0);
  btn.querySelector("b")!.textContent = left > 0 ? String(left) : ""; // the moon is an icon; the minutes left sit beside it
  btn.setAttribute("aria-label", left > 0 ? t("sleep.pauses_in", { n: left }) : t("sleep.off_tip")); // not a title: a tooltip at the right edge is cut by the window
}

function set(ms: number) {
  endsAt = ms;
  const left = minutesLeft();
  // After a reload, take the smallest step that holds the time left.
  if (!left) step = 0;
  else if (!STEPS.includes(step) || step < left) step = STEPS.find((s) => s >= left) ?? STEPS[STEPS.length - 1];
  show();
}

export function init() {
  btn.addEventListener("click", () => {
    const next = minutesLeft() ? (STEPS[STEPS.indexOf(step) + 1] ?? 0) : STEPS[0]; // past the last step: off
    invoke<number>("sleep_timer_set", { minutes: next }).then((ms) => { step = next; set(ms); }, () => {});
  });
  listen<number>("sleep-timer", ({ payload }) => set(payload));
  // Events sent before a page reload are lost: ask Rust for the time now.
  invoke<number>("sleep_timer_now").then(set, () => {});
  window.addEventListener("mimi-lang", show);
  setInterval(show, 5_000);
  show();
}
