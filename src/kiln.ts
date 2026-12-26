// The Kiln panel (mode "kiln"): a kiln that fires a clay piece every few finished focus sessions. Views: the kiln, Pieces, Mirror (kiln-view.ts draws them).
// Rust (grow.rs) counts the sessions and keeps the worn look; this file keeps only what the screen needs. A piece that was earned while Mimi was closed plays its
// reward scene the next time she opens (main.ts asks rewardDue). The pieces are marked seen when the scene ends (it ends by itself after 3 s, or by Skip, Try it on, leaving the panel or a language change).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { S } from "./state";
import * as prefs from "./prefs";
import * as focus from "./focus";
import * as look from "./grow-look";
import { progress } from "./focus-util";
import { led } from "./led";
import { t } from "./i18n";
import { cleanWorn, earned, find, isWorn, NONE, nextPiece, opensKiln, pieceName, PIECES, rewardPiece, unseen, type Grow, type Piece } from "./grow-util";
import { render, type Ctx, type Phase, type View } from "./kiln-view";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const root = $("#kiln"), live = $("#kl-live"), body = $("#kl-body"), ttl = $("#kl-title"), right = $("#kl-tr"), tileN = $("#m-kiln-n");
const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

let g: Grow = { sessions: 0, welcome: false, worn: { ...NONE }, seen: [] };
let loaded = false, on = false, view: View = "kiln", sel = 0, pick: string | null = null, fresh = new Set<string>();
let reward: Piece | null = null, go = false, curMood = "", glowUntil = 0, dropHat = false, sq = false;
let pend: string[] = [], arming = false, hold = false, cov = false; // cov: a notice or a ring covers the panel (main.ts says so): the scene does not run and nothing counts as seen
let timers: number[] = [], tickId = 0, hooks = { layout: () => {}, open: () => {} };

export const active = () => on;
/** Mood for the top face while a reward scene or the quiet day shows (main.ts mood chain); "" lets the usual moods rule. */
export const mood = () => (!on ? "" : reward ? curMood : view === "kiln" && phase() === "quiet" ? "m-sleepy" : "");
/** A piece is waiting and Mimi was closed: main.ts opens the Kiln instead of the menu. */
export const rewardDue = (from: string) => opensKiln(from, g, loaded);

const quiet = () => { const f = focus.info(); return !!f && f.streak <= 0 && g.sessions > 0; };
const phase = (): Phase => (reward ? "reward" : focus.running() ? "fire" : !nextPiece(g.sessions) ? "all" : quiet() ? "quiet" : "idle");

function merge(s: Grow) {
  if (!s || !Number.isFinite(s.sessions)) return;
  g = { sessions: s.sessions, welcome: !!s.welcome, worn: cleanWorn(s.worn), seen: Array.isArray(s.seen) ? s.seen.filter((x) => typeof x === "string") : [] };
  loaded = true;
}

function tile() { tileN.textContent = t("grow.count", { n: earned(g.sessions).length, m: PIECES.length }); }

function setMood(m: string) { if (m !== curMood) { curMood = m; hooks.layout(); } }
function clearTimers() { for (const x of timers) clearTimeout(x); timers = []; arming = false; hold = false; } // hold too: a cleared start timer must never leave a paused scene
/** The scene is over: the pieces it showed are seen (Rust keeps them, so it is not played again). */
function markSeen() { if (!pend.length || cov || hold) return; // a scene that is still held (paused, not started) was not seen
  const ids = pend; pend = []; invoke<Grow>("grow_seen", { ids }).then(merge, () => {}); }
/** The reward scene: 3 s of CSS (kiln-reward.css) and the mood of her face (surprised, then happy). Skipped or reduced motion: the final frame. */
function scene() {
  clearTimers();
  if (!reward) { markSeen(); return setMood(""); }
  if (!go) { markSeen(); return setMood("m-happy"); }
  setMood("");
  timers.push(window.setTimeout(() => setMood("m-surprised"), 450), window.setTimeout(() => setMood("m-happy"), 1950), window.setTimeout(() => { if (cov) return; go = false; scene(); paint(); }, 3100)); // the end (a covered scene does not end: it plays again from its start when the panel is back): the final frame, and Again replaces Skip
}

