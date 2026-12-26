// Mimi's greeting: "Hi! I'm Mimi…" at the very first start, then "Good morning / afternoon /
// evening" (or "Hi!" at night) each time Windows starts her. Rust (greeting.rs) decides if she speaks.
// The clip is in the language of the app (voice-pick.ts). A missing clip is silent (English: the old clip); the talking face never stays on.
import { invoke } from "@tauri-apps/api/core";
import { lang } from "./i18n";
import { langReady } from "./i18n/boot";
import { voiceFiles } from "./voice-pick";
import { gain } from "./test-mute";

function play(mimi: HTMLElement, files: string[], i = 0) {
  const talk = (on: boolean) => mimi.classList.toggle("talking", on);
  if (i >= files.length) return talk(false);
  const a = new Audio(files[i]);
  a.volume = gain(0.85);
  let moved = false;
  const next = () => { if (moved) return; moved = true; talk(false); play(mimi, files, i + 1); }; // this file is missing or broken: the next one, or silence
  a.onplaying = () => talk(true);
  a.onended = a.onpause = () => talk(false);
  a.onerror = next;
  a.play().catch((e: unknown) => { if ((e as { name?: string } | null)?.name === "NotAllowedError") talk(false); else next(); });
}

export function init(mimi: HTMLElement) {
  // The greeting waits for the language too (right after the first start it comes from Windows), so the clip matches the words on screen.
  Promise.all([invoke<string | null>("greeting"), langReady()]).then(([kind]) => {
    if (!kind) return;
    // A short wait: right after login the sound device and the island settle first.
    setTimeout(() => play(mimi, voiceFiles(lang(), kind, new Date().getHours())), 2500);
  }, () => {});
}
