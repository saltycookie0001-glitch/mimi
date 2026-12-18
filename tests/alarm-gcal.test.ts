import { beforeEach, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { failText, gcView, lastChoice, needsSync, rememberChoice, zone } from "../src/alarm-gcal";
import { setPref, te } from "../src/i18n";

const mem = new Map<string, string>();
(globalThis as { localStorage?: unknown }).localStorage = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v) };
beforeEach(() => { mem.clear(); setPref("en"); });

test("switch is off and disabled with a hint when Google is not connected", () => {
  expect(gcView("off", null, true)).toEqual({ checked: false, disabled: true, hint: "alarm.gcal_need" });
  expect(gcView("expired", null, true)).toEqual({ checked: false, disabled: true, hint: "alarm.gcal_expired" });
  expect(gcView("off", { gcal: true }, false).checked).toBe(true); // a linked alarm keeps showing its state
});

test("a new alarm uses the last choice, an old alarm its own", () => {
  expect(gcView("on", null, true)).toEqual({ checked: true, disabled: false, hint: "" });
  expect(gcView("on", null, false).checked).toBe(false);
  expect(gcView("on", { gcal: false }, true).checked).toBe(false);
  expect(gcView("on", { gcal: true }, false).checked).toBe(true);
});

test("the last choice is remembered", () => {
  expect(lastChoice()).toBe(false);
  rememberChoice(true);
  expect(lastChoice()).toBe(true);
  rememberChoice(false);
  expect(lastChoice()).toBe(false);
});

test("Google is touched only when the switch is on or the alarm is linked", () => {
  const on = gcView("on", null, false), off = gcView("off", null, false);
  expect(needsSync(on, true, {})).toBe(true);
  expect(needsSync(on, false, {})).toBe(false);
  expect(needsSync(on, false, { gcal_id: "x" })).toBe(true); // switched off: delete the event
  expect(needsSync(on, false, { gcal: true })).toBe(true); // an earlier try failed: undo the wish
  expect(needsSync(off, true, { gcal_id: "x" })).toBe(false); // no login: nothing to do
});

test("failure line in English and Russian", () => {
  expect(failText("Could not reach Google.")).toBe("Saved. Google Calendar: Could not reach Google.");
  setPref("ru");
  expect(failText(te("Could not reach Google."))).toBe("Сохранено. Google Календарь: Не удалось связаться с Google.");
  expect(te("Connect Google in Settings.")).toBe("Подключи Google в Настройках.");
  expect(te("Google login was removed. Log in again.")).toBe("Вход в Google удалён. Войди снова.");
  expect(te("Not available.")).toBe("Недоступно.");
});

test("zone is an IANA name or empty; the form has the switch", () => {
  expect(typeof zone()).toBe("string");
  expect(readFileSync(new URL("../index.html", import.meta.url), "utf8")).toMatch(/id="ae-gc"[^>]*class="sw"/);
});
