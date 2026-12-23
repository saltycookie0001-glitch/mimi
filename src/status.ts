// PC status: internet (Wi-Fi / cable / offline) and the battery of the Bluetooth headphones
// that play the sound. Shows chips on the home view and short notices when something changes.
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { showNotice, view } from "./alarm";
import { batteryLevel, lowWarning } from "./battery";
import { t } from "./i18n";

type Net = { online: boolean; kind: string };
type Hp = { name: string; battery: number; charging: boolean } | null;

const ICON = {
  wifi: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M3 9.5a13 13 0 0 1 18 0M6.5 13a8 8 0 0 1 11 0M10 16.5a3 3 0 0 1 4 0"/><circle cx="12" cy="19.5" r="1" fill="currentColor"/></svg>',
  wired: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="9" width="16" height="10" rx="2"/><path d="M8 9V5h8v4M9 13v2M12 13v2M15 13v2"/></svg>',
  hp: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M4 16v-4a8 8 0 0 1 16 0v4"/><rect x="3" y="14" width="4.5" height="7" rx="2" fill="currentColor"/><rect x="16.5" y="14" width="4.5" height="7" rx="2" fill="currentColor"/></svg>',
  off: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M3 9.5a13 13 0 0 1 5-3M21 9.5a13 13 0 0 0-8-3.4M10 16.5a3 3 0 0 1 4 0M4 4l16 16"/></svg>',
};

// Headphones glyph, a small battery (the fill is a rect whose width is set from code; the shine and the
// bolt show only while charging) and the percent.
const HP_HTML = `${ICON.hp}<svg class="bat" viewBox="0 0 24 24"><rect class="bat-body" x="1.5" y="6.5" width="18" height="11" rx="3" fill="none" stroke="currentColor" stroke-width="2"/><rect x="21" y="10.5" width="2" height="3" rx="1" fill="currentColor"/><rect class="bat-fill" x="4" y="9" width="13" height="6" rx="1.5" fill="currentColor"/><rect class="bat-shine" x="4" y="9" width="13" height="6" rx="1.5" fill="#fff"/><path class="bat-bolt" d="M11.6 6.2 7.4 12.4h3.1l-.9 5.4 4.4-6.4h-3.2z" fill="currentColor" stroke="#141218" stroke-width="1.1" stroke-linejoin="round" paint-order="stroke"/></svg><span></span>`;
const FILL_W = 13; // width of a full fill, in the SVG's own units

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const netEl = $("#home-net"), mimi = $("#mimi");
// The headphone chip shows on the home view and in the music card.
const hpEls = [$("#home-hp"), $("#c-hp")];

let net: Net | undefined, hp: Hp | undefined;
const armed = new Map<string, boolean>(); // low-battery warning armed per device
let onLayout = () => {};
let quiet = () => false;

/** `isQuiet`: true while Mimi is tucked away; then only alarms may speak. */
export function init(layout: () => void, isQuiet: () => boolean) {
  onLayout = layout; quiet = isQuiet;
  paint();
  // The first events may have gone out before this page loaded: ask for the current state.
  invoke<[Net | null, Hp]>("status_now").then(([n, h]) => {
    if (n && !net) net = n;
    if (hp === undefined) hp = h;
    paint();
  }).catch(() => {});
}
export const offline = () => !!net && !net.online;
/** Extra width the home view needs for the status chips. */

/** Notices never cover an alarm warning or the siren, but may replace an older status notice. */
let lastText = "";
function tell(text: string, stage: "soon" | "go", ms: number): boolean {
  const mine = view() === "notice" && $("#n-text").textContent === lastText;
  if (quiet() || (view() !== null && !mine)) return false;
  lastText = text;
  showNotice(text, stage, ms);
  return true;
}

/** The chip DOM is built once, so the fill can slide (CSS transition) when the level changes. */
function paintHp(el: HTMLElement) {
  el.hidden = !hp;
  if (hp) el.setAttribute("aria-label", hp.name); else el.removeAttribute("aria-label"); // no title: a tooltip at the right edge is cut by the window
  if (!hp) return;
  const fresh = !el.firstElementChild;
  if (fresh) el.innerHTML = HP_HTML; // constant markup; the device name only goes through `title`
  const { frac, tone } = batteryLevel(hp.battery);
  const fill = el.querySelector<SVGRectElement>(".bat-fill")!;
  const shine = el.querySelector<SVGRectElement>(".bat-shine")!;
  if (fresh) shine.style.transition = fill.style.transition = "none"; // the first paint does not animate
  fill.style.width = shine.style.width = `${(FILL_W * frac).toFixed(2)}px`;
  if (fresh) { fill.getBoundingClientRect(); shine.style.transition = fill.style.transition = ""; }
  el.classList.toggle("charging", !!hp.charging);
  el.dataset.tone = tone;
  el.lastElementChild!.textContent = `${Math.round(Number(hp.battery))}%`;
  el.classList.toggle("bad", hp.battery <= 20);
}

function paint() {
  netEl.innerHTML = !net ? "" : !net.online ? ICON.off : net.kind === "wifi" ? ICON.wifi : ICON.wired;
  if (net) netEl.setAttribute("aria-label", !net.online ? t("net.none") : net.kind === "wifi" ? t("net.wifi") : t("net.cable")); else netEl.removeAttribute("aria-label");
  netEl.hidden = !net;
  netEl.classList.toggle("bad", offline());
  for (const el of hpEls) paintHp(el);
  mimi.classList.toggle("offline", offline());
  onLayout();
}

window.addEventListener("mimi-lang", paint);

listen<Net>("net", ({ payload }) => {
  const was = net;
  net = payload;
  paint();
  if (!was) return; // the first report at start is not news
  if (was.online && !net.online) tell(t("net.lost"), "soon", 6000);
  if (!was.online && net.online) tell(t("net.back"), "go", 3000);
});

listen<Hp>("headphones", ({ payload }) => {
  const was = hp;
  hp = payload;
  paint();
  if (!hp) return;
  // Low-battery warning once per discharge cycle (see lowWarning); not while charging.
  const was0 = armed.get(hp.name) ?? true;
  const r = hp.charging ? { warn: false, armed: was0 } : lowWarning(was0, hp.battery);
  const shown = r.warn && tell(t("hp.low", { name: hp.name, pct: hp.battery }), "soon", 6000);
  armed.set(hp.name, r.warn && !shown ? was0 : r.armed); // not shown (tucked, alarm): try again next time
  if (!shown && was !== undefined && was?.name !== hp.name) tell(t("hp.connected", { name: hp.name, pct: hp.battery }), "go", 3500);
});
