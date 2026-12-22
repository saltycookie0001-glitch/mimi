import "@fontsource/nunito/600.css";
import "@fontsource/nunito/700.css";
import "@fontsource/nunito/800.css";
import "./styles.css";
import "./styles/shelf.css";
import "./styles/meeting.css";
import "./styles/break.css";
import "./styles/tour.css";
import "./styles/weather.css";
import "./styles/ask.css";
import "./styles/moods.css";
import "./styles/yawn.css";
import "./styles/eyes.css";
import "./styles/fx.css";
import "./styles/focus.css";
import "./styles/seasons.css";
import "./styles/home.css";
import "./styles/squash.css";
import "./styles/volume.css";
import "./styles/gcal.css";
import "./styles/callink.css";
import "./styles/sysmon.css";
import "./styles/beam.css";
import "./styles/alarm-list.css";
import "./styles/alarm-edit.css";
import "./styles/alarm-ring.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as spotify from "./spotify";
import * as music from "./music";
import * as seek from "./seek";
import * as alarm from "./alarm";
import * as status from "./status";
import * as pet from "./pet";
import * as sleep from "./sleep";
import { $, S, setClickThrough, type Media } from "./state";
import * as gesture from "./gesture";
import * as press from "./press";
import { trace } from "./trace";
import { renderMedia, currentPos, tick, wave } from "./mediacard";
import { SIZE, type Mode } from "./consts";
import { shouldWobble } from "./wobble-util";
import * as spotmod from "./spotify-mode";
import * as spsetup from "./spotify-setup";
import * as gcal from "./gcal";
import * as settings from "./settings";
import * as sysmon from "./sysmon";
import * as update from "./update";
import * as homefit from "./home-fit";
import * as i18n from "./i18n/boot";
import { t } from "./i18n";
import * as voice from "./voice";
import * as convert from "./convert";
import * as shelf from "./shelf";
import * as tell from "./tell";
import * as breaktime from "./breaktime";
import * as tour from "./tour";
import * as whatsnew from "./whatsnew";
import * as weather from "./weather";
import * as picker from "./picker";
import * as ask from "./ask";
import * as pcmood from "./pcmood";
import * as daily from "./daily";
import * as sounds from "./sounds";
import * as yawn from "./yawn";
import * as eyecolor from "./eyecolor";
import * as fx from "./fx";
import * as glance from "./glance";
import * as focus from "./focus";
import * as focusSettings from "./focus-settings";
import * as seasons from "./seasons";
import * as seasonsSettings from "./seasons-settings";
import * as askSettings from "./ask-settings";
import * as weatherSettings from "./weather-settings";

const mimi = $("#mimi"), face = $(".face"), faceWrap = $(".face-wrap");
const mini = $("#mini"), card = $("#card");
const mMusic = $("#m-music"), mSpot = $("#m-spot"); // main menu tiles
// Which element each mode shows, and its CSS display.
const PANELS: [Mode, HTMLElement, string][] = [
  ["mini", mini, "flex"], ["card", card, "block"], ["home", $("#home"), "block"],
  ["alarms", $("#alarms"), "block"], ["spotify", $("#spot"), "block"], ["spsetup", $("#sp-setup"), "block"], ["settings", $("#settings"), "block"], ["convert", $("#conv"), "block"], ["chew", $("#chew"), "flex"], ["notice", $("#notice"), "flex"], ["ring", $("#ring"), "flex"], ["shelf", $("#shelf"), "block"], ["tour", $("#tour"), "flex"], ["ask", $("#ask"), "block"], ["gcal", $("#gcal"), "block"], ["sysmon", $("#sysmon"), "block"],
];

// ---- state (shared object in state.ts) ----
let idleTimer = 0, leaveTimer = 0;
let tiles = 5; // visible tiles on the main menu: 5 or more need a wider island
// A page reload can leave the window catching clicks; start from "clicks go through".
void setClickThrough(true);

function wantedMode(): Mode {
  const a = alarm.view();
  if (a === "ring") return "ring";
  if (alarm.panelOpen()) return "alarms"; // stays until the owner closes it
  if (a === "notice") return "notice";
  if (S.tucked) return "tucked";
  if (tour.active()) return "tour"; // the first-start tips (a ring, the alarm panel and notices come first)
  const cm = convert.mode();
  if (cm === "gulp" || (cm === "convert" && S.open)) return cm;
  if (cm === "chew" || cm === "ticket") return cm; // before the card: the ticket must fit in the window
  if (S.open && spsetup.active()) return "spsetup";
  if (S.open && gcal.active()) return "gcal";
  if (S.open && settings.active()) return "settings";
  if (S.open && ask.active()) return "ask";
  if (S.open && sysmon.active()) return "sysmon";
  if ((S.open && shelf.active()) || (shelf.popping() && !S.open)) return "shelf"; // a snip pops it open for a few seconds
  if (S.open && spotmod.active()) return "spotify";
  if (((S.open && S.showCard) || music.popping()) && S.media) return "card";
  if (S.open) return "home";
  if (S.media?.playing) return "mini";
  return S.asleep ? "sleep" : "idle";
}

