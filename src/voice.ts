// Mimi's greeting: "Hi! I'm Mimi…" at the very first start, then "Good morning / afternoon /
// evening" (or "Hi!" at night) each time Windows starts her. Rust (greeting.rs) decides if she speaks.
import { invoke } from "@tauri-apps/api/core";

function line(kind: string) {
  if (kind === "intro") return "intro";
  const h = new Date().getHours();
  return h < 5 ? "hi" : h < 12 ? "morning" : h < 17 ? "afternoon" : "evening";
}

export function init(mimi: HTMLElement) {
  invoke<string | null>("greeting").then((kind) => {
    if (!kind) return;
    // A short wait: right after login the sound device and the island settle first.
    setTimeout(() => {
      const a = new Audio(`/voice/${line(kind)}.mp3`);
      a.volume = 0.85;
      const talk = (on: boolean) => mimi.classList.toggle("talking", on);
      a.onplaying = () => talk(true);
      a.onended = a.onerror = a.onpause = () => talk(false);
      a.play().catch(() => talk(false));
    }, 2500);
  }, () => {});
}
