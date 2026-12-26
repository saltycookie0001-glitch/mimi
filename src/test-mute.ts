// Test hook MIMI_TEST_MUTE (Rust audio.rs test_mute; a release build always answers false): every sound the page makes gets gain 0, but plays as usual.
import { invoke } from "@tauri-apps/api/core";

let muted = false;
invoke<boolean>("test_mute").then((v) => { muted = v === true; }, () => {});
/** The gain to use: 0 under the test hook. */
export const gain = (g: number) => (muted ? 0 : g);
