// Shared mutable state of the island (read by main, gesture, mediacard and the feature modules).
import { invoke } from "@tauri-apps/api/core";
import type { Mode } from "./consts";

export type Media = { title: string; artist: string; app: string; playing: boolean; position: number; duration: number; art: string } | null;

export const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;

export const S = {
  media: null as Media,
  mediaAt: 0,
  mode: "idle" as Mode,
  hovered: false,
  asleep: false,
  // Opened by a click: Mimi stays small (lyrics, alarms) until the owner clicks it.
  open: false,
  showCard: false, // the owner picked Music in the menu
  menu: false, // the owner pressed the menu key on the card: Home stays until the island closes (menu-rule.ts)
  ignoring: true,
  // Tucked away: Mimi is only a thin line at the top edge until the owner pulls it down.
  tucked: false, // not remembered across starts: a killed or updated Mimi lost the last localStorage write, and a stale "tucked" made her start as a thin line (owner: "disappears")
  btn: null as null | { t: number; x: number; y: number; mode: string; w: string; h: string }, // the last button press (gesture.ts, close-rule.ts)
  drag: null as { x: number; y: number; face: boolean; id: number; t: number } | null, // the press: where, on the eyes, which pointer, when (performance.now)
  // The last cursor position, to test the hover again after Mimi changes size.
  lastCur: null as { x: number; y: number } | null,
};

/** Click-through goes through Rust (system.rs), not the window plugin: Rust leaves a hidden window alone and heals a drift. A failed call is undone, so the next cursor move asks again. */
export function setClickThrough(on: boolean): Promise<void> {
  S.ignoring = on;
  return invoke<void>("set_click_through", { on }).catch(() => { S.ignoring = !on; });
}