function setMood(m: string) {
  mimi.classList.remove("m-happy", "m-surprised", "m-focused", "m-sleepy", "m-slowblink", "m-strained", "m-tired", "m-yawn");
  if (m) mimi.classList.add(m);
}

function render() {
  const next = wantedMode();
  menuButtons();
  homefit.fit();
  const s = SIZE[next];
  mimi.style.width = (next === "home" && tiles > 4 ? 470 : next === "mini" && music.extraHeight() ? 310 : next === "tucked" && S.hovered ? 96 : s.w) + "px"; // wider for a lyric line
  mimi.style.height = (next === "tucked" && S.hovered ? 10 : next === "home" && tiles > 5 ? s.h + 68 : next === "convert" ? convert.height() : next === "settings" ? settings.height() : next === "shelf" ? shelf.height() : next === "ask" ? ask.height() : next === "gcal" ? gcal.height() : next === "card" || next === "spotify" ? s.h + (next === "card" ? music.extraHeight() : 0) + spotify.extraHeight() : next === "alarms" ? alarm.panelHeight() : s.h) + "px";
  mimi.classList.toggle("card", next === "card" || next === "alarms" || next === "ring" || next === "spotify" || next === "convert" || next === "home" || next === "spsetup" || next === "settings" || next === "shelf" || next === "tour" || next === "ask" || next === "gcal" || next === "sysmon");
  mimi.classList.toggle("gulp", next === "gulp");
  mimi.classList.toggle("ringing", next === "ring");
  mimi.classList.toggle("tucked", next === "tucked");
  mimi.classList.toggle("near", next === "notice" && alarm.noticeStage() === "near");
  mimi.style.setProperty("--r", s.r + "px");
  const noticeAccent = alarm.noticeStage() === "near" ? "#FF8A3D" : alarm.noticeStage() === "go" ? "#7CE8C3" : s.accent;
  mimi.style.setProperty("--accent", ((next === "mini" || next === "card") && music.accent()) || (next === "notice" ? noticeAccent : s.accent));
  mimi.style.justifyContent = next === "idle" || next === "sleep" || next === "gulp" || next === "ticket" ? "center" : "flex-start";
  const go = next === "notice" && alarm.noticeStage() === "go";
  const pcm = pcmood.mood(next, !!S.media?.playing); // also sets the hover text
  setMood(yawn.mood() || convert.mood(next) || (next === "ask" ? (ask.waitingNow() ? "m-focused" : "m-happy") : "") || (breaktime.active() && next === "notice" ? "m-slowblink" : next === "shelf" || next === "tour" ? "m-happy" : next === "ring" || (next === "notice" && !go) ? "m-surprised" : go ? "m-happy" : next === "alarms" ? "m-focused"
    : pet.petting() ? "m-happy" : next === "sleep" ? (pcm || "m-sleepy") : focus.running() ? "m-focused" : S.media?.playing ? "m-happy" : pcm));
  faceWrap.classList.toggle("bob", !!S.media?.playing);
  fx.update(); // rain, snow and confetti start or stop with the island state
  if (next !== S.mode) {
    if ((S.mode !== "idle" && S.mode !== "sleep") || (next !== "idle" && next !== "sleep")) trace("mode", `${S.mode}->${next}`); // idle <-> sleep every few seconds would fill the log
    for (const [m, el, display] of PANELS) {
      const on = m === next;
      el.classList.remove("show");
      el.style.display = on ? display : "none";
      if (on) setTimeout(() => el.classList.add("show"), 180);
    }
    if (shouldWobble(S.mode, next) && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      // Only the eyes bounce, and only for small changes: no wobble when the island opens to a panel or closes from one.
      faceWrap.querySelector(".face")?.animate(
        [{ transform: "scale(1,1)" }, { transform: "scale(1.15,.75)" }, { transform: "scale(.94,1.12)" }, { transform: "scale(1,1)" }],
        { duration: 620, easing: "ease-out", composite: "add" },
      );
    }
    // Rust sends the cursor only when it moves: after a shrink, test the hover again,
    // or the window can keep catching clicks under a cursor that is now outside Mimi.
    setTimeout(checkHover, 650); // after the .55 s size transition in styles.css
    const cardChanged = (S.mode === "card") !== (next === "card");
    const leftSpot = S.mode === "spotify", leftSetup = S.mode === "spsetup" && next !== "spsetup", leftSettings = S.mode === "settings" && next !== "settings" && next !== "spsetup" && next !== "gcal", leftGcal = S.mode === "gcal" && next !== "gcal", leftShelf = S.mode === "shelf" && next !== "shelf", leftAsk = S.mode === "ask" && next !== "ask", leftSysmon = S.mode === "sysmon" && next !== "sysmon";
    S.mode = next;
    if (leftSpot) spotmod.setActive(false); // Mimi closed or showed something else
    if (leftSetup) spsetup.setActive(false);
    if (leftSettings) settings.setActive(false);
    if (leftShelf) shelf.setActive(false);
    if (leftAsk) ask.setActive(false);
    if (leftSysmon) sysmon.setActive(false);
    if (leftGcal) gcal.setActive(false);
    // After `mode = next`: cardShown can call render() again through the layout callback.
    if (cardChanged) spotify.cardShown(next === "card");
  }
}

