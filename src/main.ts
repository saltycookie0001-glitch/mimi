import "./styles/tokens.css";
import "./styles/panels.css";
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
import "./styles/settings.css";
import "./styles/spot.css";
import "./styles/music.css";
import "./styles/strip.css";
import "./styles/update.css";
import "./styles/eyejobs.css";
import "./styles/squash.css";
import "./styles/volume.css";
import "./styles/gcal.css";
import "./styles/callink.css";
import "./styles/sysmon.css";
import "./styles/beam.css";
import "./styles/alarm-list.css";
import "./styles/alarm-edit.css";
import "./styles/alarm-ring.css";
import "./styles/look.css";
import "./styles/kiln.css";
import "./styles/kiln-reward.css";
import "./styles/today.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as spotify from "./spotify";
import * as music from "./music";
import * as seek from "./seek";
import * as alarm from "./alarm";
import * as strip from "./strip";
import * as eyes from "./eyes";
import { snapAccent } from "./eyes-util";
import * as status from "./status";
import * as pet from "./pet";
import * as sleep from "./sleep";
import { $, S, setClickThrough, type Media } from "./state";
import * as gesture from "./gesture";
import * as press from "./press";
import { renderMedia, currentPos, tick, wave } from "./mediacard";
import { SIZE, type Mode } from "./consts";
import { shouldWobble } from "./wobble-util";
import * as spotmod from "./spotify-mode";
import * as spsetup from "./spotify-setup";
import { tileTarget } from "./spotify-choice";
import * as gcal from "./gcal";
import * as settings from "./settings";
import * as sysmon from "./sysmon";
import * as kiln from "./kiln";
import * as today from "./today";
import * as warmup from "./warmup";
import { createShow } from "./panel-show";
import * as update from "./update";
import * as homefit from "./home-fit";
import * as i18n from "./i18n/boot";
import * as voice from "./voice";
import * as convert from "./convert";
import * as shelf from "./shelf";
import * as tell from "./tell";
import * as breaktime from "./breaktime";
import * as tour from "./tour";
import * as whatsnew from "./whatsnew";
import * as updateFlow from "./update-flow";
import * as weather from "./weather";
import * as picker from "./picker";
import * as ask from "./ask";
import { askCloses } from "./ask-util";
import * as pcmood from "./pcmood";
import * as daily from "./daily";
import * as sounds from "./sounds";
import { wantedMode, sizeOf } from "./layout";
import * as menu from "./menu";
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
import { pressMenuKey, pressMusicTile } from "./menu-rule";
import { HOME_BACKS } from "./back-rule";
import { coversForNote, coversToClose } from "./cover-rule";
import * as prefsExport from "./prefs-export";

const mimi = $("#mimi"), face = $(".face"), faceWrap = $(".face-wrap");
const mini = $("#mini"), card = $("#card");
const mMusic = $("#m-music"), mSpot = $("#m-spot"); // main menu tiles
// Which element each mode shows, and its CSS display.
const PANELS: [Mode, HTMLElement, string][] = [
  ["mini", mini, "flex"], ["card", card, "block"], ["home", $("#home"), "block"],
  ["alarms", $("#alarms"), "block"], ["update", $("#upd"), "flex"], ["spotify", $("#spot"), "block"], ["spsetup", $("#sp-setup"), "block"], ["settings", $("#settings"), "block"], ["convert", $("#conv"), "block"], ["chew", $("#chew"), "flex"], ["notice", $("#notice"), "flex"], ["ring", $("#ring"), "flex"], ["shelf", $("#shelf"), "block"], ["tour", $("#tour"), "flex"], ["ask", $("#ask"), "block"], ["gcal", $("#gcal"), "block"], ["sysmon", $("#sysmon"), "block"], ["kiln", $("#kiln"), "flex"], ["today", $("#today"), "flex"],
];

const panelShow = createShow({ raf: (f) => requestAnimationFrame(f), caf: (n) => cancelAnimationFrame(n), set: (f, ms) => window.setTimeout(f, ms), clr: (n) => clearTimeout(n) });
// ---- state (shared object in state.ts) ----
let idleTimer = 0, leaveTimer = 0;
let menuRows = 2; // tile rows on the main menu: sets the island height (layout.ts, tiles-util.ts)
// A page reload can leave the window catching clicks; start from "clicks go through".
void setClickThrough(true);

