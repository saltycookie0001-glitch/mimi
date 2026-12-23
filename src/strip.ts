// Live strips: the one-line island (324 x 44) for music, alarm soon, focus timer and a volume change.
// main.ts picks the mode ("mini" is the strip); this file fills #mini and keeps its numbers moving.
// Music: cover thumbnail left, play key always on the right; hover adds Previous and Next. A click opens the full panel (gesture.ts). Only transform and opacity move.
import { invoke } from "@tauri-apps/api/core";
import { S } from "./state";
import { ICON } from "./consts";
import { t } from "./i18n";
import * as alarm from "./alarm";
import * as focus from "./focus";
import * as music from "./music";
import { currentPos } from "./mediacard";
import { clock } from "./alarm-util";
import { snapAccent } from "./eyes-util";
import * as marquee from "./marquee";
import * as flow from "./update-flow";
import { fmtClock, fmtRemain, fmtSoon, pickStrip, VOLUME_MS, type StripKind } from "./strip-util";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mimi = $("#mimi"), mini = $("#mini"), box = $("#mini-title"), right = $("#mini-r"), volBar = $("#mini-vbar"), volNum = $("#mini-vnum");
const mq = document.createElement("span");
mq.className = "mq";
box.append(mq);
const keys = [...mini.querySelectorAll<HTMLButtonElement>("[data-sk]")];
const key = (n: string) => keys.find((b) => b.dataset.sk === n)!;
const cov = $("#mini-cov"), covImg = cov.querySelector("img")!;

let replayNext = false; // a new title: slide once when it is measured
let layout = () => {}, volUntil = 0, volTimer = 0, sig = "", measureTimer = 0;

export const kind = (): StripKind | null =>
  pickStrip({ update: flow.pillOn(), alarmSoon: !!alarm.soon(), timer: focus.running(), volumeUntil: volUntil, musicPlaying: !!S.media?.playing, now: Date.now() });

/** Accent of the strip: amber for alarm, timer and volume; the album colour (mint, coral or amber; styles.css maps it to Kiln colours) for music. */
export function accent(): string | null {
  const k = kind();
  return k === "alarm" || k === "timer" || k === "volume" || k === "update" ? "#FFB020" : k === "music" ? snapAccent(music.accent()) : null;
}

const el = (tag: string, cls: string, text: string) => { const e = document.createElement(tag); if (cls) e.className = cls; e.textContent = text; return e; };

const isLyric = () => !!mq.querySelector(".lyr");

/** A long title slides out and back once (marquee.ts), then rests. A new title or a hover plays it again. */
function measure() {
  if (box.clientWidth <= 0) return;
  const changed = marquee.apply(box, mq);
  if (changed || replayNext) { replayNext = false; if (!isLyric()) marquee.replay(box); } // a sung line is clipped with the edge fade: it changes every few seconds and must not move
}
new ResizeObserver(() => { if (box.clientWidth > 0) measureSoon(80); }).observe(box); // the island grows over .55 s: measure again at the real width
// Measure at a few moments after the strip changes (the size change takes .55 s); measure() is idempotent, so a slide that has run is not played again.
const measureSoon = (ms: number) => { clearTimeout(measureTimer); measureTimer = window.setTimeout(() => { measure(); measureTimer = window.setTimeout(measure, 700); }, ms); };

function right_(k: StripKind): string {
  if (k === "music") return S.media ? fmtRemain(S.media.duration, currentPos()) : "";
  if (k === "update") return flow.pillRight();
  if (k === "alarm") { const a = alarm.soon(); return a ? fmtSoon(a.at - Date.now()) : ""; }
  if (k === "timer") { const f = focus.info(); return f?.end_at ? fmtClock(f.end_at - Date.now()) : ""; } // the LED time window (strip.css)
  return "";
}

/** Writes the right slot. The timer LED draws ":" as two round dots (the Doto colon is a cross). */
function setRight(r: string, led: boolean) {
  const v = (led ? "L" : "T") + r;
  if (right.dataset.v === v) return;
  right.dataset.v = v;
  if (led) { right.setAttribute("role", "img"); right.setAttribute("aria-label", r); } else { right.removeAttribute("role"); right.removeAttribute("aria-label"); } // the LED dots alone read as "2455"
  if (!led || !r.includes(":")) { right.textContent = r; return; }
  const [a, b] = r.split(":"), cl = document.createElement("i");
  cl.className = "cl";
  cl.append(document.createElement("b"), document.createElement("b"));
  right.replaceChildren(a, cl, b);
}

