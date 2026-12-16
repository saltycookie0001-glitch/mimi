import "@fontsource/nunito/600.css";
import "@fontsource/nunito/700.css";
import "@fontsource/nunito/800.css";
import "./styles.css";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import * as spotify from "./spotify";
import * as music from "./music";
import * as seek from "./seek";
import * as alarm from "./alarm";
import * as status from "./status";
import * as pet from "./pet";
import * as sleep from "./sleep";

type Media = { title: string; artist: string; app: string; playing: boolean; position: number; duration: number; art: string } | null;
import { SIZE, ICON, type Mode } from "./consts";
import * as spotmod from "./spotify-mode";
import * as spsetup from "./spotify-setup";
import * as settings from "./settings";
import * as update from "./update";
import * as voice from "./voice";
import * as convert from "./convert";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const anchor = $("#anchor"), mimi = $("#mimi"), face = $(".face"), faceWrap = $(".face-wrap");
const mini = $("#mini"), card = $("#card"), wave = $("#wave");
const mMusic = $("#m-music"), mSpot = $("#m-spot"); // main menu tiles
// Which element each mode shows, and its CSS display.
const PANELS: [Mode, HTMLElement, string][] = [
  ["mini", mini, "flex"], ["card", card, "block"], ["home", $("#home"), "block"],
  ["alarms", $("#alarms"), "block"], ["spotify", $("#spot"), "block"], ["spsetup", $("#sp-setup"), "block"], ["settings", $("#settings"), "block"], ["convert", $("#conv"), "block"], ["chew", $("#chew"), "flex"], ["notice", $("#notice"), "flex"], ["ring", $("#ring"), "flex"],
];

// ---- static DOM (icons are constants; media text only goes through textContent) ----
for (const b of document.querySelectorAll<HTMLButtonElement>(".btn[data-act]")) {
  const act = b.dataset.act!;
  b.innerHTML = act === "toggle" ? ICON.pause : ICON[act as "prev" | "next"];
  b.addEventListener("click", () => invoke("media_control", { action: act }));
}
const cover = $(".cover"), coverImg = document.createElement("img");
coverImg.alt = "";
cover.innerHTML = ICON.disc;
cover.append(coverImg);
const BARS = 38;
for (let i = 0; i < BARS; i++) {
  const bar = document.createElement("i");
  bar.style.height = Math.min(18, 4 + Math.round(Math.abs(Math.sin(i * 0.7) * 9 + Math.sin(i * 1.9) * 5))) + "px";
  wave.appendChild(bar);
}

// ---- state ----
let media: Media = null, mediaAt = 0;
let mode: Mode = "idle", hovered = false, asleep = false, near = false;
let idleTimer = 0, leaveTimer = 0;
// Opened by a click: Mimi stays small (lyrics, alarms) until the owner clicks it.
let open = false, showCard = false; // showCard: the owner picked Music in the menu
const win = getCurrentWindow();
let ignoring = true;
// A page reload can leave the window catching clicks; start from "clicks go through".
void win.setIgnoreCursorEvents(true);
// Tucked away: Mimi is only a thin line at the top edge until the owner pulls it down.
let tucked = localStorage.getItem("mimi.tucked") === "1";
let drag: { x: number; y: number; face: boolean } | null = null;
// The last cursor position, to test the hover again after Mimi changes size.
let lastCur: { x: number; y: number } | null = null;

function wantedMode(): Mode {
  const a = alarm.view();
  if (a === "ring") return "ring";
  if (alarm.panelOpen()) return "alarms"; // stays until the owner closes it
  if (a === "notice") return "notice";
  if (tucked) return "tucked";
  const cm = convert.mode();
  if (cm === "gulp" || (cm === "convert" && open)) return cm;
  if (cm === "chew" || cm === "ticket") return cm; // before the card: the ticket must fit in the window
  if (open && spsetup.active()) return "spsetup";
  if (open && settings.active()) return "settings";
  if (open && spotmod.active()) return "spotify";
  if (((open && showCard) || music.popping()) && media) return "card";
  if (open) return "home";
  if (media?.playing) return "mini";
  return asleep ? "sleep" : "idle";
}

function setMood(m: string) {
  mimi.classList.remove("m-happy", "m-surprised", "m-focused", "m-sleepy");
  if (m) mimi.classList.add(m);
}