function setMood(m: string) {
  mimi.classList.remove("m-happy", "m-surprised", "m-focused", "m-sleepy", "m-slowblink", "m-strained", "m-tired", "m-yawn", "m-worried");
  if (m) mimi.classList.add(m);
}

function render() {
  let next = wantedMode();
  if (next === "home" && kiln.rewardDue(S.mode)) { kiln.open(); next = wantedMode(); } // a piece was earned while Mimi was closed: she opens on the Kiln
  menuRows = menu.refresh();
  homefit.fit();
  const s = SIZE[next], size = sizeOf(next, menuRows);
  // a side that shrinks must not overshoot: the spring would cut the face (105 x 21 px at the bottom of the swing)
  mimi.style.setProperty("--ew", size.w < parseFloat(mimi.style.width) ? "var(--settle)" : "var(--spring)");
  mimi.style.setProperty("--eh", size.h < parseFloat(mimi.style.height) ? "var(--settle)" : "var(--spring)");
  mimi.style.width = size.w + "px";
  mimi.style.height = size.h + "px";
  mimi.classList.toggle("card", next === "card" || next === "alarms" || next === "ring" || next === "spotify" || next === "convert" || next === "home" || next === "spsetup" || next === "settings" || next === "shelf" || next === "tour" || next === "ask" || next === "gcal" || next === "sysmon" || next === "update" || next === "kiln" || next === "today");
  mimi.dataset.mode = next; // CSS hooks for one panel (music.css, strip.css)
  mimi.classList.toggle("hov", S.hovered); // hover keys on the strip
  if (next === "mini") strip.paint(S.mode === "mini");
  mimi.classList.toggle("gulp", next === "gulp");
  mimi.classList.toggle("ringing", next === "ring");
  mimi.classList.toggle("tucked", next === "tucked");
  mimi.classList.toggle("near", next === "notice" && alarm.noticeStage() === "near");
  mimi.style.setProperty("--r", s.r + "px");
  const noticeAccent = alarm.noticeStage() === "near" ? "#FF8A65" : s.accent;
  mimi.style.setProperty("--accent", (next === "mini" ? strip.accent() : next === "card" ? snapAccent(music.accent()) : null) || (next === "notice" ? noticeAccent : s.accent));
  mimi.style.justifyContent = next === "idle" || next === "sleep" || next === "gulp" || next === "ticket" ? "center" : "flex-start";
  const go = next === "notice" && alarm.noticeStage() === "go";
  const pcm = pcmood.mood(next, !!S.media?.playing); // also sets the hover text
  setMood(yawn.mood() || ((next === "update" || (next === "mini" && strip.kind() === "update")) ? updateFlow.mood() : "") || convert.mood(next) || (next === "kiln" ? kiln.mood() : "") || (next === "today" ? today.mood() : "") || (next === "ask" ? (ask.waitingNow() ? "m-focused" : "m-happy") : "") || (breaktime.active() && next === "notice" ? "m-slowblink" : next === "shelf" || next === "tour" ? "m-happy" : next === "ring" || (next === "notice" && !go) ? "m-surprised" : go ? "m-happy" : next === "alarms" || (next === "mini" && strip.kind() === "alarm") ? ""
    : pet.petting() ? "m-happy" : next === "sleep" ? (pcm || "m-sleepy") : next === "card" && !S.media ? "m-sleepy" : focus.running() ? "" : S.media?.playing ? "m-happy" : pcm));
  faceWrap.classList.toggle("bob", !!S.media?.playing);
  eyes.update(next); // the eye job (meters, volume, ring) overrides the mood shapes while it is active
  fx.update(); // rain, snow and confetti start or stop with the island state
  if (next !== S.mode) {
    if ((next === "card" || next === "mini") && S.media?.playing) refreshPosition(); // the stored position can be old
    panelShow.cancel(); // a fast A-B-A switch: the old fade-in must not show a panel that is hidden now
    for (const [m, el, display] of PANELS) {
      const on = m === next;
      el.classList.remove("show");
      el.style.display = on ? display : "none";
      // a quick cross: the old panel is gone at once; the new one fades in after the first style pass; the ringing alarm shows at once (panel-show.ts)
      if (on) panelShow.show(el, m === "ring");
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
    const leftSpot = S.mode === "spotify", leftSetup = S.mode === "spsetup" && next !== "spsetup", leftSettings = S.mode === "settings" && next !== "settings" && next !== "spsetup" && next !== "gcal", leftGcal = S.mode === "gcal" && next !== "gcal", leftShelf = S.mode === "shelf" && next !== "shelf", leftAsk = askCloses(S.mode, next, ask.active()), resumeAsk = next === "ask" && (S.mode === "ring" || S.mode === "notice"), leftSysmon = S.mode === "sysmon" && next !== "sysmon", leftKiln = kiln.active() && next !== "kiln" && next !== "notice" && next !== "ring", leftToday = today.active() && next !== "today" && next !== "notice" && next !== "ring"; // a notice or a ring only covers the Kiln
    S.mode = next;
    if (leftSpot) spotmod.setActive(false); // Mimi closed or showed something else
    if (leftSetup) spsetup.setActive(false);
    if (S.open && next !== "spsetup") spsetup.cancelBg(); // the owner went to another section: the background wait is over
    if (leftSettings) settings.setActive(false);
    if (leftShelf) shelf.setActive(false);
    if (leftAsk) ask.setActive(false);
    if (resumeAsk) ask.resume();
    if (leftSysmon) sysmon.setActive(false);
    if (leftKiln) kiln.setActive(false);
    if (leftToday) today.setActive(false);
    if (next === "today") today.shown();
    if (kiln.active() && (next === "notice" || next === "ring")) kiln.covered();
    if (next === "kiln") kiln.shown(); // after a notice too: the reward scene plays from its start
    if (leftGcal) gcal.setActive(false);
    // After `mode = next`: cardShown can call render() again through the layout callback.
    if (cardChanged) { spotify.cardShown(next === "card"); music.cardShown(next === "card"); }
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
    if (!S.hovered) { S.hovered = true; render(); }
  } else if (S.hovered && !leaveTimer && !holding) {
    // Leaving does not close an open Mimi: only the owner closes it (a click on an empty part, see closeMimi).
    leaveTimer = window.setTimeout(() => { leaveTimer = 0; S.hovered = false; render(); }, 450);
  }
  // A "cursor is outside" signal in the middle of a press is stale or wrong for this press: keep the window as it is.
  // The release calls checkHover again (gesture.ts).
  if (holding) return;
  // Only take the mouse while the cursor is over Mimi; elsewhere clicks go to the desktop.
  if (S.ignoring === on) { void setClickThrough(!on); }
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
  if (!glance.active() && !eyes.glancingAtKey()) look(x, y); // the eyes first look at a window that just opened
  S.lastCur = { x, y };
  checkHover();
  if (S.hovered && !S.tucked && S.mode !== "card" && S.mode !== "alarms" && S.mode !== "ring" && S.mode !== "spotify" && S.mode !== "spsetup" && S.mode !== "settings" && S.mode !== "convert" && S.mode !== "shelf" && S.mode !== "tour" && S.mode !== "ask" && S.mode !== "gcal" && S.mode !== "sysmon" && S.mode !== "kiln" && S.mode !== "today" && S.mode !== "update") pet.stroke(x);
});

