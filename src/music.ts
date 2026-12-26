// Music extras: dance to the real sound level, album color, live lyrics, new-song pop,
// and mouse-wheel volume. Works for any player that shows in the Windows media session.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { S } from "./state";
import * as eyes from "./eyes";
import { rowShown } from "./lyric-rule";

type Track = { title: string; artist: string; playing: boolean; duration: number; art: string };
type Line = { t: number; text: string };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mimi = $("#mimi"), faceWrap = $(".face-wrap"), lyricEl = $("#lyric");

let onLayout = () => {};
let position = () => 0;
let track: Track | null = null, trackKey = "", artSrc = "";
let color: string | null = null;
let lines: Line[] = [], lineIdx = -1, lineShown = false;
let popUntil = 0, popTimer = 0, settleTimer = 0;
const volRead = $("#c-vol");

/** The card shows the Windows volume ("vol 42"). Read it when the card opens; the wheel updates it. */
function showVol(v: number) {
  volRead.hidden = !(v >= 0);
  if (v >= 0) volRead.querySelector("b")!.textContent = String(Math.round(v * 100));
}
export function cardShown(on: boolean) {
  if (on) invoke<number>("volume_get").then(showVol, () => { volRead.hidden = true; });
}

/** The card shows its lyric bar only while there is a lyric line to show (main.ts sizes the card). */
export const hasLyrics = () => lineShown;

/** Album color for the mini and card modes, or null to keep the default. */
export const accent = () => color;
/** True for a moment after the song changes: main.ts then shows the card. */
export const popping = () => performance.now() < popUntil;
/** What the strip shows as title: the sung line while singing, else the song title. */
let stripLine = { text: "", lyric: false };
export const miniLine = () => stripLine;

export function init(layout: () => void, pos: () => number) {
  onLayout = layout;
  position = pos;
}

export function setMedia(m: Track | null) {
  track = m;
  const key = m ? m.title + "\u001f" + m.artist : "";
  if (key !== trackKey) {
    const hadTrack = trackKey !== "";
    trackKey = key;
    setLines([]);
    // Players often send the title first and the artist a moment later: wait until it settles.
    clearTimeout(settleTimer);
    settleTimer = window.setTimeout(() => {
      if (key !== trackKey || !track) return;
      loadLyrics(key, track);
      if (track.playing && hadTrack) {
        popUntil = performance.now() + 2600;
        clearTimeout(popTimer);
        popTimer = window.setTimeout(onLayout, 2650);
        onLayout();
      }
    }, 400);
  }
  const art = m?.art.startsWith("data:image/") ? m.art : "";
  if (art !== artSrc) {
    artSrc = art;
    if (!art) { color = null; onLayout(); }
    else pickColor(art).then((c) => { if (artSrc === art) { color = c; onLayout(); } });
  }
  onLayout();
}

// ---- album color ----
async function pickColor(src: string): Promise<string | null> {
  const img = new Image();
  img.src = src;
  try { await img.decode(); } catch { return null; }
  const N = 24, c = document.createElement("canvas");
  c.width = c.height = N;
  const g = c.getContext("2d", { willReadFrequently: true });
  if (!g) return null;
  g.drawImage(img, 0, 0, N, N);
  const px = g.getImageData(0, 0, N, N).data;
  // Vote by hue: bright, colorful pixels count most; grey and near-black ones barely count.
  const buckets = Array.from({ length: 12 }, () => ({ w: 0, h: 0, s: 0 }));
  for (let i = 0; i < px.length; i += 4) {
    const [h, s, l] = hsl(px[i], px[i + 1], px[i + 2]);
    const w = s * s * (l > 0.15 && l < 0.9 ? 1 : 0.05);
    const b = buckets[Math.floor(h / 30) % 12];
    b.w += w; b.h += h * w; b.s += s * w;
  }
  const best = buckets.reduce((a, b) => (b.w > a.w ? b : a));
  if (best.w < 2) return null; // a grey cover: keep Mimi's own color
  const h = best.h / best.w, s = Math.min(0.85, Math.max(0.5, best.s / best.w));
  return `hsl(${h.toFixed(0)} ${(s * 100).toFixed(0)}% 66%)`; // light enough to read on the dark body
}
function hsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, d = max - min;
  if (!d) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, s, l];
}