function render() {
  const next = wantedMode();
  menuButtons();
  const s = SIZE[next];
  mimi.style.width = (next === "mini" && music.extraHeight() ? 310 : next === "tucked" && hovered ? 96 : s.w) + "px"; // wider for a lyric line
  mimi.style.height = (next === "tucked" && hovered ? 10 : next === "idle" && near ? 48 : next === "convert" ? convert.height() : next === "settings" ? settings.height() : next === "card" || next === "spotify" ? s.h + (next === "card" ? music.extraHeight() : 0) + spotify.extraHeight() : next === "alarms" ? alarm.panelHeight() : s.h) + "px";
  mimi.classList.toggle("card", next === "card" || next === "alarms" || next === "spotify" || next === "convert" || next === "home" || next === "spsetup" || next === "settings");
  mimi.classList.toggle("gulp", next === "gulp");
  mimi.classList.toggle("ringing", next === "ring");
  mimi.classList.toggle("tucked", next === "tucked");
  mimi.classList.toggle("near", next === "notice" && alarm.noticeStage() === "near");
  mimi.style.setProperty("--r", s.r + "px");
  const noticeAccent = alarm.noticeStage() === "near" ? "#FF8A3D" : alarm.noticeStage() === "go" ? "#7CE8C3" : s.accent;
  mimi.style.setProperty("--accent", ((next === "mini" || next === "card") && music.accent()) || (next === "notice" ? noticeAccent : s.accent));
  mimi.style.justifyContent = next === "idle" || next === "sleep" || next === "gulp" || next === "ticket" ? "center" : "flex-start";
  const go = next === "notice" && alarm.noticeStage() === "go";
  setMood(convert.mood(next) || (next === "ring" || (next === "notice" && !go) ? "m-surprised" : go ? "m-happy" : next === "alarms" ? "m-focused"
    : pet.petting() ? "m-happy" : next === "sleep" ? "m-sleepy" : media?.playing ? "m-happy" : ""));
  faceWrap.classList.toggle("bob", !!media?.playing);
  if (next !== mode) {
    for (const [m, el, display] of PANELS) {
      const on = m === next;
      el.classList.remove("show");
      el.style.display = on ? display : "none";
      if (on) setTimeout(() => el.classList.add("show"), 180);
    }
    if (!(mode === "idle" && next === "sleep") && !(mode === "sleep" && next === "idle") && next !== "tucked" && mode !== "tucked") {
      // Only the eyes bounce (owner's wish): the island and the open menu stay still.
      faceWrap.querySelector(".face")?.animate(
        [{ transform: "scale(1,1)" }, { transform: "scale(1.15,.75)" }, { transform: "scale(.94,1.12)" }, { transform: "scale(1,1)" }],
        { duration: 620, easing: "ease-out", composite: "add" },
      );
    }
    // Rust sends the cursor only when it moves: after a shrink, test the hover again,
    // or the window can keep catching clicks under a cursor that is now outside Mimi.
    setTimeout(checkHover, 650); // after the .55 s size transition in styles.css
    const cardChanged = (mode === "card") !== (next === "card");
    const leftSpot = mode === "spotify", leftSetup = mode === "spsetup" && next !== "spsetup", leftSettings = mode === "settings" && next !== "settings" && next !== "spsetup";
    mode = next;
    if (leftSpot) spotmod.setActive(false); // Mimi closed or showed something else
    if (leftSetup) spsetup.setActive(false);
    if (leftSettings) settings.setActive(false);
    // After `mode = next`: cardShown can call render() again through the layout callback.
    if (cardChanged) spotify.cardShown(next === "card");
  }
}

const fmt = (t: number) => `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, "0")}`;
function renderMedia() {
  if (!media) return;
  $("#c-title").textContent = media.title;
  $("#c-sub").textContent = media.artist || appName(media.app);
  // Only accept the data: URL the Rust side builds; it never comes from the network.
  const art = media.art.startsWith("data:image/") ? media.art : "";
  if (coverImg.getAttribute("src") !== art) art ? coverImg.setAttribute("src", art) : coverImg.removeAttribute("src");
  cover.classList.toggle("has-art", !!art);
  $('.btn[data-act="toggle"]').innerHTML = media.playing ? ICON.pause : ICON.play;
  tick();
}
/** Players report the position only now and then; this moves it forward between reports. */
function currentPos() {
  if (!media) return 0;
  return Math.min(media.duration || Infinity, media.position + (media.playing ? (performance.now() - mediaAt) / 1000 : 0));
}
function tick() {
  if (!media) return;
  const pos = seek.preview() ?? currentPos();
  $("#c-pos").textContent = fmt(pos);
  $("#c-dur").textContent = media.duration ? fmt(media.duration) : "--:--";
  const p = media.duration ? pos / media.duration : 0;
  wave.querySelectorAll("i").forEach((b, i) => b.classList.toggle("on", i / BARS < p));
}
setInterval(tick, 500);

