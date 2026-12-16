// Settings rows "Focus length" (15, 25 or 45 minutes) and "Focus streak" (with a two-click Reset).
import * as prefs from "./prefs";
import { t } from "./i18n";
import * as focus from "./focus";
import { LENGTHS, lenOr, streakText, type Focus } from "./focus-util";

const box = document.querySelector("#st-fo-len") as HTMLElement;
const state = document.querySelector("#st-fo-streak") as HTMLElement;
const reset = document.querySelector("#st-fo-reset") as HTMLButtonElement;
let sure = 0;

function paint() {
  const cur = lenOr(prefs.getStr("focuslen", "25"));
  for (const b of box.querySelectorAll("button")) { b.setAttribute("aria-pressed", String(Number(b.dataset.min) === cur)); b.textContent = t("focus.len_chip", { n: Number(b.dataset.min) }); }
  const s = focus.info();
  state.textContent = streakText(s?.streak ?? 0, s?.best ?? 0);
  reset.hidden = !s || (s.streak <= 0 && s.best <= 0);
  reset.textContent = t(sure ? "focus.sure" : "focus.reset");
}

export function init() {
  for (const m of LENGTHS) {
    const b = document.createElement("button");
    b.className = "chip wide";
    b.dataset.min = String(m);
    b.addEventListener("click", () => {
      prefs.setStr("focuslen", String(m));
      window.dispatchEvent(new CustomEvent("mimi-pref", { detail: { key: "focuslen", on: true } }));
      paint();
    });
    box.append(b);
  }
  reset.addEventListener("click", () => {
    if (!sure) { sure = window.setTimeout(() => { sure = 0; paint(); }, 3000); return paint(); }
    clearTimeout(sure); sure = 0;
    void focus.reset();
  });
  window.addEventListener("mimi-focus", ((_: CustomEvent<Focus | null>) => paint()) as EventListener);
  window.addEventListener("mimi-lang", paint);
  paint();
}
