// The marquee of a long title (strip.ts) or notice (alarm.ts): measure, then slide once on a change and again on hover (styles: strip.css, home.css).
// Nothing runs while the text rests: the animation has two passes and stops (no endless loop while music plays).
import { plan } from "./marquee-util";

/** Sets --shift, --dur and the .marq class from the real widths. True when the result changed (a new text or a new width). */
export function apply(box: HTMLElement, mq: HTMLElement): boolean {
  const p = plan(mq.offsetWidth, box.clientWidth);
  const same = p ? box.classList.contains("marq") && box.style.getPropertyValue("--shift") === `-${p.shift}px` : !box.classList.contains("marq");
  if (same) return false;
  box.classList.remove("marq", "go");
  box.style.removeProperty("--shift");
  if (p) {
    box.style.setProperty("--shift", `-${p.shift}px`);
    box.style.setProperty("--dur", `${p.dur}s`);
    box.classList.add("marq");
  }
  return true;
}

/** Plays the two passes again from the start (a new title, or the pointer comes over Mimi). */
export function replay(box: HTMLElement) {
  if (!box.classList.contains("marq")) return;
  box.classList.remove("go");
  void box.offsetWidth; // restart the animation
  box.classList.add("go");
}
