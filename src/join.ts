// "Join" for calendar meetings that have a video-call link (Rust: meeting.rs finds and checks the link).
import { invoke } from "@tauri-apps/api/core";
import { showNotice, type Alarm } from "./alarm";
import { joinText } from "./join-text";
import { tell } from "./tell";
import { t, te } from "./i18n";

/** Opens the meeting in the browser; the notice turns into a short happy "opening" line. */
export function go(id: string): Promise<boolean> {
  return invoke("meeting_join", { id }).then(
    () => { showNotice(t("join.opening"), "go", 2500); return true; },
    (e) => { showNotice(te(e).slice(0, 50), "near", 3500); return false; },
  );
}

/** One minute before a meeting with a link: a notice with a Join chip (time-critical, so it jumps the queue). */
export function offer(a: Alarm) {
  if (!a.link) return;
  // ms 25000: with two meetings at the same minute the second waits at most that long; the ring panel also has Join.
  tell(joinText(a.label), "soon", 25000, { action: { label: t("ring.join"), run: () => go(a.id) } }, true);
}
