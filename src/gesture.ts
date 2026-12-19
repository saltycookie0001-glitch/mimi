// Click, tuck and close gestures (press on Mimi, drag up to the top edge to hide her as a line).
import { listen } from "@tauri-apps/api/event";
import { S, setClickThrough } from "./state";
import * as spotmod from "./spotify-mode";
import * as spsetup from "./spotify-setup";
import * as settings from "./settings";
import * as convert from "./convert";
import * as alarm from "./alarm";
import * as pet from "./pet";
import * as shelf from "./shelf";
import * as ask from "./ask";
import * as gcal from "./gcal";
import * as sounds from "./sounds";
import { shouldTuckOnRelease } from "./tuck-rule";
import * as press from "./press";
import { describe, trace } from "./trace";

let render: () => void = () => {};
const CLOSE_MAX_MS = 700; // a click that closes Mimi is quick; a long press is not a click

/** The owner closed Mimi: drop every open panel. */
export function closeMimi(src = "hook") {
  trace("close", `src=${src}`);
  if (S.open) sounds.play("close");
  S.open = false;
  S.showCard = false;
  spotmod.setActive(false);
  spsetup.setActive(false);
  settings.setActive(false);
  shelf.setActive(false);
  ask.setActive(false);
  gcal.setActive(false);
  convert.leftPick();
  alarm.closePanel(false);
  render();
}

export function setTucked(on: boolean, src = "?") {
  trace(on ? "tuck" : "untuck", `src=${src}`);
  S.tucked = on;
  S.open = false;
  S.showCard = false;
  if (on) alarm.closePanel(false);
  render();
}

export function init(r: () => void, released: () => void) {
  render = r;
  const afterPress = (why: string) => {
    if (!press.pending()) return;
    press.up();
    trace(why);
    setTimeout(released, 30); // after the click event: then the hover decides about click-through again
  };
  // Capture phase: every press counts, also on buttons and on controls that stop the event (seek, volume, alarm wheels).
  document.addEventListener("pointerdown", (e) => {
    if (e.isPrimary && e.button === 0) press.down(); // a right click or a second finger is not this press
    S.drag = null; // a press whose release was lost must not stay: a later move could turn it into a tuck
    trace("down", `x=${e.clientX},y=${e.clientY} ${e.pointerType}${e.isPrimary ? "" : " secondary"} btn=${e.button} on=${describe(e.target)}`);
    // A click-through request that is still on its way must not land in the middle of this press.
    if (S.ignoring) { void setClickThrough(false); trace("ignore", "false (press)"); }
  }, true);
  // The press ends with the primary button's release. lostpointercapture also fires when capture moves to <html> in the middle of a touch press: only a real end counts.
  for (const ev of ["pointerup", "pointercancel", "lostpointercapture"]) {
    document.addEventListener(ev, (e) => { const pe = e as PointerEvent; if (pe.isPrimary && (ev === "pointercancel" || (pe.buttons === 0 && (ev !== "pointerup" || pe.button === 0)))) afterPress(ev); }, true);
  }
  // The window only gets the mouse while the cursor is over Mimi, so any press here is on Mimi.
  document.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || (e.target as Element).closest("button, input, label, [data-keep], #sp-list, #ticket, #notice, #gcal, .sh-thumb, #ak-out")) return;
    // Read the target now: pointer capture sends pointerup to <html>, not to the eyes.
    S.drag = { x: e.clientX, y: e.clientY, face: !!(e.target as Element).closest(".face-wrap"), id: e.pointerId, t: performance.now() };
    document.documentElement.setPointerCapture(e.pointerId);
  });
  document.addEventListener("pointermove", (e) => {
    if (e.buttons === 0) { // the release happened elsewhere (Alt-Tab, Win key)
      afterPress("lost-release");
      S.drag = null;
      return;
    }
    if (!S.drag || e.pointerId !== S.drag.id) return;
    // Tucking is decided at the release (below); only the way back is live.
    if (S.tucked && e.clientY - S.drag.y > 12) { S.drag = null; setTucked(false, "drag-down"); pet.pet(false); }
  });
  document.addEventListener("pointerup", (e) => {
    const d = S.drag;
    S.drag = null;
    if (!d || e.pointerId !== d.id) return;
    const now = performance.now();
    // Tuck only on a deliberate drag (>= 24 px up) that is released at the top edge: the island sits at the top, so a press is already near it (tuck-rule.ts).
    if (!S.tucked && S.mode !== "ring" && shouldTuckOnRelease(d, { id: e.pointerId, y: e.clientY, t: now, primary: e.isPrimary })) {
      trace("tuck-drag", `pressY=${d.y} upY=${e.clientY} ms=${Math.round(now - d.t)}`);
      setTucked(true, "drag");
      return;
    }
    const click = Math.hypot(e.clientX - d.x, e.clientY - d.y) < 10;
    trace("up", `x=${e.clientX},y=${e.clientY} click=${+click} ms=${Math.round(now - d.t)}`);
    if (!click || S.tucked || S.mode === "ring") return;
    // A click on the small island opens it; on the open island, a click on the eyes pets Mimi
    // and a quick click on an empty part closes it. Mimi never closes by itself when the mouse leaves.
    // A click also keeps a new-song card open after its short pop.
    // Mimi opens on the main menu (home): the owner picks Music, Spotify, Convert or Alarm there.
    const m = S.mode;
    if (m === "shelf" && !S.open) { shelf.keep(); return; } // a click on the popped shelf keeps it
    if (!S.open && (m === "idle" || m === "sleep" || m === "mini" || m === "card")) { S.open = true; S.showCard = m === "card"; sounds.play("open"); render(); } // the main menu; a popped song card stays
    else if (d.face) pet.pet();
    else if ((S.open || alarm.panelOpen()) && now - d.t < CLOSE_MAX_MS) closeMimi("click"); // a quick click on an empty part of the open Mimi closes it
  });
  // Ctrl+Alt+M (registered in Rust) does the same as the drag gestures.
  listen("hotkey-tuck", () => {
    S.drag = null;
    if (S.tucked) { setTucked(false, "hotkey"); pet.pet(false); }
    else if (S.mode !== "ring") setTucked(true, "hotkey");
  });
  // A lost press must not keep the window catching clicks at the top of the screen.
  document.addEventListener("pointercancel", () => (S.drag = null));
  document.addEventListener("lostpointercapture", () => (S.drag = null));
  window.addEventListener("blur", () => { S.drag = null; afterPress("blur"); });
}
