// Shared mutable state of the island (read by main, gesture, mediacard and the feature modules).
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Mode } from "./consts";

export type Media = { title: string; artist: string; app: string; playing: boolean; position: number; duration: number; art: string } | null;

export const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
export const win = getCurrentWindow();

export const S = {
  media: null as Media,
  mediaAt: 0,
  mode: "idle" as Mode,
  hovered: false,
  asleep: false,
  // Opened by a click: Mimi stays small (lyrics, alarms) until the owner clicks it.
  open: false,
  showCard: false, // the owner picked Music in the menu
  ignoring: true,
  // Tucked away: Mimi is only a thin line at the top edge until the owner pulls it down.
  tucked: localStorage.getItem("mimi.tucked") === "1",
  drag: null as { x: number; y: number; face: boolean } | null,
  // The last cursor position, to test the hover again after Mimi changes size.
  lastCur: null as { x: number; y: number } | null,
};