function appName(id: string) {
  const s = id.toLowerCase();
  if (s.includes("spotify")) return "Spotify";
  if (s.includes("chrome") || s.includes("msedge") || s.includes("firefox") || s.includes("opera")) return "Browser";
  return id.replace(/\.exe$/i, "").split(/[!._]/)[0] || "Media";
}

// ---- eyes, hover, sleep ----
function look(x: number, y: number) {
  const r = face.getBoundingClientRect(), dx = x - (r.left + r.width / 2), dy = y - (r.top + r.height / 2);
  const d = Math.hypot(dx, dy), a = Math.atan2(dy, dx), m = Math.min(1, d / 220);
  face.style.transform = `translate(${(Math.cos(a) * m * 4).toFixed(1)}px,${(Math.sin(a) * m * 3).toFixed(1)}px)`;
  anchor.style.setProperty("--lean", Math.round(Math.max(-6, Math.min(6, dx / 60))) + "px"); // whole px: no blur
  return d;
}

function setHover(on: boolean) {
  if (on) {
    // Reset the id too: a stale id blocked every later close, and Mimi stayed open.
    clearTimeout(leaveTimer);
    leaveTimer = 0;
    if (!hovered) { hovered = true; render(); }
  } else if (hovered && !leaveTimer && !drag && !seek.dragging()) {
    // Leaving does not close an open Mimi: only the owner closes it (a click on an empty part, see closeMimi).
    leaveTimer = window.setTimeout(() => { leaveTimer = 0; hovered = false; render(); }, 450);
  }
  // Only take the mouse while the cursor is over Mimi; elsewhere clicks go to the desktop.
  if (ignoring === on && !((drag || seek.dragging()) && !on)) { ignoring = !on; win.setIgnoreCursorEvents(!on); }
}

function checkHover() {
  if (!lastCur) return;
  const { x, y } = lastCur, r = mimi.getBoundingClientRect();
  setHover(convert.mode() === "gulp" || (x >= r.left - 8 && x <= r.right + 8 && y >= -2 && y <= r.bottom + 8) || convert.overTicket(x, y)); // the ticket hangs below
}

function wake() {
  if (asleep) { asleep = false; render(); }
  clearTimeout(idleTimer);
  idleTimer = window.setTimeout(() => { asleep = true; render(); }, 6000);
}

listen<{ x: number; y: number }>("cursor", ({ payload: { x, y } }) => {
  wake();
  const d = look(x, y);
  lastCur = { x, y };
  checkHover();
  if (hovered && !tucked && mode !== "card" && mode !== "alarms" && mode !== "ring" && mode !== "spotify" && mode !== "spsetup" && mode !== "settings" && mode !== "convert") pet.stroke(x);
  const n = d < 170 && !tucked;
  if (n !== near) { near = n; render(); }
});

listen<Media>("media", ({ payload }) => {
  const wasPlaying = !!media?.playing;
  if (media?.title !== payload?.title || media?.duration !== payload?.duration) seek.cancel(); // never seek the new song to an old time
  media = payload; mediaAt = performance.now();
  spotify.setMedia(media);
  music.setMedia(media);
  music.showLine();
  renderMedia(); render();
  if (media?.playing && !wasPlaying) { setMood("m-surprised"); setTimeout(render, 700); }
});

(function blink() {
  setTimeout(() => {
    if (!asleep && !media?.playing) { face.classList.add("blink"); setTimeout(() => face.classList.remove("blink"), 130); }
    blink();
  }, 2500 + Math.random() * 3000);
})();

// ---- tuck away: press on Mimi and drag up to hide it as a line; pull the line down to bring it back ----
/** The owner closed Mimi: drop every open panel. */
function closeMimi() {
  open = false;
  showCard = false;
  spotmod.setActive(false);
  spsetup.setActive(false);
  settings.setActive(false);
  convert.leftPick();
  alarm.closePanel(false);
  render();
}