/** The numbers that move every second. */
export function tick(force = false) {
  if (!force && (S.mode !== "mini" || document.hidden)) return; // paint() runs before S.mode changes: it forces the first fill
  const k = kind();
  if (!k) return;
  if (k !== mini.dataset.kind && S.mode === "mini") { layout(); return; } // e.g. the alarm was switched off: re-pick the strip
  if (k !== "volume" && S.mode === "mini") measure(); // cheap and idempotent (no replay): heals a width measured in the middle of the size change
  setRight(right_(k), k === "timer");
}

/** Fills the strip for the current kind. Called by main.ts at every render while the mode is "mini". */
export function paint(wasMini: boolean) {
  const k = kind();
  if (!k) return;
  mini.dataset.kind = k;
  mini.dataset.ustate = k === "update" ? flow.state() : "";
  let s = k, nodes: Node[] = [];
  if (k === "music" && S.media) {
    const m = music.miniLine();
    s = "m|" + m.text + "|" + (m.lyric ? "" : S.media.artist);
    nodes = m.lyric ? [el("span", "lyr", m.text)] : [el("b", "", m.text), ...(S.media.artist ? [el("span", "dim", S.media.artist)] : [])];
  } else if (k === "update") {
    s = "u|" + flow.pillLeft();
    nodes = [el("b", "", flow.pillLeft())];
  } else if (k === "alarm") {
    const a = alarm.soon();
    if (!a) return;
    s = "a|" + a.id + "|" + a.at + "|" + a.label;
    nodes = [el("b", "", a.label), el("span", "n acc", clock(a.at))]; // the countdown is the amber chip on the right (strip.css)
  } else if (k === "timer") {
    s = "t|" + focus.length();
    const f = focus.info();
    nodes = [el("b", "", t("strip.focus")), el("span", "dim", f ? t("strip.of", { t: fmtClock(f.len_min * 60_000) }) : "")];
  } else {
    const v = Number(mimi.style.getPropertyValue("--vol")) || 0;
    volBar.style.setProperty("--v", v.toFixed(2));
    volNum.textContent = String(Math.round(v * 100));
  }
  if (s !== sig || !wasMini) {
    if (k !== "volume") mq.replaceChildren(...nodes);
    sig = s;
    replayNext = true;
    measureSoon(wasMini ? 120 : 700); // after the .55 s size change the box has its real width
  }
  if (k === "music") {
    key("toggle").innerHTML = S.media?.playing ? ICON.pause : ICON.play;
    const art = S.media?.art.startsWith("data:image/") ? S.media.art : ""; // only the data: URL the Rust side builds
    if (covImg.getAttribute("src") !== art) art ? covImg.setAttribute("src", art) : covImg.removeAttribute("src");
    cov.classList.toggle("has-art", !!art);
  }
  tick(true);
}

/** The wheel changed the Windows volume: show the volume strip for about 2 s. */
function volume(v: number) {
  volUntil = Date.now() + VOLUME_MS;
  mimi.style.setProperty("--vol", v.toFixed(2));
  layout();
  clearTimeout(volTimer);
  volTimer = window.setTimeout(layout, VOLUME_MS + 50);
}

export function init(h: { layout: () => void }) {
  layout = h.layout;
  key("prev").innerHTML = ICON.prev; key("toggle").innerHTML = ICON.pause; key("next").innerHTML = ICON.next;
  for (const b of keys) b.addEventListener("click", () => { void invoke("media_control", { action: b.dataset.sk }); });
  window.addEventListener("mimi-volume", ((e: CustomEvent<number>) => volume(e.detail)) as EventListener);
  window.addEventListener("mimi-line", () => { if (S.mode === "mini") paint(true); });
  window.addEventListener("mimi-lang", () => { sig = ""; if (S.mode === "mini") paint(true); });
  window.addEventListener("mimi-update", () => { if (S.mode === "mini") paint(true); });
  window.setInterval(tick, 1000);
  // A hidden page (full-screen hide, minimised) must not keep the title sliding.
  // The pointer comes over Mimi: the title slides again.
  let wasHov = false;
  new MutationObserver(() => { const h = mimi.classList.contains("hov"); if (h && !wasHov && S.mode === "mini" && !isLyric()) marquee.replay(box); wasHov = h; }).observe(mimi, { attributes: true, attributeFilter: ["class"] });
  document.addEventListener("visibilitychange", () => mimi.classList.toggle("paused", document.hidden));
}