// ---- eyes, hover, sleep ----
function look(x: number, y: number) {
  const r = face.getBoundingClientRect(), dx = x - (r.left + r.width / 2), dy = y - (r.top + r.height / 2);
  const d = Math.hypot(dx, dy), a = Math.atan2(dy, dx), m = Math.min(1, d / 220);
  face.style.transform = `translate(${(Math.cos(a) * m * 4).toFixed(1)}px,${(Math.sin(a) * m * 3).toFixed(1)}px)`;
}

function setHover(on: boolean) {
  const holding = press.held() || !!S.drag || seek.dragging(); // a button is down on Mimi
  if (on) {
    // Reset the id too: a stale id blocked every later close, and Mimi stayed open.
    clearTimeout(leaveTimer);
    leaveTimer = 0;
    if (!S.hovered) { S.hovered = true; trace("hover", "on"); render(); }
  } else if (S.hovered && !leaveTimer && !holding) {
    // Leaving does not close an open Mimi: only the owner closes it (a click on an empty part, see closeMimi).
    leaveTimer = window.setTimeout(() => { leaveTimer = 0; S.hovered = false; trace("hover", "off"); render(); }, 450);
  }
  // A "cursor is outside" signal in the middle of a press is stale or wrong for this press: keep the window as it is.
  // The release calls checkHover again (gesture.ts).
  if (holding) return;
  // Only take the mouse while the cursor is over Mimi; elsewhere clicks go to the desktop.
  if (S.ignoring === on) { void setClickThrough(!on); trace("ignore", String(!on)); }
}

function checkHover() {
  if (!S.lastCur) return;
  const { x, y } = S.lastCur, r = mimi.getBoundingClientRect();
  setHover(convert.mode() === "gulp" || picker.busy() || (x >= r.left - 8 && x <= r.right + 8 && y >= -2 && y <= r.bottom + 8) || convert.overTicket(x, y)); // the ticket hangs below
}

function wake() {
  if (S.asleep) { S.asleep = false; render(); }
  clearTimeout(idleTimer);
  idleTimer = window.setTimeout(() => { S.asleep = true; render(); }, 6000);
}

listen<{ x: number; y: number }>("cursor", ({ payload: { x, y } }) => {
  wake();
  if (!glance.active()) look(x, y); // the eyes first look at a window that just opened
  S.lastCur = { x, y };
  checkHover();
  if (S.hovered && !S.tucked && S.mode !== "card" && S.mode !== "alarms" && S.mode !== "ring" && S.mode !== "spotify" && S.mode !== "spsetup" && S.mode !== "settings" && S.mode !== "convert" && S.mode !== "shelf" && S.mode !== "tour" && S.mode !== "ask" && S.mode !== "gcal" && S.mode !== "sysmon") pet.stroke(x);
});

let gotMedia = false;
const onMedia = (payload: Media | null) => {
  gotMedia = true;
  const wasPlaying = !!S.media?.playing;
  if (S.media?.title !== payload?.title || S.media?.duration !== payload?.duration) seek.cancel(); // never seek the new song to an old time
  S.media = payload; S.mediaAt = performance.now();
  spotify.setMedia(S.media);
  music.setMedia(S.media);
  music.showLine();
  renderMedia(); render();
  if (!!S.media?.playing !== wasPlaying) daily.refresh();
  if (S.media?.playing && !wasPlaying) { setMood("m-surprised"); setTimeout(render, 700); }
};
listen<Media>("media", ({ payload }) => onMedia(payload));
// Events sent before a WebView reload are lost: ask for the latest state once (a newer event wins).
invoke<Media | null>("media_now").then((m) => { if (m && !gotMedia) onMedia(m); }).catch(() => {});

