// Page-only on/off choices (Settings rows with data-pref). DOM-free so bun can test it.
const KEY = "mimi.pref.";
type Store = { getItem(k: string): string | null; setItem(k: string, v: string): void };
const store = (): Store | null => (globalThis as { localStorage?: Store }).localStorage ?? null;

export function getStr(key: string, def = ""): string {
  try { return store()?.getItem(KEY + key) ?? def; } catch { return def; }
}
// The export for the native Mimi (prefs-export.ts) hears of every write. Nothing happens until it registers.
let wrote = () => {};
export const onWrite = (f: () => void) => { wrote = f; };
/** Call after a write that did not go through setStr. */
export const written = () => wrote();
export function setStr(key: string, value: string) {
  try { store()?.setItem(KEY + key, value); } catch { /* private mode or full: the choice is not kept */ }
  written();
}
export function getBool(key: string, def: boolean): boolean {
  const v = getStr(key);
  return v === "1" ? true : v === "0" ? false : def;
}
export function setBool(key: string, on: boolean) {
  setStr(key, on ? "1" : "0");
}
