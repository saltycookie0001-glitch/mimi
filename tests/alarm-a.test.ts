import { expect, test } from "bun:test";
import { parseAlarm } from "../src/alarm-parse";
import { joinText } from "../src/join-text";
import { setPref, t, tp } from "../src/i18n";

const now = new Date(2026, 11, 17, 10, 0, 0);
const at = (r: ReturnType<typeof parseAlarm>) => (typeof r === "string" ? r : new Date(r.at).toTimeString().slice(0, 5));

test("English input still parses", () => {
  setPref("en");
  expect(parseAlarm("in 25 min Tea", now)).toMatchObject({ label: "Tea", at: now.getTime() + 25 * 60000 });
  expect(at(parseAlarm("9:30pm call mom", now))).toBe("21:30");
  expect(parseAlarm("hello", now)).toBe("Add a time, like 12:00 or 9pm.");
});

test("Russian input parses", () => {
  try {
    setPref("ru");
    expect(parseAlarm("через 25 мин Чай", now)).toMatchObject({ label: "Чай", at: now.getTime() + 25 * 60000 });
    expect(parseAlarm("через 1,5 часа Суп", now)).toMatchObject({ label: "Суп", at: now.getTime() + 90 * 60000 });
    const a = parseAlarm("завтра в 8:00 Зарядка", now) as { label: string; at: number };
    expect(a.label).toBe("Зарядка");
    expect(new Date(a.at).getDate()).toBe(18);
    expect(at(parseAlarm("в 9 вечера Кино", now))).toBe("21:00");
    expect(parseAlarm("каждый день 7:00 Таблетки", now)).toMatchObject({ label: "Таблетки", days: [0, 1, 2, 3, 4, 5, 6] });
    expect(parseAlarm("по будням 9:30 Планёрка", now)).toMatchObject({ label: "Планёрка", days: [1, 2, 3, 4, 5] });
    expect(parseAlarm("по пн, ср 18:00 Футбол", now)).toMatchObject({ label: "Футбол", days: [1, 3] });
    expect(parseAlarm("чай", now)).toBe("Добавь время, например 12:00 или 9 вечера.");
  } finally { setPref("en"); }
});

test("plurals and join text in both languages", () => {
  try {
    setPref("en");
    expect(tp("sp.songs", 1)).toBe("1 song");
    expect(joinText("  ")).toBe("📹 Meeting in 1 min");
    setPref("ru");
    expect([1, 2, 5, 21].map((n) => tp("alarm.cal_ok", n))).toEqual(["Календарь подключён, скоро 1 встреча", "Календарь подключён, скоро 2 встречи", "Календарь подключён, скоро 5 встреч", "Календарь подключён, скоро 21 встреча"]);
    expect(t("join.meeting")).toBe("Встреча");
  } finally { setPref("en"); }
});
