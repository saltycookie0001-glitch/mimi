// Seasonal looks and the birthday look: a tiny CSS decoration on the eyes, and confetti once on the day.
// A ringing alarm, a near warning, a panel or the tuck hide the decoration (styles/seasons.css).
import * as prefs from "./prefs";
import * as fx from "./fx";
import { tell } from "./tell";
import { t } from "./i18n";
import { look, topDeco, type Look } from "./seasons-util";

const mimi = document.querySelector("#mimi") as HTMLElement;
const deco = document.querySelector(".deco") as HTMLElement;
const birthday = () => prefs.getStr("birthday");
const on = () => prefs.getBool("seasons", true);
const today = (d: Date) => d.getFullYear() + "-" + (d.getMonth() + 1) + "-" + d.getDate();

/** The day counts as celebrated only when the confetti really ran (not while tucked, ringing or with reduced motion). */
function celebrate(l: Look, d: Date) {
  const [key, text] = l.birthday ? ["bdayshown", t("seasons.birthday")] : l.newYear ? ["nyshown", t("seasons.newyear")] : ["", ""];
  if (!key || prefs.getStr(key) === today(d) || !fx.confetti()) return;
  prefs.setStr(key, today(d));
  tell(text, "go", 9000);
}

function apply(celebrating: boolean) {
  const d = new Date(), l = look(d, birthday()), seasons = on();
  const top = l.birthday || seasons ? topDeco(l) : "";
  deco.className = top ? "deco d-" + top : "deco";
  mimi.classList.toggle("s-summer", seasons && l.season === "summer"); // summer adds the shades (a second part)
  mimi.classList.toggle("has-deco", !!top);
  if (celebrating) celebrate(l, d);
}

function nextMidnight() {
  const n = new Date();
  setTimeout(() => { apply(true); nextMidnight(); }, new Date(n.getFullYear(), n.getMonth(), n.getDate() + 1, 0, 0, 2).getTime() - n.getTime());
}

export function init() {
  window.addEventListener("mimi-pref", ((e: CustomEvent<{ key: string }>) => { if (e.detail.key === "seasons" || e.detail.key === "birthday") apply(false); }) as EventListener);
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "visible") apply(false); });
  apply(false);
  setTimeout(() => apply(true), 2500); // after the first screen: the confetti and the notice are seen
  nextMidnight();
}
