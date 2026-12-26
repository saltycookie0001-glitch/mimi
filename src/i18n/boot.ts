// Connects the words to the page: Windows language from Rust, the DOM words, Rust's own words (tray).
import { invoke } from "@tauri-apps/api/core";
import { applyDom, getPref, lang, onChange, setOs, setPref, type Pref } from "./index";

const sync = () => invoke("lang_set", { pref: getPref() }).catch(() => {});
let ready: Promise<void> = Promise.resolve();
/** Resolves when the language is known: at once when the owner chose one, else when Windows has answered (or after 3 s). */
export const langReady = () => ready;

export function init() {
  applyDom();
  onChange(() => { applyDom(); window.dispatchEvent(new Event("mimi-lang")); void sync(); });
  const os = invoke<string>("lang_os").then((l) => { setOs(l); void sync(); }, () => {});
  ready = getPref() === "auto" ? Promise.race([os, new Promise<void>((r) => setTimeout(r, 3000))]) : Promise.resolve();
  void sync();
}

/** Settings: the choice (Auto / English / Русский). */
export function choose(p: Pref) {
  const was = lang();
  setPref(p);
  if (lang() === was) void sync(); // the same words: only Rust needs to know
}