function tick() {
  const led$ = body.querySelector<HTMLElement>("#kl-led"), f = focus.info();
  if (!led$ || !f?.end_at) return;
  const left = Math.max(0, Math.ceil((f.end_at - Date.now()) / 1000));
  led(led$, String(Math.floor(left / 60)).padStart(2, "0") + ":" + String(left % 60).padStart(2, "0"));
  body.querySelector<HTMLElement>(".bar2")?.style.setProperty("--p", progress(f.end_at, f.len_min, Date.now()).toFixed(3));
}

function paint() {
  if (!on) return;
  const f = focus.info();
  const ctx: Ctx = { g, phase: phase(), sel, pick, fresh, reward, go, startMin: focus.length(), streak: f?.streak ?? 0, stars: f?.stars_today ?? 0, hold };
  const out = render(view, ctx);
  const ae = document.activeElement as HTMLElement | null, keep = ae && root.contains(ae) ? ae.dataset.act : null;
  ttl.textContent = out.title;
  right.innerHTML = out.right;
  body.innerHTML = out.html;
  for (const el of root.querySelectorAll<HTMLElement>("[data-i]")) el.style.setProperty("--i", el.dataset.i!); // CSS variables, not style attributes: the CSP blocks those
  for (const el of root.querySelectorAll<HTMLElement>("[data-n]")) el.style.setProperty("--n", el.dataset.n!);
  for (const p of body.querySelectorAll(".kmm .face-wrap")) { look.paint(p, look.current(), dropHat); if (sq) p.classList.add("sq"); }
  dropHat = sq = false;
  if (Date.now() < glowUntil) { body.querySelector(".kiln")?.classList.add("glow"); body.querySelector(".pips")?.classList.add("fill"); } // a session without a piece: a short glow
  tick();
  if (keep) (root.querySelector<HTMLElement>(`[data-act="${keep}"]`) ?? (keep === "skip" ? root.querySelector<HTMLElement>('[data-act="again"]') : null))?.focus({ preventScroll: true }); // a key that was focused keeps the focus after the view is rebuilt
}

/** wait: ms before the scene starts (the island needs about 0.55 s to open; a scene that starts under it is half missed). */
function startReward(p: Piece, wait = 0) {
  if (arming) return;
  pend = unseen(g).map((x) => x.id);
  for (const id of pend) fresh.add(id); // "New" in Pieces for this visit
  prefs.setStr("kiln_n", String(g.sessions)); // the visit counts: no extra "no piece" glow afterwards
  view = "kiln";
  const run = () => {
    arming = false;
    if (!on || cov) return; // covered: shown() starts it when the panel is back
    reward = p; go = !reduced();
    live.textContent = t("grow.break") + " " + t("grow.newpiece") + ": " + pieceName(p.id);
    if (hold) { hold = false; body.querySelector(".ar")?.classList.remove("hold"); scene(); return; } // the scene is already built: it only starts
    scene(); paint();
  };
  if (!wait) return run();
  arming = true;
  // The first frame of the real WebView took 320 ms: the kiln, the pieces and their layers were built and painted at the very start. Build the scene now, paused at its first frame, while the island opens.
  if (!reduced()) { reward = p; go = true; hold = true; }
  timers.push(window.setTimeout(run, wait));
  paint();
}

function glow() { glowUntil = Date.now() + 1300; paint(); }

/** The panel is on screen now (main.ts calls it when the mode becomes "kiln", also after a notice that covered it). */
export function shown() {
  cov = false; hold = false;
  if (reward) { go = !!pend.length && !reduced(); scene(); paint(); return; } // covered before it was seen: it plays again from the start. Seen already: the final frame stays, Again still works
  const due = rewardPiece(g);
  if (due) return startReward(due, 550);
  const last = prefs.getStr("kiln_n");
  if (last !== "" && g.sessions > Number(last)) glow(); // sessions without a piece since the last visit
  prefs.setStr("kiln_n", String(g.sessions));
}

function enter() {
  on = true; cov = false; view = "kiln"; pick = null; reward = null; pend = []; fresh = new Set(); sel = Math.max(0, earned(g.sessions).length - 1);
  if (g.welcome && !rewardPiece(g)) { view = "pieces"; sel = -1; void invoke<Grow>("grow_welcome_done").then(merge, () => {}); } // the one-time "you already earned" line
  hooks.open();
  clearInterval(tickId);
  tickId = window.setInterval(tick, 1000);
  paint();
  void refresh();
}

