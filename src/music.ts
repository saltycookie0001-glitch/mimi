// Music extras: dance to the real sound level, album color, live lyrics, new-song pop,
// and mouse-wheel volume. Works for any player that shows in the Windows media session.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Track = { title: string; artist: string; playing: boolean; duration: number; art: string };
type Line = { t: number; text: string };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mimi = $("#mimi"), faceWrap = $(".face-wrap"), lyricEl = $("#lyric"), miniTitle = $("#mini-title");
const eqBars = [...document.querySelectorAll<HTMLElement>(".eq i")];

let onLayout = () => {};
let position = () => 0;
let track: Track | null = null, trackKey = "", artSrc = "";
let color: string | null = null;
let lines: Line[] = [], lineIdx = -1;
let popUntil = 0, popTimer = 0, settleTimer = 0;

/** Album color for the mini and card modes, or null to keep the default. */
export const accent = () => color;
/** True for a moment after the song changes: main.ts then shows the card. */
export const popping = () => performance.now() < popUntil;
/** Extra card height for the lyric line. */
export const extraHeight = () => (lines.length ? 22 : 0);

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
  mimi.classList.toggle("has-lyrics", l.length > 0);
  showLine();
  onLayout();
}
/** Owns the small island's text: the sung line while singing, else the song title. */
export function showLine() {
  const pos = position() + 0.25;
  let i = -1;
  while (i + 1 < lines.length && lines[i + 1].t <= pos) i++;
  const text = i >= 0 ? lines[i].text || "♪" : "";
  if (i !== lineIdx) {
    lineIdx = i;
    lyricEl.textContent = text;
    lyricEl.animate([{ opacity: 0, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], { duration: 250, easing: "ease-out" });
  }
  // The small island shows the lyric line while singing, and the title between lines.
  const mini = lines.length && text && text !== "♪" ? text : (track?.title ?? "");
  if (miniTitle.textContent !== mini) miniTitle.textContent = mini;
}
setInterval(() => { if (lines.length) showLine(); }, 200);

// ---- dance to the real sound ----
let target = 0, lvl = 0, lastLevelAt = 0, raf = 0;
listen<number>("level", ({ payload }) => {
  target = Math.min(1, payload * 1.6);
  if (payload > 0) lastLevelAt = performance.now();
  if (!raf) raf = requestAnimationFrame(frame);
});
function frame() {
  raf = 0;
  const live = !!track?.playing && performance.now() - lastLevelAt < 1500;
  mimi.classList.toggle("live", live);
  lvl += (target - lvl) * 0.35;
  if (!live) {
    faceWrap.style.translate = faceWrap.style.scale = "";
    for (const b of eqBars) b.style.height = "";
    return;
  }
  faceWrap.style.translate = `0 ${(-lvl * 4).toFixed(1)}px`;
  faceWrap.style.scale = (1 + lvl * 0.1).toFixed(3);
  const t = performance.now() / 90;
  eqBars.forEach((b, i) => (b.style.height = (3 + lvl * 11 * (0.6 + 0.4 * Math.abs(Math.sin(t + i * 1.7)))).toFixed(1) + "px"));
  raf = requestAnimationFrame(frame);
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
    mimi.style.setProperty("--vol", v.toFixed(2));
    mimi.dataset.vol = Math.round(v * 100) + "%";
    mimi.classList.add("vol");
    clearTimeout(volTimer);
    volTimer = window.setTimeout(() => mimi.classList.remove("vol"), 1200);
  }, () => {});
}, { passive: false });
