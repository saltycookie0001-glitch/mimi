// Spotify mod: the Spotify button on Mimi opens the owner's Spotify player through the Web API
// (play/pause/skip/seek need Premium). It needs no match with the Windows media session, so it
// also works for the web player. The like / shuffle / repeat / Up next parts come from spotify.ts.
import { invoke } from "@tauri-apps/api/core";
import { ICON } from "./consts";
import * as spotify from "./spotify";
import { t, te } from "./i18n";
import { fmtTrack } from "./time-util";

type Now = { title: string; sub: string; art: string; playing: boolean; pos: number; dur: number; at: number };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const cover = $("#spot .cover"), img = cover.querySelector("img")!, title = $("#s-title"), sub = $("#s-sub");
const posEl = $("#s-pos"), durEl = $("#s-dur"), bar = $("#s-bar"), fill = bar.firstElementChild as HTMLElement;
const toggleBtn = $('#spot [data-sp="toggle"]');

let on = false, now: Now | null = null, onLayout = () => {};
let timer = 0, ticks = 0, loadId = 0, note = "", noteTimer = 0;
// After a click, Spotify still reports the old state for a moment: the 2 s poll ignores it until then.
let holdUntil = 0;
const hold = () => (holdUntil = performance.now() + 800);
const api = <T = any>(method: string, path: string) => invoke<T>("spotify_api", { method, path, body: null });
const fmt = fmtTrack; // 00:00, the same as the music card

export const active = () => on;

export function init(layout: () => void) {
  onLayout = layout;
  window.addEventListener("mimi-lang", () => { if (on) paint(); });
  for (const b of document.querySelectorAll<HTMLElement>(".spot-open")) b.innerHTML = ICON.spotify;
  for (const b of document.querySelectorAll<HTMLButtonElement>("#spot [data-sp]")) {
    const a = b.dataset.sp!;
    b.innerHTML = a === "toggle" ? ICON.play : ICON[a as "prev" | "next"];
    b.addEventListener("click", () => act(a));
  }
  // Click or drag start on the bar: seek there. Stop the event so it is not a tuck drag.
  bar.addEventListener("pointerdown", (e) => {
    e.stopPropagation();
    if (e.button !== 0 || !now?.dur) return;
    const r = bar.getBoundingClientRect();
    const s = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * now.dur;
    hold();
    Object.assign(now, { pos: s, at: performance.now() });
    tick();
    api("PUT", `/me/player/seek?position_ms=${Math.round(s * 1000)}`).catch(fail);
    later();
  });
}

/** Opens (true) or closes the Spotify panel. main.ts shows it while `active()`. */
export function setActive(v: boolean) {
  if (v === on) return;
  on = v;
  spotify.mount(v ? $("#spot-extra") : null);
  clearInterval(timer);
  if (v) {
    paint();
    load();
    // Move the time every 0.5 s; ask Spotify every 2 s.
    timer = window.setInterval(() => {
      if (!spotify.connected()) return setActive(false); // the login ended: close, no more errors
      tick();
      if (++ticks % 4 === 0 && performance.now() >= holdUntil) load();
    }, 500);
  }
  onLayout();
}

const cur = () => (!now ? 0 : Math.min(now.dur, now.pos + (now.playing ? (performance.now() - now.at) / 1000 : 0)));
function fail(e: unknown) {
  note = te(e).slice(0, 80);
  clearTimeout(noteTimer);
  noteTimer = window.setTimeout(() => { note = ""; paint(); }, 4000);
  paint();
}
/** Asks Spotify again after a click, when the player has caught up (after the hold). */
function later() { setTimeout(() => { if (on && performance.now() >= holdUntil) load(); }, 850); }

async function load() {
  const id = ++loadId;
  try {
    const p = await api("GET", "/me/player");
    // Drop an older reply, a reply after a close, and one from before the newest click.
    if (id !== loadId || !on || performance.now() < holdUntil) return;
    const t = p?.item;
    const images: { url: string }[] = t?.album?.images ?? t?.images ?? [];
    const next: Now | null = t ? {
      title: String(t.name ?? ""),
      sub: ((t.artists ?? (t.show ? [t.show] : [])) as any[]).map((a) => a?.name).filter(Boolean).join(", "),
      art: String(images[1]?.url ?? images[0]?.url ?? ""),
      playing: !!p.is_playing, pos: (p.progress_ms ?? 0) / 1000, dur: (t.duration_ms ?? 0) / 1000, at: performance.now(),
    } : null;
    if (next?.title !== now?.title) spotify.sync(); // a new song: reload like / shuffle / repeat
    now = next;
  } catch (e) { fail(e); }
  paint();
}

async function act(a: string) {
  hold();
  try {
    if (a === "toggle") {
      const play = !now?.playing;
      if (now) Object.assign(now, { pos: cur(), at: performance.now(), playing: play });
      paint();
      await api("PUT", `/me/player/${play ? "play" : "pause"}`);
    } else {
      await api("POST", `/me/player/${a === "next" ? "next" : "previous"}`);
    }
  } catch (e) { fail(e); }
  later();
}

function paint() {
  title.textContent = now?.title || t("sp.nothing_on");
  sub.textContent = note || now?.sub || t("sp.pick_device");
  // Only https images from Spotify's servers.
  const art = now?.art.startsWith("https://") ? now.art : "";
  if (img.getAttribute("src") !== art) art ? img.setAttribute("src", art) : img.removeAttribute("src");
  cover.classList.toggle("has-art", !!art);
  toggleBtn.innerHTML = now?.playing ? ICON.pause : ICON.play;
  tick();
}

function tick() {
  const p = cur();
  posEl.textContent = fmt(p);
  durEl.textContent = now?.dur ? fmt(now.dur) : "--:--";
  fill.style.width = (now?.dur ? (p / now.dur) * 100 : 0).toFixed(2) + "%";
}