/** main.ts: a notice or a ring now covers the panel. */
export function covered() { if (on) { cov = true; clearTimers(); } }

export function open() { if (!on) enter(); }

export function setActive(v: boolean) {
  if (on === v) return hooks.layout();
  if (v) { enter(); } else { if (reward) markSeen(); on = false; reward = null; hold = false; pend = []; fresh = new Set(); clearTimers(); clearInterval(tickId); curMood = ""; live.textContent = ""; }
  hooks.layout();
}

async function refresh() {
  const before = JSON.stringify(g);
  try { merge(await invoke<Grow>("grow_status")); } catch { /* no Rust (a test page): the empty look stays */ }
  look.apply(g.worn);
  tile();
  if (on && !reward && JSON.stringify(g) !== before) paint(); // never during the scene: a repaint would restart it
}

async function wear(id: string): Promise<boolean> {
  try {
    const hat = g.worn.hat;
    merge(await invoke<Grow>("grow_wear", { id }));
    look.apply(g.worn, g.worn.hat !== hat);
    return true;
  } catch { return false; }
}

async function tryOn(id: string) {
  const p = find(id);
  if (!p) return;
  reward = null; scene(); live.textContent = "";
  if (!isWorn(g.worn, p)) await wear(id);
  view = "mirror"; sq = true; dropHat = p.kind === "hat";
  paint();
}

async function wearTap(id: string) {
  const p = find(id);
  if (!p) return;
  if (p.at > g.sessions) { pick = id; return paint(); } // locked: the line says when it fires, nothing else
  pick = null;
  const hadHat = g.worn.hat;
  if (await wear(id)) { sq = true; dropHat = p.kind === "hat" && g.worn.hat === id; }
  paint();
  if (hadHat && !g.worn.hat) for (const f of body.querySelectorAll(".kmm .face-wrap")) look.ghostHat(f, hadHat); // the hat that was taken off lifts and fades
}

function act(a: string) {
  const [k, v] = a.split(":"), i = Number(v);
  if (k === "start") focus.start();
  else if (k === "stop") focus.halt();
  else if (k === "skip") { go = false; scene(); paint(); }
  else if (k === "again") { go = !reduced(); scene(); paint(); }
  else if (k === "tryon") void tryOn(v);
  else if (k === "wear") void wearTap(v);
  else if (k === "shelf" || k === "sel") { if (Number.isInteger(i) && i >= 0 && i < PIECES.length) { sel = i; if (k === "shelf") { view = "pieces"; reward = null; scene(); } paint(); } }
  else if (k === "toshelf") { view = "pieces"; if (sel < 0) sel = 0; paint(); }
}

/** The Kiln scene as HTML, for the warm-up (warmup.ts): it only needs to be drawn once, hidden, so the first real open has nothing new to compile. */
export const warmHtml = () => render("kiln", { g, phase: phase(), sel, pick: null, fresh: new Set(), reward: null, go: false, startMin: focus.length(), streak: 0, stars: 0 }).html;

export function init(h: typeof hooks) {
  hooks = h;
  $("#m-kiln").addEventListener("click", () => setActive(true));
  $("#kl-back").addEventListener("click", () => setActive(false)); // main.ts has already opened the menu (HOME_BACKS)
  root.addEventListener("click", (e) => { const b = (e.target as Element).closest<HTMLElement>("[data-act]"); if (b) act(b.dataset.act!); });
  void listen<Grow>("grow-update", ({ payload }) => {
    merge(payload);
    look.apply(g.worn);
    tile();
    if (!on) return;
    if (S.mode === "kiln" && !reward) { const due = rewardPiece(g); if (due) return startReward(due, 0); glow(); setTimeout(() => { if (S.mode === "kiln") prefs.setStr("kiln_n", String(g.sessions)); }, 1500); return; }
    if (!reward) paint();
  });
  window.addEventListener("mimi-focus", () => { if (on && !reward) paint(); });
  window.addEventListener("mimi-lang", () => { tile(); if (reward && go) { go = false; scene(); } paint(); }); // a language change in the middle of the scene: the final frame, not a restart
  tile();
  void refresh();
}
