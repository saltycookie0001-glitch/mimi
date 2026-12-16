// Eye colour choice in Settings: round swatches. Mint (default) keeps the eyes following Mimi's mood;
// any other colour stays on the eyes (and the thin line under the island) in every mood except a ringing alarm.
import * as prefs from "./prefs";
import { t } from "./i18n";
import { DEFAULT_EYE, EYE_COLORS, eyeId, forced } from "./eyecolor-table";

const anchor = document.querySelector("#anchor") as HTMLElement;
const box = document.querySelector("#st-eyes") as HTMLElement;
let id = eyeId(prefs.getStr("eye", DEFAULT_EYE));

function apply() {
  const hex = forced(id);
  if (hex) anchor.style.setProperty("--eye-user", hex);
  else anchor.style.removeProperty("--eye-user");
  for (const b of box.querySelectorAll<HTMLButtonElement>("button")) {
    b.setAttribute("aria-pressed", String(b.dataset.id === id));
    const c = EYE_COLORS.find((e) => e.id === b.dataset.id)!;
    b.setAttribute("aria-label", t("eye.aria", { name: t(c.name) }));
    b.title = c.id === DEFAULT_EYE ? t("eye.mint_hint") : t(c.name);
  }
}

export function init() {
  for (const c of EYE_COLORS) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "swatch";
    b.dataset.id = c.id;
    b.style.setProperty("--sw", c.hex);
    b.addEventListener("click", () => { id = c.id; prefs.setStr("eye", id); apply(); });
    box.append(b);
  }
  window.addEventListener("mimi-lang", apply);
  apply();
}
