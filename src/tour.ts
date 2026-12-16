// First-start tour: three tips in a small card under the island, one at a time (Next / Skip).
// Rust (tour.rs) says whether this is a fresh install; Settings has "Show again".
import { invoke } from "@tauri-apps/api/core";
import { view } from "./alarm";
import { $ } from "./state";
import { t } from "./i18n";
import { tips, nextStep } from "./tour-util";

let on = false, step = 0, auto = 0;
let hooks = { layout: () => {}, tucked: () => false, before: () => {} };
const text = $("#t-text"), dots = $("#t-dots"), next = $<HTMLButtonElement>("#t-next");

export const active = () => on;

function paint() {
  const all = tips();
  text.textContent = all[step] ?? "";
  next.textContent = t(nextStep(step, all.length) === null ? "tour.got_it" : "tour.next");
  dots.replaceChildren(...all.map((_, i) => Object.assign(document.createElement("i"), { className: i === step ? "on" : "" })));
}

export function start() {
  clearInterval(auto); // the automatic start must not run again after "Show again"
  hooks.before(); // close Settings first
  step = 0; on = true;
  paint();
  hooks.layout();
}

function finish() {
  if (!on) return;
  on = false;
  invoke("tour_done").catch(() => {}); // marked seen (also when skipped)
  hooks.layout();
}

export function init(h: typeof hooks) {
  hooks = h;
  $("#t-skip").addEventListener("click", finish);
  next.addEventListener("click", () => {
    const n = nextStep(step, tips().length);
    if (n === null) return finish();
    step = n;
    paint();
  });
  $("#st-tour").addEventListener("click", start);
  window.addEventListener("mimi-lang", () => { if (on) paint(); });
  // A fresh install: 6 s after start, once nothing else is on screen and Mimi is not tucked.
  invoke<boolean>("tour_due").then((due) => {
    if (!due) return;
    auto = window.setInterval(() => {
      if (hooks.tucked() || view() !== null) return;
      clearInterval(auto);
      start();
    }, 6000);
  }, () => {});
}
