// Music sleep timer button on the music card. Each click goes to the next step:
// off -> 15 -> 30 -> 60 min -> off. Rust keeps the time and pauses the music.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const STEPS = [15, 30, 60];
const btn = document.querySelector("#c-sleep") as HTMLButtonElement;
let endsAt = 0;
/** The step the owner picked (0 = off). The time left alone cannot tell it after the first minute. */
let step = 0;

const minutesLeft = () => (endsAt ? Math.max(0, Math.ceil((endsAt - Date.now()) / 60_000)) : 0);

function show() {
  const left = minutesLeft();
  btn.classList.toggle("on", left > 0);
  btn.textContent = left > 0 ? `☾${left}` : "☾";
  btn.title = left > 0 ? `Music pauses in ${left} min. Click for more time or off.` : "Sleep timer: pause the music later";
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
  setInterval(show, 5_000);
  show();
}
