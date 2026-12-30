// Settings row "Ask Mimi": address, model and key for people who do not run 9Router.
// The key goes to Rust once and into Windows Credential Manager; this page never reads it back and
// clears the field as soon as it is saved or Settings closes.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { addPart } from "./settings";
import { t, te } from "./i18n";
import { hostOf, isLocalAddress, stateText, type AskStatus } from "./ask-util";

type Shown = { base: string; model: string; key_saved: boolean; consent: boolean; default_base: string };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const state = $("#st-ak-state"), btn = $<HTMLButtonElement>("#st-ak"), edit = $("#st-ak-edit");
const base = $<HTMLInputElement>("#st-ak-base"), model = $<HTMLInputElement>("#st-ak-model"), key = $<HTMLInputElement>("#st-ak-key");
const okRow = $("#st-ak-ok-row"), ok = $<HTMLInputElement>("#st-ak-ok"), okText = $("#st-ak-ok-t"), msg = $("#st-ak-msg"), keyX = $<HTMLButtonElement>("#st-ak-key-x");

let editing = false, status: AskStatus = { state: "off", host: "" }, keySaved = false, agreedHost = "", layout = () => {};

const needsConsent = () => !!base.value.trim() && !isLocalAddress(base.value);
/** Extra panel height while the fields are open (settings.ts adds it). */
export const height = () => (editing ? 206 + (needsConsent() ? 30 : 0) : 0);

function paint() {
  state.textContent = stateText(status) + (keySaved ? t("ask.key_saved") : "");
  btn.textContent = editing ? t("ask.close") : t("ask.set_up");
  edit.hidden = !editing;
  okRow.hidden = !needsConsent();
  okText.textContent = t("ask.consent", { host: hostOf(base.value) || t("ask.this_address") });
  keyX.hidden = !keySaved;
  key.placeholder = keySaved ? t("ask.key_ph_saved") : t("ask.key_ph");
  layout();
}

const say = (text: string) => { msg.textContent = text; };

async function load() {
  try {
    const s = await invoke<Shown>("ask_config");
    base.value = s.base; model.value = s.model; ok.checked = s.consent; agreedHost = s.consent ? hostOf(s.base) : ""; keySaved = s.key_saved;
  } catch { /* keep what is there */ }
  paint();
}

function close() {
  editing = false;
  key.value = ""; // never leave a typed key in the page
  say("");
  paint();
}

function save() {
  say(t("ask.saving"));
  invoke("ask_set", { base: base.value, model: model.value, key: key.value || null, consent: ok.checked ? hostOf(base.value) : "" }).then(async () => {
    key.value = "";
    await load();
    say("");
    close();
  }, (e) => say(te(e).slice(0, 80)));
}

export function init(h: { layout: () => void }) {
  layout = h.layout;
  window.addEventListener("mimi-lang", paint);
  addPart({ height, reset: close });
  btn.addEventListener("click", () => {
    if (editing) return close();
    editing = true; say("");
    void load();
    setTimeout(() => { base.focus(); edit.scrollIntoView({ block: "nearest" }); }, 200);
  });
  base.addEventListener("input", () => { if (hostOf(base.value) !== agreedHost) ok.checked = false; paint(); }); // agreement is for one host only
  for (const el of [base, model, key]) el.addEventListener("keydown", (e) => { if (e.key === "Enter") { el.blur(); save(); } });
  $("#st-ak-save").addEventListener("click", save);
  keyX.addEventListener("click", () => { invoke("ask_key_clear").then(() => { keySaved = false; say(t("ask.key_removed")); paint(); }, (e) => say(te(e).slice(0, 80))); });
  $("#st-ak-reset").addEventListener("click", () => { invoke("ask_reset").then(async () => { key.value = ""; await load(); say(t("ask.back_default")); }, async (e) => { if (String(e).startsWith("The Ask Mimi settings file")) keySaved = false; await load(); say(te(e).slice(0, 80)); }); });
  void listen<AskStatus>("ask-status", ({ payload }) => { status = payload; paint(); });
  invoke<AskStatus>("ask_status").then((s) => { status = s; paint(); }, () => {});
  invoke<Shown>("ask_config").then((s) => { keySaved = s.key_saved; paint(); }, () => {});
}
