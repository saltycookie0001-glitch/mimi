// Click, tuck and close gestures (press on Mimi, drag up to the top edge to hide her as a line).
import { listen } from "@tauri-apps/api/event";
import { S } from "./state";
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
import { shouldTuck } from "./tuck-rule";

let render: () => void = () => {};

/** The owner closed Mimi: drop every open panel. */
export function closeMimi() {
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

export function setTucked(on: boolean) {
  S.tucked = on;
  S.open = false;
  S.showCard = false;
  localStorage.setItem("mimi.tucked", on ? "1" : "0");
  if (on) alarm.closePanel(false);
  render();
}

export function init(r: () => void) {
  render = r;
  // The window only gets the mouse while the cursor is over Mimi, so any press here is on Mimi.
  document.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || (e.target as Element).closest("button, input, label, [data-keep], #sp-list, #ticket, #notice, #gcal, .sh-thumb, #ak-out")) return;
    // Read the target now: pointer capture sends pointerup to <html>, not to the eyes.
    S.drag = { x: e.clientX, y: e.clientY, face: !!(e.target as Element).closest(".face-wrap") };
    document.documentElement.setPointerCapture(e.pointerId);
  });
  document.addEventListener("pointermove", (e) => {
    if (!S.drag) return;
    if (e.buttons === 0) { S.drag = null; return; } // the release happened elsewhere (Alt-Tab, Win key)
    const dy = e.clientY - S.drag.y;
    // Tuck only on a deliberate drag (>= 24 px up) that reaches the top edge: the island sits at the top, so a press is already near it (tuck-rule.ts).
    if (!S.tucked && shouldTuck(S.drag.y, e.clientY) && S.mode !== "ring") { S.drag = null; setTucked(true); }
    else if (S.tucked && dy > 12) { S.drag = null; setTucked(false); pet.pet(false); }
  });
  document.addEventListener("pointerup", (e) => {
    const d = S.drag;
    const click = d && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 10;
    const onFace = !!d?.face;
    S.drag = null;
    if (!click || S.tucked || S.mode === "ring") return;
    // A click on the small island opens it; on the open island, a click on the eyes pets Mimi
    // and a click on an empty part closes it. Mimi never closes by itself when the mouse leaves.
    // A click also keeps a new-song card open after its short pop.
    // Mimi opens on the main menu (home): the owner picks Music, Spotify, Convert or Alarm there.
    const m = S.mode;
    if (m === "shelf" && !S.open) { shelf.keep(); return; } // a click on the popped shelf keeps it
    if (!S.open && (m === "idle" || m === "sleep" || m === "mini" || m === "card")) { S.open = true; S.showCard = m === "card"; sounds.play("open"); render(); } // the main menu; a popped song card stays
    else if (onFace) pet.pet();
    else if (S.open || alarm.panelOpen()) closeMimi(); // a click on an empty part of the open Mimi closes it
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
  window.addEventListener("blur", () => (S.drag = null));
}