// ---- lyrics ----
function loadLyrics(key: string, m: Track) {
  if (!m.title) return;
  invoke<string | null>("lyrics", { artist: m.artist, title: m.title, duration: m.duration })
    .then((lrc) => { if (key === trackKey && lrc) setLines(parseLrc(lrc)); })
    .catch(() => {}); // no lyrics is normal; Mimi just shows none
}
function parseLrc(lrc: string): Line[] {
  const out: Line[] = [];
  for (const raw of lrc.split(/\r?\n/)) {
    const tags = [...raw.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)];
    const text = raw.replace(/\[[^\]]*\]/g, "").trim();
    for (const t of tags) out.push({ t: Number(t[1]) * 60 + Number(t[2]), text });
  }
  return out.sort((a, b) => a.t - b.t);
}
function setLines(l: Line[]) {
  lines = l; lineIdx = -1;
  lyricEl.textContent = "";
  showLine();
  onLayout();
}
let posHold = false, posHoldTimer = 0;
/** main.ts asks Rust for the real position: until it answers (at most 3 s) a media event with an old position must not hide the lyric row. */
export function holdRow(on: boolean) {
  clearTimeout(posHoldTimer);
  posHold = on;
  if (on) posHoldTimer = window.setTimeout(() => holdRow(false), 3000);
  else showLine();
}
/** Owns the small island's text: the sung line while singing, else the song title. */
export function showLine() {
  const pos = position() + 0.25;
  let i = -1;
  while (i + 1 < lines.length && lines[i + 1].t <= pos) i++;
  if (i < 0 && rowShown({ idx: i, shown: lineShown, hasLines: lines.length > 0, holding: posHold })) return; // an old position: keep the row and its line until media_position answers
  const text = i >= 0 ? lines[i].text || "♪" : "";
  if ((i >= 0) !== lineShown) { lineShown = i >= 0; mimi.classList.toggle("has-lyrics", lineShown); onLayout(); } // the bar waits for the first line
  if (i !== lineIdx) {
    lineIdx = i;
    lyricEl.textContent = text;
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) lyricEl.animate([{ opacity: 0, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], { duration: 250, easing: "ease-out" });
  }
  // The small island shows the lyric line while singing, and the title between lines.
  const lyric = !!(lines.length && text && text !== "♪"), mini = lyric ? text : (track?.title ?? "");
  if (stripLine.text !== mini || stripLine.lyric !== lyric) { stripLine = { text: mini, lyric }; window.dispatchEvent(new Event("mimi-line")); }
}
setInterval(() => { if (lines.length) showLine(); }, 200);

// ---- dance to the real sound ----
let target = 0, lvl = 0, lastLevelAt = 0, raf = 0;
// No frame is asked for while tucked or hidden: the next level event starts the loop again.
const wake = () => { if (!raf && !S.tucked && !document.hidden) raf = requestAnimationFrame(frame); };
// The next frame after a 30 ms wait: a rAF on every vsync (144 Hz screens) would run the whole render pipeline just to skip it.
const later = (ms: number) => { raf = window.setTimeout(() => { raf = 0; wake(); }, ms); };
listen<number>("level", ({ payload }) => {
  target = Math.min(1, payload * 1.6);
  if (payload > 0) lastLevelAt = performance.now();
  wake();
});
let lastFrame = 0;
function frame() {
  raf = 0;
  if (S.tucked || document.hidden) return; // nothing to show: the next level event starts it again
  const nowT = performance.now();
  if (nowT - lastFrame < 30) { later(30 - (nowT - lastFrame)); return; } // 30 fps is enough for the meters and the bob
  lastFrame = nowT;
  const live = !!track?.playing && performance.now() - lastLevelAt < 1500;
  mimi.classList.toggle("live", live);
  lvl += (target - lvl) * 0.35;
  if (!live) {
    faceWrap.style.translate = faceWrap.style.scale = "";
    eyes.beat(0);
    return;
  }
  eyes.beat(lvl);
  if (mimi.dataset.eye === "meter") { faceWrap.style.translate = faceWrap.style.scale = ""; later(30); return; } // the meters replace the bounce
  faceWrap.style.translate = `0 ${(-lvl * 4).toFixed(1)}px`;
  faceWrap.style.scale = (1 + lvl * 0.1).toFixed(3);
  later(30);
}

// A switch knob stretches while it slides (squash.css); the flag clears when the animation ends.
document.addEventListener("change", (e) => {
  const t = e.target as HTMLElement;
  if (!t.classList?.contains("sw")) return;
  t.dataset.pop = "1";
  setTimeout(() => delete t.dataset.pop, 400);
});

// ---- mouse wheel = Windows volume ----
let wheelAt = 0, volTimer = 0;
mimi.addEventListener("wheel", (e) => {
  // The Up-next list scrolls normally; a sideways scroll is not a volume change.
  if ((e.target as Element).closest("#sp-list, #alarms, #settings, #gcal, #ak-out, #sh-notes") || !e.deltaY) return; // the alarm drums and the scrolling panels use the wheel
  e.preventDefault();
  const now = performance.now();
  if (now - wheelAt < 60) return; // touchpads send many small events
  wheelAt = now;
  invoke<number>("volume_step", { delta: e.deltaY < 0 ? 0.04 : -0.04 }).then((v) => {
    if (v < 0) return;
    showVol(v);
    window.dispatchEvent(new CustomEvent("mimi-volume", { detail: v })); // strip.ts shows the volume strip
    mimi.style.setProperty("--vol", v.toFixed(2));
    mimi.dataset.vol = Math.round(v * 100) + "%";
    mimi.classList.add("vol");
    clearTimeout(volTimer);
    volTimer = window.setTimeout(() => mimi.classList.remove("vol"), 1200);
  }, () => {});
}, { passive: false });
