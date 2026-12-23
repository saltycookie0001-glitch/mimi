// "What's new": after an update Mimi says so once (Rust, whatsnew.rs, knows if the version changed; a first install gives null).
// The Done look of the update panel (update-flow.ts) shows it, with the line of this release.
import { invoke } from "@tauri-apps/api/core";
import { showDone } from "./update-flow";

export function init() {
  invoke<{ from: string; to: string } | null>("whats_new").then((u) => {
    // 7 s later: after the greeting and the first update check have had their say.
    // ponytail: a tucked Mimi misses it (the version is stored already). Upgrade: store it only after the page showed it.
    if (u) setTimeout(() => showDone(u.to), 7000);
  }, () => {});
}
