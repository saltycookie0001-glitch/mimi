// PC status: internet (Wi-Fi / cable / offline) and the battery of the Bluetooth headphones
// that play the sound. Shows chips on the home view and short notices when something changes.
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { showNotice, view } from "./alarm";

type Net = { online: boolean; kind: string };
type Hp = { name: string; battery: number } | null;

const ICON = {
  wifi: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M3 9.5a13 13 0 0 1 18 0M6.5 13a8 8 0 0 1 11 0M10 16.5a3 3 0 0 1 4 0"/><circle cx="12" cy="19.5" r="1" fill="currentColor"/></svg>',
  wired: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="9" width="16" height="10" rx="2"/><path d="M8 9V5h8v4M9 13v2M12 13v2M15 13v2"/></svg>',
  hp: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M4 16v-4a8 8 0 0 1 16 0v4"/><rect x="3" y="14" width="4.5" height="7" rx="2" fill="currentColor"/><rect x="16.5" y="14" width="4.5" height="7" rx="2" fill="currentColor"/></svg>',
  off: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M3 9.5a13 13 0 0 1 5-3M21 9.5a13 13 0 0 0-8-3.4M10 16.5a3 3 0 0 1 4 0M4 4l16 16"/></svg>',
};

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const netEl = $("#home-net"), mimi = $("#mimi");
// The headphone chip shows on the home view and in the music card.
const hpEls = [$("#home-hp"), $("#c-hp")];

let net: Net | undefined, hp: Hp | undefined;
const warned = new Set<string>();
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

function paint() {
  netEl.innerHTML = !net ? "" : !net.online ? ICON.off : net.kind === "wifi" ? ICON.wifi : ICON.wired;
  netEl.title = !net ? "" : !net.online ? "No internet" : net.kind === "wifi" ? "Wi-Fi: online" : "Cable: online";
  netEl.style.display = net ? "" : "none";
  netEl.classList.toggle("bad", offline());
  for (const el of hpEls) {
    // The icon is a constant and the battery a number; the device name only goes through `title`.
    el.innerHTML = hp ? `${ICON.hp}<span>${Math.round(Number(hp.battery))}%</span>` : "";
    el.title = hp ? hp.name : "";
    el.style.display = hp ? "" : "none";
    el.classList.toggle("bad", !!hp && hp.battery <= 20);
  }
  mimi.classList.toggle("offline", offline());
  onLayout();
}

listen<Net>("net", ({ payload }) => {
  const was = net;
  net = payload;
  paint();
  if (!was) return; // the first report at start is not news
  if (was.online && !net.online) tell("📡 No internet. I'll tell you when it's back", "soon", 6000);
  if (!was.online && net.online) tell("✨ Back online!", "go", 3000);
});

listen<Hp>("headphones", ({ payload }) => {
  const was = hp;
  hp = payload;
  paint();
  if (!hp) return;
  const low = hp.battery <= 10 ? 10 : hp.battery <= 20 ? 20 : 0;
  if (low && !warned.has(hp.name + low)) {
    // Remember the warning only once it was really shown (not while tucked or behind an alarm).
    if (tell(`🪫 ${hp.name}: battery ${hp.battery}%. Charge soon!`, "soon", 6000)) warned.add(hp.name + low);
  } else if (was !== undefined && was?.name !== hp.name) {
    tell(`🎧 ${hp.name} connected · ${hp.battery}%`, "go", 3500);
  }
  if (hp.battery > 30) { warned.delete(hp.name + 10); warned.delete(hp.name + 20); } // charged again
});
