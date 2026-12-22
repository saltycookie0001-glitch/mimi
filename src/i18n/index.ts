// Words in three languages (English, Russian, Azerbaijani). t("key", { name }) gives the text for the language in use.
// The language is the Settings choice (Auto / English / Русский / Azərbaycan dili); Auto follows the Windows display language.
// DOM-free on purpose (no Tauri import) so bun can test it. boot.ts connects it to the page and to Rust.
import { en } from "./en";
import { ru } from "./ru";
import { az } from "./az";
import * as prefs from "../prefs";
import { RU_ERRORS, RU_ERROR_PATTERNS } from "./errors";
import { AZ_ERRORS, AZ_ERROR_PATTERNS } from "./az/errors";

export type Lang = "en" | "ru" | "az";
export type Pref = "auto" | Lang;
export type Key = keyof typeof en;
/** "a.b" for keys that end ".one" / ".few" / ".many" / ".other" (tp() picks the form). */
export type PluralKey = { [K in Key]: K extends `${infer B}.other` ? B : never }[Key];
type Vars = Record<string, string | number>;

const TABLES: Record<Lang, Record<string, string>> = { en, ru, az };
const LANGS: readonly string[] = ["en", "ru", "az"];
const norm = (s: unknown): Lang => { const l = String(s ?? "").toLowerCase(); return l.startsWith("ru") ? "ru" : l.startsWith("az") ? "az" : "en"; };
const nav = () => (globalThis as { navigator?: { language?: string } }).navigator?.language;

let os: Lang = norm(prefs.getStr("os_lang") || nav()); // refined by boot.ts from Windows itself
let pref: Pref = ((p) => (LANGS.includes(p) ? (p as Lang) : "auto"))(prefs.getStr("lang"));
const listeners: (() => void)[] = [];

export const lang = (): Lang => (pref === "auto" ? os : pref);
export const getPref = (): Pref => pref;
/** BCP 47 tag for Intl and toLocale*String. */
export const locale = () => ({ en: "en-US", ru: "ru-RU", az: "az-Latn-AZ" })[lang()];

function changed() { for (const f of listeners) f(); }
/** Runs after the language changed (the page repaints its own words). */
export const onChange = (f: () => void) => { listeners.push(f); };

export function setPref(p: Pref) {
  const was = lang();
  pref = p;
  prefs.setStr("lang", p);
  if (lang() !== was) changed();
}
/** boot.ts: the Windows display language. */
export function setOs(l: unknown) {
  const was = lang();
  os = norm(l);
  prefs.setStr("os_lang", os);
  if (lang() !== was) changed();
}

const fill = (s: string, v?: Vars) => (v ? s.replace(/\{(\w+)\}/g, (m, k: string) => (k in v ? String(v[k]) : m)) : s);

export function t(key: Key, vars?: Vars): string {
  return fill(TABLES[lang()][key] ?? (en as Record<string, string>)[key] ?? key, vars);
}

/** The plural form for n: "key.one", "key.few" (Russian 2-4), "key.many" (Russian 5-20), else "key.other". Azerbaijani has one + other only (the noun stays singular after a number). */
export function tp(base: PluralKey, n: number, vars?: Vars): string {
  const cat = new Intl.PluralRules(locale()).select(n);
  const tab = TABLES[lang()] as Record<string, string | undefined>;
  const s = tab[`${base}.${cat}`] ?? tab[`${base}.other`] ?? (en as Record<string, string>)[`${base}.other`] ?? base;
  return fill(s, { n, ...vars });
}

/** A Rust error (always English) in the language in use. Unknown text stays as it is. */
export function te(e: unknown): string {
  const s = String(e);
  const l = lang();
  if (l === "en") return s;
  const [exact, patterns] = l === "ru" ? [RU_ERRORS, RU_ERROR_PATTERNS] : [AZ_ERRORS, AZ_ERROR_PATTERNS];
  if (Object.prototype.hasOwnProperty.call(exact, s)) return exact[s];
  for (const [re, f] of patterns) { const m = re.exec(s); if (m) return f(m); }
  return s;
}

// ---- the static words of index.html ----
const last = new WeakMap<Element, string>();
function put(el: Element, key: Key, attr?: string) {
  const text = t(key);
  if (attr) { el.setAttribute(attr, text); return; }
  // Text that code changed after the last paint belongs to that code: it repaints it itself.
  if (last.has(el) && el.textContent !== last.get(el)) return;
  el.textContent = text;
  last.set(el, text);
}
export function applyDom(root: ParentNode = document) {
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n]")) put(el, el.dataset.i18n as Key);
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n-ph]")) put(el, el.dataset.i18nPh as Key, "placeholder");
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n-aria]")) put(el, el.dataset.i18nAria as Key, "aria-label");
  if (typeof document !== "undefined") document.documentElement.lang = lang();
}