let posAsk = 0, posBusy = false, posAt = -1e9;
/** Players write the position only on play, pause and seek: ask Rust for the real one (media.rs, media_position). The newest answer for the same song wins. */
function refreshPosition(force = false) {
  const m = S.media;
  if (!m || (!force && (posBusy || performance.now() - posAt < 1000))) return; // one call at a time, at most one a second; a new media event (rare) always asks: its position can be old
  const ask = ++posAsk;
  posBusy = true; posAt = performance.now();
  music.holdRow(true); // the lyric row stays until the real position is here
  invoke<number | null>("media_position").then((p) => {
    if (ask !== posAsk || S.media !== m || p == null) return;
    m.position = p; S.mediaAt = performance.now(); music.showLine();
  }).catch(() => {}).finally(() => { posBusy = false; if (ask === posAsk) music.holdRow(false); });
}
let gotMedia = false;
const onMedia = (payload: Media | null) => {
  gotMedia = true;
  const wasPlaying = !!S.media?.playing;
  if (payload?.playing && S.media && S.media.title !== payload.title) eyes.blink(180); // a new song: one blink
  if (S.media?.title !== payload?.title || S.media?.duration !== payload?.duration) seek.cancel(); // never seek the new song to an old time
  S.media = payload; S.mediaAt = performance.now();
  if (payload?.playing) refreshPosition(true);
  spotify.setMedia(S.media);
  spsetup.mediaChanged(S.media); // waiting for a playing session after "Open in browser"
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
  open: () => { S.open = true; updateFlow.yieldPanel(); }, // a dropped file: the update panel closes (the download goes on)
});
// Main menu: Music shows the song card (only while something plays).
mMusic.addEventListener("click", () => { if (S.media) pressMusicTile(S); else daily.showToday(); render(); });
// The back key on the music card (to the menu): Home opens and stays while the music keeps playing (menu-rule.ts).
$("#sp-back").addEventListener("click", () => { spotmod.setActive(false); render(); }); // Back key of the Spotify list (the same as Esc)
// Every back key with the target Home (back-rule.ts) takes the same path as the card's back key: the menu pin. Capture phase: before the key closes its own panel.
// After a keyboard use (Enter, Space, Esc: click detail 0) the focus goes to the tile that opened the section, else to the first tile.
let opener: HTMLElement | null = null;
for (const b of document.querySelectorAll<HTMLElement>("#home .mtile, #home-set, #home-alarm, #home-upnext")) b.addEventListener("click", () => { opener = b; }, true);
$("#card").addEventListener("click", (e) => { if (!(e.target as Element).closest(".c-back")) opener = null; }, true); // a section opened from the card has no Home tile
for (const { key, parent } of HOME_BACKS) {
  for (const b of document.querySelectorAll<HTMLElement>(key)) b.addEventListener("click", (e) => {
    if (parent && settings.active()) return; // opened from Settings: Back returns there
    if (key === "#ss-back" && spsetup.inner()) return; // Spotify: Back from the waiting line or the key steps returns to the choice
    pressMenuKey(S); render();
    if (e.detail === 0) focusHome();
  }, true);
}
function focusHome() {
  const tile = opener; opener = null;
  let tries = 0, timer = 0;
  const step = () => { // the panel may need a moment to show: try again for about 0.6 s
    const ae = document.activeElement as HTMLElement | null;
    if (++tries > 10 || (ae && ae !== document.body && ae.offsetParent && !ae.closest("#home"))) return clearInterval(timer); // a stale tile focus from before is replaced, other controls keep theirs
    const el = tile?.offsetParent ? tile : [...document.querySelectorAll<HTMLElement>("#home .mtile")].find((x) => x.offsetParent);
    el?.focus({ preventScroll: true });
    if (el && document.activeElement === el) clearInterval(timer);
  };
  timer = window.setInterval(step, 60);
  setTimeout(step, 0); // after the key has closed its panel (not a microtask: that runs between two listeners of the same key press)
}
// Spotify: the player when connected, else the setup panel (each user makes their own free Spotify app).
mSpot.addEventListener("click", () => {
  S.open = true;
  const go = tileTarget(spotify.connected(), S.media); // connected with a key: the player, as always; else the choice (or the music card when Spotify itself plays)
  if (go === "player") spotmod.setActive(true); else if (go === "card") pressMusicTile(S); else spsetup.openChoice();
  render();
});
i18n.init(); // the static words first; everything below reads t()
window.addEventListener("mimi-lang", () => { homefit.remeasure(); render(); });
update.init();
updateFlow.init({ render, close: gesture.closeMimi, home: () => settings.setActive(false) }); // Back opens Home: a Settings page under the panel (Install key) is left
// Opening Settings (also from the tray) brings a tucked Mimi back, or the panel would stay hidden.
settings.init({
  layout: render,
  open: () => { if (S.tucked) gesture.setTucked(false); S.open = true; },
  // The tray "Settings..." must show Settings: close what sits on top of it (cover-rule.ts; a ringing alarm stays).
  reveal: () => {
    for (const c of coversToClose({ ringing: alarm.view() === "ring", alarms: alarm.panelOpen(), spsetup: spsetup.active(), gcal: gcal.active(), convert: convert.mode() === "convert", update: updateFlow.panelShown() })) {
      if (c === "update") updateFlow.yieldPanel(); // the download goes on; the pill shows when Mimi closes
      else if (c === "alarms") alarm.closePanel(false); else if (c === "spsetup") spsetup.setActive(false); else if (c === "gcal") gcal.setActive(false); else convert.leftPick();
    }
  },
});
$("#home-set").addEventListener("click", (e) => { settings.setActive(true); if (e.detail === 0) update.focusCard(); }); // a click anywhere on the gear opens Settings (the update card is at its top); the keyboard lands on the card key
shelf.init({ layout: render, open: () => {
  if (S.tucked) gesture.setTucked(false);
  S.open = true;
  if (today.active()) today.handOff(); // Today would hide the note field (layout.ts puts it first)
  for (const c of coversForNote({ settings: settings.active(), update: updateFlow.panelShown() })) { if (c === "update") updateFlow.yieldPanel(); else settings.setActive(false); } // the note field must not be hidden under Settings or the update panel
}, checkHover, hovered: () => S.hovered, close: gesture.closeMimi, mode: () => S.mode });
$("#m-shelf").addEventListener("click", () => shelf.setActive(true));
voice.init(mimi);
spsetup.init({ layout: render, open: () => { S.open = true; }, player: () => { S.open = true; pressMusicTile(S); render(); }, done: () => { if (!settings.active()) spotmod.setActive(true); render(); } }); // from Settings: Back goes home
for (const b of document.querySelectorAll(".spot-open")) b.addEventListener("click", () => { const was = spotmod.active(); spotmod.setActive(!was); S.open = true; if (was && S.media) pressMusicTile(S); render(); }); // from the Spotify panel: back to the music card
music.init(render, currentPos);
window.addEventListener("mimi-home-size", () => render()); // the menu card appeared or went
seek.init(wave, {
  duration: () => S.media?.duration ?? 0, redraw: tick, released: checkHover,
  pressed: () => { if (!S.open) { S.open = true; S.showCard = S.mode === "card"; render(); } }, // a press also keeps a new-song card open
  moved: (s) => { if (S.media) { S.media.position = s; S.mediaAt = performance.now(); music.showLine(); } },
});
alarm.init(render);
strip.init({ layout: render });
eyes.init();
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
kiln.init({ layout: render, open: () => { S.open = true; } });
today.init({
  layout: render,
  open: () => { if (S.tucked) gesture.setTucked(false); S.open = true; },
  // Ctrl+Alt+T: Today comes to the front. What sits above it in layout.ts closes (a ringing alarm and the first-start tips stay: the hotkey then does nothing).
  blocked: () => alarm.view() === "ring" || tour.active(),
  reveal: () => {
    alarm.parkEdit(); ask.park();
    for (const c of coversToClose({ ringing: false, alarms: alarm.panelOpen(), spsetup: spsetup.active(), gcal: gcal.active(), convert: convert.mode() === "convert", update: updateFlow.panelShown() })) {
      if (c === "update") updateFlow.yieldPanel(); else if (c === "alarms") alarm.closePanel(false); else if (c === "spsetup") spsetup.setActive(false); else if (c === "gcal") gcal.setActive(false); else convert.leftPick();
    }
    settings.setActive(false); ask.setActive(false); sysmon.setActive(false); kiln.setActive(false); shelf.setActive(false); spotmod.setActive(false);
  },
});
warmup.init(kiln.warmHtml);
focusSettings.init();
seasons.init();
seasonsSettings.init();
askSettings.init({ layout: render });
gcal.init({ layout: render, open: () => { if (S.tucked) gesture.setTucked(false); S.open = true; }, alarms: alarm.openPanel, closeAlarms: () => alarm.closePanel(false) });
weatherSettings.init({ layout: render });
status.init(render, () => S.tucked);
pet.init(render);
sleep.init();
render();
wake();
prefsExport.init(); // last: a failure here can stop nothing else
