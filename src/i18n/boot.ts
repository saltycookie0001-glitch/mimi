// Connects the words to the page: Windows language from Rust, the DOM words, Rust's own words (tray).
import { invoke } from "@tauri-apps/api/core";
import { applyDom, getPref, lang, onChange, setOs, setPref, type Pref } from "./index";

const sync = () => invoke("lang_set", { pref: getPref() }).catch(() => {});

export function init() {
  applyDom();
  onChange(() => { applyDom(); window.dispatchEvent(new Event("mimi-lang")); void sync(); });
  invoke<string>("lang_os").then((l) => { setOs(l); void sync(); }, () => {});
  void sync();
}

/** Settings: the choice (Auto / English / Русский). */
export function choose(p: Pref) {
  const was = lang();
  setPref(p);
  if (lang() === was) void sync(); // the same words: only Rust needs to know
}