function setTucked(on: boolean) {
  tucked = on;
  open = false;
  showCard = false;
  localStorage.setItem("mimi.tucked", on ? "1" : "0");
  if (on) alarm.closePanel(false);
  render();
}
// The window only gets the mouse while the cursor is over Mimi, so any press here is on Mimi.
document.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || (e.target as Element).closest("button, input, label, #sp-list, #ticket, #notice, #al-wheels")) return;
  // Read the target now: pointer capture sends pointerup to <html>, not to the eyes.
  drag = { x: e.clientX, y: e.clientY, face: !!(e.target as Element).closest(".face-wrap") };
  document.documentElement.setPointerCapture(e.pointerId);
});
document.addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (e.buttons === 0) { drag = null; return; } // the release happened elsewhere (Alt-Tab, Win key)
  const dy = e.clientY - drag.y;
  // Tuck only when the drag reaches the screen's top edge: a hand drifting up during a click must not hide Mimi.
  if (!tucked && dy < -10 && e.clientY <= 4 && mode !== "ring") { drag = null; setTucked(true); }
  else if (tucked && dy > 12) { drag = null; setTucked(false); pet.pet(false); }
});
document.addEventListener("pointerup", (e) => {
  const click = drag && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 10;
  const onFace = !!drag?.face;
  drag = null;
  if (!click || tucked || mode === "ring") return;
  // A click on the small island opens it; on the open island, a click on the eyes pets Mimi
  // and a click on an empty part closes it. Mimi never closes by itself when the mouse leaves.
  // A click also keeps a new-song card open after its short pop.
  // Mimi opens on the main menu (home): the owner picks Music, Spotify, Convert or Alarm there.
  if (!open && (mode === "idle" || mode === "sleep" || mode === "mini" || mode === "card")) { open = true; showCard = mode === "card"; render(); } // the main menu; a popped song card stays
  else if (onFace) pet.pet();
  else if (open || alarm.panelOpen()) closeMimi(); // a click on an empty part of the open Mimi closes it
});
// Ctrl+Alt+M (registered in Rust) does the same as the drag gestures.
listen("hotkey-tuck", () => {
  drag = null;
  if (tucked) { setTucked(false); pet.pet(false); }
  else if (mode !== "ring") setTucked(true);
});
// A lost press must not keep the window catching clicks at the top of the screen.
document.addEventListener("pointercancel", () => (drag = null));
document.addEventListener("lostpointercapture", () => (drag = null));
window.addEventListener("blur", () => (drag = null));

spotify.init(render);
spotmod.init(render);
convert.init({
  layout: render,
  canEat: () => !tucked && mode !== "ring" && mode !== "alarms" && mode !== "notice",
  open: () => { open = true; },
});
// Main menu: Music shows the song card (only while something plays).
mMusic.addEventListener("click", () => { showCard = true; render(); });
// Spotify: the player when connected, else the setup panel (each user makes their own free Spotify app).
mSpot.addEventListener("click", () => { open = true; if (spotify.connected()) spotmod.setActive(true); else spsetup.setActive(true); render(); });
update.init();
// Opening Settings (also from the tray) brings a tucked Mimi back, or the panel would stay hidden.
settings.init({ layout: render, open: () => { if (tucked) setTucked(false); open = true; } });
$("#home-set").addEventListener("click", () => settings.setActive(true));
voice.init(mimi);
spsetup.init({ layout: render, open: () => { open = true; }, done: () => { if (!settings.active()) spotmod.setActive(true); render(); } }); // from Settings: Back goes home
function menuButtons() {
  mMusic.style.display = media ? "" : "none";
  mSpot.querySelector("small")!.textContent = spotify.connected() ? "your player" : "connect";
}
for (const b of document.querySelectorAll(".spot-open")) b.addEventListener("click", () => { spotmod.setActive(!spotmod.active()); open = true; render(); });
music.init(render, currentPos);
seek.init(wave, {
  duration: () => media?.duration ?? 0, redraw: tick, released: checkHover,
  pressed: () => { if (!open) { open = true; render(); } }, // a press also keeps a new-song card open
  moved: (s) => { if (media) { media.position = s; mediaAt = performance.now(); music.showLine(); } },
});
alarm.init(render);
status.init(render, () => tucked);
pet.init(render);
sleep.init();
render();
wake();
