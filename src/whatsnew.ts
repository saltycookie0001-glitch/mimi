// "What's new": after an update Mimi says so once (Rust, whatsnew.rs, knows if the version changed).
import { invoke } from "@tauri-apps/api/core";
import { tell } from "./tell";
import { noteText } from "./whatsnew-notes";

export function init() {
  invoke<{ from: string; to: string } | null>("whats_new").then((u) => {
    // 7 s later: after the greeting and the first update check have had their say.
    // ponytail: a tucked Mimi misses it (the version is stored already). Upgrade: store it only after the page showed it.
    if (u) setTimeout(() => tell(noteText(u.to), "go", 10000), 7000);
  }, () => {});
}
