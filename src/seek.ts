// Seek: click or drag on the card's wave bar to jump to a time in the song.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as spotify from "./spotify";

type Hooks = {
  duration: () => number; // song length in seconds (0 = unknown: no seek)
  pressed: () => void; // a press on the bar (keeps the card open)
  moved: (s: number) => void; // the owner chose a new time: show it at once
  released: () => void; // the drag ended (main.ts re-checks the hover)
  redraw: () => void; // repaint the time and the bar
};

let dragAt: number | null = null;
let end = (_commit: boolean) => {};
/** The time under the pointer while dragging, else null. The card shows it instead of the live time. */
export const preview = () => dragAt;
export const dragging = () => dragAt !== null;
/** Drops a drag without seeking (the song changed under it). */
export const cancel = () => end(false);

export function init(wave: HTMLElement, h: Hooks) {
  wave.style.cursor = "pointer";
  const at = (e: PointerEvent) => {
    const r = wave.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * h.duration();
  };
  end = (commit) => {
    if (dragAt === null) return;
    const s = Math.min(dragAt, h.duration());
    dragAt = null;
    wave.classList.remove("seeking");
    if (commit && h.duration()) {
      invoke("media_control", { action: `seek:${s.toFixed(2)}` });
      h.moved(s);
    }
    h.redraw();
    h.released();
  };
  wave.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !h.duration()) return;
    e.stopPropagation(); // not a tuck drag
    wave.setPointerCapture(e.pointerId);
    wave.classList.add("seeking");
    dragAt = at(e);
    h.pressed();
    h.redraw();
  });
  wave.addEventListener("pointermove", (e) => {
    if (dragAt === null) return;
    if (e.buttons === 0) return end(false); // the release was lost: do not seek to a stale time
    dragAt = at(e);
    h.redraw();
  });
  wave.addEventListener("pointerup", () => end(true));
  // After a normal pointerup dragAt is already null, so this only drops a lost drag.
  wave.addEventListener("lostpointercapture", () => end(false));
  wave.addEventListener("pointercancel", () => end(false));
  window.addEventListener("blur", () => end(false));
}

// The player refused the seek (some web players do): try the Spotify Web API.
listen<number>("seek-failed", ({ payload }) => spotify.seek(payload * 1000));