(function blink() {
  setTimeout(() => {
    if (!S.asleep && !S.media?.playing) { face.classList.add("blink"); setTimeout(() => face.classList.remove("blink"), 130); }
    blink();
  }, 2500 + Math.random() * 3000);
})();

gesture.init(render, checkHover);
spotify.init(render);
spotmod.init(render);
convert.init({
  layout: render,
  canEat: () => !S.tucked && !shelf.dragging() && !shelf.active() && S.mode !== "ring" && S.mode !== "alarms" && S.mode !== "notice",
  open: () => { S.open = true; },
});
// Main menu: Music shows the song card (only while something plays).
mMusic.addEventListener("click", () => { if (S.media) S.showCard = true; else daily.showToday(); render(); }); // nothing plays: say today's music time instead
// Spotify: the player when connected, else the setup panel (each user makes their own free Spotify app).
mSpot.addEventListener("click", () => { S.open = true; if (spotify.connected()) spotmod.setActive(true); else spsetup.setActive(true); render(); });
i18n.init(); // the static words first; everything below reads t()
window.addEventListener("mimi-lang", () => { homefit.remeasure(); render(); });
update.init();
// Opening Settings (also from the tray) brings a tucked Mimi back, or the panel would stay hidden.
settings.init({ layout: render, open: () => { if (S.tucked) gesture.setTucked(false, "panel"); S.open = true; } });
$("#home-set").addEventListener("click", () => settings.setActive(true));
shelf.init({ layout: render, open: () => { if (S.tucked) gesture.setTucked(false, "panel"); S.open = true; }, checkHover, hovered: () => S.hovered, close: gesture.closeMimi, mode: () => S.mode });
$("#m-shelf").addEventListener("click", () => shelf.setActive(true));
voice.init(mimi);
spsetup.init({ layout: render, open: () => { S.open = true; }, done: () => { if (!settings.active()) spotmod.setActive(true); render(); } }); // from Settings: Back goes home
function menuButtons() {
  mMusic.style.display = S.media || daily.tile() ? "" : "none";
  $("#m-music-sub").textContent = S.media ? t("home.now_playing") : daily.tile();
  tiles = [...document.querySelectorAll<HTMLElement>(".menu .mtile")].filter((t) => !t.hidden && t.style.display !== "none").length;
  document.querySelector(".menu")!.classList.toggle("two", tiles > 5); // 6 or more tiles: two rows (sysmon.css)
  mSpot.querySelector("small")!.textContent = spotify.connected() ? t("home.your_player") : t("home.connect");
}
for (const b of document.querySelectorAll(".spot-open")) b.addEventListener("click", () => { spotmod.setActive(!spotmod.active()); S.open = true; render(); });
music.init(render, currentPos);
seek.init(wave, {
  duration: () => S.media?.duration ?? 0, redraw: tick, released: checkHover,
  pressed: () => { if (!S.open) { S.open = true; render(); } }, // a press also keeps a new-song card open
  moved: (s) => { if (S.media) { S.media.position = s; S.mediaAt = performance.now(); music.showLine(); } },
});
alarm.init(render);
tell.init(() => S.tucked || ask.active() || settings.active()); // a weak notice must not replace an answer or a half-typed key
breaktime.init({ layout: render, tucked: () => S.tucked });
tour.init({ layout: render, tucked: () => S.tucked, before: () => settings.setActive(false) });
whatsnew.init();
weather.init(render);
picker.init({ checkHover, close: gesture.closeMimi });
ask.init({ layout: render, open: () => { S.open = true; } });
sysmon.init({ layout: render, open: () => { S.open = true; } });
pcmood.init(render);
daily.init(render);
sounds.init(() => !!S.media?.playing);
yawn.init({ layout: render, calm: () => !S.tucked && (S.mode === "idle" || S.mode === "sleep" || S.mode === "mini") });
eyecolor.init();
fx.init();
glance.init({ look, cursor: () => S.lastCur, calm: () => !S.tucked && !S.hovered && (S.mode === "idle" || S.mode === "sleep" || S.mode === "mini") });
focus.init(render);
focusSettings.init();
seasons.init();
seasonsSettings.init();
askSettings.init({ layout: render });
gcal.init({ layout: render, open: () => { if (S.tucked) gesture.setTucked(false, "panel"); S.open = true; } });
weatherSettings.init({ layout: render });
status.init(render, () => S.tucked);
pet.init(render);
sleep.init();
render();
wake();
trace("start", "tuck is not restored");
