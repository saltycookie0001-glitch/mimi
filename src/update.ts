// In-app update, the part you see before the download panel: Rust (updater.rs) checks GitHub Releases and says "update-ready".
// The Home gear shows the state (an amber ring on the key and a small mark: filled = ready, hollow ring = downloading, "!" = failed) and
// opens Settings like always; Settings has a card at the top with the key (Install, Show or Try again and Download). update-flow.ts holds the flow.
// The gear icon itself stays cream. The mark takes no clicks: a click anywhere on the gear is a click on the gear.
import { t, type Key } from "./i18n";
import * as flow from "./update-flow";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const gear = $("#home-set"), box = $(".rkw"), mark = $("#home-mark");
const card = $("#st-upcard"), cmark = $("#st-upcard .gmark"), title = $("#st-upcard-t"), reason = $("#st-upcard-r"), main = $<HTMLButtonElement>("#st-upcard-main"), dl = $<HTMLButtonElement>("#st-upcard-dl");

function paint() {
  const g = flow.gear(), pop = flow.takePop();
  if (g) box.dataset.lit = g; else delete box.dataset.lit;
  mark.hidden = !g;
  for (const m of [mark, cmark]) { m.dataset.st = g; m.textContent = g === "fail" ? "!" : ""; }
  if (pop && g === "avail") { mark.classList.remove("pop"); void mark.offsetWidth; mark.classList.add("pop"); } // one short pop, no loop
  gear.setAttribute("aria-label", g ? t(("upd.gear_" + g) as Key) : t("common.settings")); // the state is in the label (the mark itself is hidden from readers)
  card.hidden = !g;
  card.dataset.st = g;
  if (!g) return;
  const n = flow.percent();
  title.textContent = g === "avail" ? t("upd.card_ready", { v: flow.available() ?? "" }) : g === "down" ? (n === null ? t("upd.card_down") : t("upd.card_pct", { n })) : t("upd.card_fail");
  reason.hidden = g !== "fail";
  reason.textContent = g === "fail" ? flow.reason() : "";
  main.textContent = g === "avail" ? t("set.install") : g === "down" ? t("set.show") : t("upd.retry_key");
  dl.hidden = g !== "fail";
  dl.textContent = t("upd.download_key");
}

/** The gear was pressed with the keyboard: the focus goes to the card key (Settings opens at the top, where the card is). */
export function focusCard() {
  if (!card.hidden) window.setTimeout(() => main.focus({ preventScroll: true }), 120);
}

export function init() {
  paint();
  window.addEventListener("mimi-lang", paint);
  window.addEventListener("mimi-update", paint);
  mark.addEventListener("animationend", () => mark.classList.remove("pop"));
  main.addEventListener("click", (e) => {
    const kbd = e.detail === 0, g = flow.gear();
    if (g === "down") flow.open(kbd);
    else flow.start(g === "fail" ? undefined : flow.available() ?? undefined, kbd);
  });
  dl.addEventListener("click", flow.download);
}
