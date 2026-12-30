// Click, tuck and close gestures (press on Mimi, drag up to the top edge to hide her as a line).
import { listen } from "@tauri-apps/api/event";
import { S, setClickThrough } from "./state";
import * as spotmod from "./spotify-mode";
import * as spsetup from "./spotify-setup";
import * as settings from "./settings";
import * as convert from "./convert";
import * as alarm from "./alarm";
import * as strip from "./strip";
import * as updateFlow from "./update-flow";
import { escStep } from "./esc-rule";
import { closeAll } from "./menu-rule";
import { ESC_BACK } from "./back-rule";
import * as pet from "./pet";
import * as shelf from "./shelf";
import * as ask from "./ask";
import * as gcal from "./gcal";
import * as kiln from "./kiln";
import * as today from "./today";
import * as sounds from "./sounds";
import { shouldTuckOnRelease } from "./tuck-rule";
import * as press from "./press";
import { holdClose } from "./close-rule";

let render: () => void = () => {};
const panelNow = () => { const m = document.getElementById("mimi")!; return { mode: S.mode as string, w: m.style.width, h: m.style.height }; };
const CLOSE_MAX_MS = 700; // a click that closes Mimi is quick; a long press is not a click

/** The owner closed Mimi: drop every open panel. */
export function closeMimi() {
  if (S.open) sounds.play("close");
  closeAll(S);
  spotmod.setActive(false);
  spsetup.setActive(false);
  settings.setActive(false);
  shelf.setActive(false);
  ask.setActive(false);
  gcal.setActive(false);
  kiln.setActive(false);
  today.setActive(false);
  convert.leftPick();
  alarm.closePanel(false);
  render();
}

export function setTucked(on: boolean) {
  S.tucked = on;
  closeAll(S);
  if (on) alarm.closePanel(false);
  render();
}

export function init(r: () => void, released: () => void) {
  render = r;
  const afterPress = () => {
    if (!press.pending()) return;
    press.up();
    setTimeout(released, 30); // after the click event: then the hover decides about click-through again
  };
  // Capture phase: every press counts, also on buttons and on controls that stop the event (seek, volume, alarm wheels).
  document.addEventListener("pointerdown", (e) => {
    if (e.isPrimary && e.button === 0) press.down(); // a right click or a second finger is not this press
    S.drag = null; // a press whose release was lost must not stay: a later move could turn it into a tuck
    // A click-through request that is still on its way must not land in the middle of this press.
    if (S.ignoring) { void setClickThrough(false); }
  }, true);
  // The press ends with the primary button's release. lostpointercapture also fires when capture moves to <html> in the middle of a touch press: only a real end counts.
  for (const ev of ["pointerup", "pointercancel", "lostpointercapture"]) {
    document.addEventListener(ev, (e) => { const pe = e as PointerEvent; if (pe.isPrimary && (ev === "pointercancel" || (pe.buttons === 0 && (ev !== "pointerup" || pe.button === 0)))) afterPress(); }, true);
  }
  // The window only gets the mouse while the cursor is over Mimi, so any press here is on Mimi.
  document.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    if ((e.target as Element).closest("button, input, label, [data-keep], #sp-list, #ticket, #notice, #gcal, .sh-thumb, #ak-out")) {
      if ((e.target as Element).closest("button")) S.btn = { t: performance.now(), x: e.clientX, y: e.clientY, ...panelNow() };
      return;
    }
    // Read the target now: pointer capture sends pointerup to <html>, not to the eyes.
    S.drag = { x: e.clientX, y: e.clientY, face: !!(e.target as Element).closest(".face-wrap"), id: e.pointerId, t: performance.now() };
    document.documentElement.setPointerCapture(e.pointerId);
  });
  document.addEventListener("pointermove", (e) => {
    if (e.buttons === 0) { // the release happened elsewhere (Alt-Tab, Win key)
      afterPress();
      S.drag = null;
      return;
    }
    if (!S.drag || e.pointerId !== S.drag.id) return;
    // Tucking is decided at the release (below); only the way back is live.
    if (S.tucked && e.clientY - S.drag.y > 12) { S.drag = null; setTucked(false); pet.pet(false); }
  });
  document.addEventListener("pointerup", (e) => {
    const d = S.drag;
    S.drag = null;
    if (!d || e.pointerId !== d.id) return;
    const now = performance.now();
    // Tuck only on a deliberate drag (>= 24 px up) that is released at the top edge: the island sits at the top, so a press is already near it (tuck-rule.ts).
    if (!S.tucked && S.mode !== "ring" && shouldTuckOnRelease(d, { id: e.pointerId, y: e.clientY, t: now, primary: e.isPrimary })) {
      setTucked(true);
      return;
    }
    const click = Math.hypot(e.clientX - d.x, e.clientY - d.y) < 10;
    if (!click || S.tucked || S.mode === "ring") return;
    // A click on the small island opens it; on the open island, a click on the eyes pets Mimi
    // and a quick click on an empty part closes it. Mimi never closes by itself when the mouse leaves.
    // A click also keeps a new-song card open after its short pop.
    // Mimi opens on the main menu (home): the owner picks Music, Spotify, Convert or Alarm there.
    const m = S.mode;
    if (m === "shelf" && !S.open) { shelf.keep(); return; } // a click on the popped shelf keeps it
    if (!S.open && (m === "idle" || m === "sleep" || m === "mini" || m === "card")) {
      // The main menu; a popped song card stays. A strip opens its own panel: music the song card, alarm the alarm panel.
      const k = m === "mini" ? strip.kind() : null;
      if (k === "alarm") alarm.openPanel(); // the alarm panel itself, not the main menu
      else if (k === "update") updateFlow.open(); // the update panel
      else { S.open = true; S.showCard = m === "card" || k === "music"; }
      sounds.play("open"); render();
    }
    else if (d.face) pet.pet();
    else if ((S.open || alarm.panelOpen()) && now - d.t < CLOSE_MAX_MS && !holdClose(S.btn, { t: d.t, x: d.x, y: d.y }, panelNow())) closeMimi(); // a quick click on an empty part of the open Mimi closes it
  });
  // Esc closes an open island (only when Mimi has the keyboard; the alarm panel and text fields handle their own Esc).
  // On Settings, the Spotify setup, the Spotify list, Convert and the Shelf it is the Back key (in a text field the first Esc only leaves the field).
  const BACK = ESC_BACK;
  document.addEventListener("keydown", (e) => {
    const back = BACK[S.mode];
    if (e.key === "Escape" && !e.defaultPrevented && back) {
      const step = escStep(!!(e.target as Element | null)?.closest?.("input, textarea"), true);
      if (step === "blur") (e.target as HTMLElement).blur(); else document.querySelector<HTMLElement>(back)?.click();
      return;
    }
    if (e.key === "Escape" && !e.defaultPrevented && S.open && (S.mode === "home" || S.mode === "card") && !(e.target as Element | null)?.closest?.("input, textarea, #alarms")) closeMimi();
  });
  // Ctrl+Alt+M (registered in Rust) does the same as the drag gestures.
  listen("hotkey-tuck", () => {
    S.drag = null;
    if (S.tucked) { setTucked(false); pet.pet(false); }
    else if (S.mode !== "ring") setTucked(true);
  });
  // A lost press must not keep the window catching clicks at the top of the screen.
  document.addEventListener("pointercancel", () => (S.drag = null));
  document.addEventListener("lostpointercapture", () => (S.drag = null));
  window.addEventListener("blur", () => { S.drag = null; afterPress(); });
}
