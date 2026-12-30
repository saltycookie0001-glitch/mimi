import { expect, test } from "bun:test";
import { setPref } from "../src/i18n";
import { parseTask, daysBetween, addDays, ymd, normText } from "../src/task-parse";

const NOW = new Date(2026, 11, 25, 10, 0); // Friday 25 December 2026, 10:00
const run = (s: string, now = NOW) => parseTask(s, now);
const lang = <T>(l: "en" | "ru" | "az", f: () => T): T => { setPref(l); try { return f(); } finally { setPref("en"); } };

test("English: day and time words leave the title", () => {
  const p = run("call Aysel tomorrow 3pm");
  expect([p.text, p.date, p.time, p.hasDay, p.hasTime]).toEqual(["Call Aysel", "2026-12-26", "15:00", true, true]);
  expect(run("Call Aysel at 15:00")).toMatchObject({ text: "Call Aysel", date: "2026-12-25", time: "15:00", hasDay: false });
  expect(run("pay rent on mon at 9:30")).toMatchObject({ text: "Pay rent", date: "2026-12-28", time: "09:30" });
  expect(run("water the plants")).toMatchObject({ text: "Water the plants", date: "2026-12-25", time: null, hasDay: false, rolled: false });
});

test("a weekday said on that weekday: today when the time is still ahead, else next week", () => {
  expect(run("pay rent friday 5pm")).toMatchObject({ date: "2026-12-25", time: "17:00" });
});

test("in 25 min is relative and may pass midnight", () => {
  const p = run("tea in 25 min");
  expect([p.text, p.date, p.time, p.hasDay]).toEqual(["Tea", "2026-12-25", "10:25", true]);
  const late = run("tea in 2 hours", new Date(2026, 11, 25, 23, 0));
  expect([late.date, late.time]).toEqual(["2026-12-26", "01:00"]);
});

test("a bare hour after at: the evening when the morning has passed", () => {
  const p = run("Call mom at 5", new Date(2026, 11, 25, 14, 0));
  expect([p.text, p.time, p.date, p.rolled]).toEqual(["Call mom", "17:00", "2026-12-25", false]);
  expect(run("Call mom at 5", new Date(2026, 11, 25, 3, 0)).time).toBe("05:00"); // morning still ahead
  expect(run("Call mom at 5:30", new Date(2026, 11, 25, 14, 0))).toMatchObject({ time: "05:30", rolled: true }); // a written minute is taken as typed
  expect(run("Call mom tomorrow at 5", new Date(2026, 11, 25, 14, 0)).time).toBe("05:00");
  expect(run("Buy apples in 2").time).toBeNull(); // a length of time needs a unit
});

test("digits without a colon or am/pm: at most two", () => {
  expect(run("позвонить в 112").time).toBeNull();
  expect(run("Call at 930").time).toBeNull();
  expect(lang("ru", () => run("в 2026 году выпуск").time)).toBeNull();
  expect(lang("ru", () => run("позвонить в 112").time)).toBeNull();
});

test("a bare H:MM in the middle of the text stays in the title", () => {
  expect(run("version 2:30 release")).toMatchObject({ text: "Version 2:30 release", time: null });
  expect(run("Ship release 2:30")).toMatchObject({ time: "02:30" });
  expect(run("Ship release at 2:30 today")).toMatchObject({ time: "02:30" });
  expect(run("gym 17:30 tomorrow")).toMatchObject({ text: "Gym", time: "17:30", date: "2026-12-26" });
});

test("next monday, and az: cümə günü saat 5 follows the evening guess", () => {
  expect(run("call next monday")).toMatchObject({ text: "Call", date: "2026-12-28" });
  expect(run("call next friday")).toMatchObject({ date: "2027-01-01" }); // today is a Friday: a week on
  const at14 = new Date(2026, 11, 25, 14, 0);
  expect(run("pay friday at 5", at14)).toMatchObject({ date: "2026-12-25", time: "17:00" });
  expect(lang("az", () => run("cümə günü saat 5 kirayəni ödə", at14))).toMatchObject({ text: "Kirayəni ödə", date: "2026-12-25", time: "17:00" });
  expect(lang("az", () => run("bazar ertəsi günü saat 9 zəng et", at14))).toMatchObject({ date: "2026-12-28", time: "09:00" });
});

test("a bare number is not a time", () => {
  expect(run("Buy 3 apples")).toMatchObject({ text: "Buy 3 apples", time: null });
  expect(run("Call 3 clients at 15:00")).toMatchObject({ text: "Call 3 clients", time: "15:00" });
  expect(run("read one book")).toMatchObject({ text: "Read one book", time: null });
  expect(run("milk 3.50")).toMatchObject({ time: null });
  expect(run("the cat sat down").hasDay).toBe(false); // "sat" is a word, not Saturday
});

test("a time that has passed: tomorrow, said out loud; a named today stays today and is marked", () => {
  expect(run("gym 8:00")).toMatchObject({ date: "2026-12-26", time: "08:00", rolled: true, hasDay: false });
  expect(run("gym today 8:00")).toMatchObject({ date: "2026-12-25", past: true, rolled: false });
  expect(run("gym 10:00")).toMatchObject({ date: "2026-12-25", rolled: false, past: false }); // this very minute is still today
});

test("only words: no time, and the title can be empty", () => {
  expect(run("tomorrow 3pm").text).toBe("");
  expect(run("   ").text).toBe("");
  expect(run("tomorrow")).toMatchObject({ date: "2026-12-26", time: null, text: "" });
});

test("the highlight marks the words that were read", () => {
  const s = "call Aysel tomorrow 3pm";
  const p = run(s);
  expect(p.marks.map(([a, b]) => s.slice(a, b))).toEqual(["tomorrow 3pm"]);
  const q = run("pay rent on friday at 5pm");
  expect(q.marks.map(([a, b]) => "pay rent on friday at 5pm".slice(a, b))).toEqual(["on friday at 5pm"]);
});

test("Russian", () => lang("ru", () => {
  const p = run("позвонить Айсель завтра в 15:00");
  expect([p.text, p.date, p.time]).toEqual(["Позвонить Айсель", "2026-12-26", "15:00"]);
  expect(run("чай через 25 мин")).toMatchObject({ text: "Чай", time: "10:25" });
  expect(run("оплатить аренду в пятницу в 17:00")).toMatchObject({ text: "Оплатить аренду", date: "2026-12-25", time: "17:00" });
  expect(run("встреча в 7 вечера")).toMatchObject({ text: "Встреча", time: "19:00", rolled: false });
  expect(run("купить 3 яблока").time).toBeNull();
}));

test("Azerbaijani", () => lang("az", () => {
  const p = run("Aysələ sabah saat 15:00 zəng et");
  expect([p.text, p.date, p.time]).toEqual(["Aysələ zəng et", "2026-12-26", "15:00"]);
  expect(run("25 dəq sonra çay")).toMatchObject({ text: "Çay", time: "10:25" });
  expect(run("cümə saat 17:00 kirayəni ödə")).toMatchObject({ text: "Kirayəni ödə", date: "2026-12-25", time: "17:00" });
  expect(run("ismarıc yaz").text).toBe("İsmarıc yaz"); // the capital i of Azerbaijani
}));

test("another language than the page language still works", () => {
  expect(lang("ru", () => run("call Aysel tomorrow 3pm"))).toMatchObject({ text: "Call Aysel", time: "15:00" });
});

test("date helpers", () => {
  expect(daysBetween("2026-12-25", "2027-01-02")).toBe(8);
  expect(ymd(addDays(new Date(2026, 2, 28, 12), 1))).toBe("2026-03-29"); // the daylight-saving day of Europe
});

test("RU/AZ next weekday, habits stay in the title, at 9.30, at 5 min", () => {
  const at14 = new Date(2026, 11, 25, 14, 0);
  expect(lang("ru", () => run("в следующий понедельник позвонить", at14))).toMatchObject({ text: "Позвонить", date: "2026-12-28" });
  expect(lang("ru", () => run("в следующую пятницу звонок", at14))).toMatchObject({ text: "Звонок", date: "2027-01-01" }); // today is a Friday: never today
  expect(lang("ru", () => run("по вторникам йога", at14))).toMatchObject({ text: "По вторникам йога", hasDay: false });
  expect(run("call every monday", at14)).toMatchObject({ text: "Call every monday", hasDay: false });
  expect(lang("az", () => run("növbəti cümə zəng et", at14))).toMatchObject({ text: "Zəng et", date: "2027-01-01" });
  expect(run("call at 9.30", at14)).toMatchObject({ text: "Call", time: "09:30" });
  expect(run("pay 9.30", at14)).toMatchObject({ text: "Pay 9.30", time: null });
  expect(run("call at 5 min", at14)).toMatchObject({ text: "Call at 5 min", time: null });
  expect(lang("ru", () => run("встреча в 5 минут", at14)).time).toBeNull();
  expect(lang("ru", () => run("в 5 часов позвонить", at14)).time).toBe("17:00");
});

test("AZ: 'cümə günü' is the weekday (any day of the week); 'saat 3' is 15:00, explicit and morning forms stay", () => {
  const wed = new Date(2026, 11, 23, 10, 0), at16 = new Date(2026, 11, 25, 16, 0);
  for (const s of ["cümə günü zəng et", "zəng et cümə günü", "Cümə günü saat 3 zəng et", "bu cümə günü zəng et"]) expect(lang("az", () => run(s, wed))).toMatchObject({ text: "Zəng et", date: "2026-12-25" });
  expect(lang("en", () => run("cümə günü zəng et", wed))).toMatchObject({ text: "Zəng et", date: "2026-12-25" }); // also when the screen language is not Azerbaijani
  expect(lang("az", () => run("cümə axşamı günü zəng", wed))).toMatchObject({ date: "2026-12-24" });
  expect(lang("az", () => run("sabah saat 3 görüş", wed))).toMatchObject({ date: "2026-12-24", time: "15:00" });
  expect(lang("en", () => run("sabah saat 3 görüş", wed))).toMatchObject({ time: "15:00" });
  expect(lang("az", () => run("saat 3 görüş", at16))).toMatchObject({ time: "15:00" });
  expect(lang("az", () => run("sabah saat 03:00 görüş", wed))).toMatchObject({ time: "03:00" });
  expect(lang("az", () => run("sabah səhər saat 3 görüş", wed))).toMatchObject({ time: "03:00" });
  expect(lang("az", () => run("sabah saat 3 gecə görüş", wed))).toMatchObject({ time: "03:00" });
  expect(lang("az", () => run("sabah saat 7 görüş", wed))).toMatchObject({ time: "07:00" });
});

test("AZ: capital İ, composed and decomposed letters, punctuation and plain-letter variants all read as the weekday", () => {
  const wed = new Date(2026, 11, 23, 10, 0), az = (s: string) => lang("az", () => run(s, wed));
  const mon = { date: "2026-12-28" }, fri = { date: "2026-12-25", text: "Həkim" };
  expect(az("BAZAR ERTƏSİ iclas")).toMatchObject({ ...mon, text: "İclas" }); // az title casing: i becomes İ
  expect(lang("en", () => run("BAZAR ERTƏSİ iclas", wed))).toMatchObject({ ...mon, text: "Iclas" });
  expect(az("BAZAR ERTƏSİ GÜNÜ iclas")).toMatchObject({ ...mon, text: "İclas" });
  expect(az("iclas BAZAR ERTƏSİ")).toMatchObject({ ...mon, text: "İclas" });
  expect(az("iclas BAZAR ERTƏSİ GÜNÜ")).toMatchObject({ ...mon, text: "İclas" });
  expect(az("CÜMƏ AXŞAMI görüş")).toMatchObject({ date: "2026-12-24", text: "Görüş" });
  for (const s of ["cu\u0308mə gu\u0308nu\u0308 həkim", "cümǝ günü həkim", "CÜMǞ GÜNÜ həkim".replace("Ǟ", "\u018E"), "c\u00ADümə\u200B günü həkim", "cümə\u00A0günü həkim", "həkim cümə günü.", "cümə günü: həkim", "cümə gün həkim", "cume gunu həkim", "(cümə günü) həkim", "həkim, cümə günü!", "cümə günü ,həkim"]) expect(az(s)).toMatchObject(fri);
  // normal titles keep their words
  for (const s of ["hər gün yoga", "gün işığı", "bu gün həkim", "cume nə deməkdir", "gunu bitir", "günü yaxşı keçir", "senbe qiymət"]) expect(az(s).text.toLowerCase()).toContain(s.split(" ").pop()!.toLowerCase());
  expect(az("hər gün yoga")).toMatchObject({ hasDay: false });
  expect(az("günü yaxşı keçir")).toMatchObject({ hasDay: false, text: "Günü yaxşı keçir" });
  expect(az("gün işığı")).toMatchObject({ hasDay: false });
});

test("marks use the normalised text with correct indexes", () => {
  const s = "cu\u0308mə gu\u0308nu\u0308 həkim", p = parseTask(s, new Date(2026, 11, 23, 10, 0));
  const n = "cümə günü həkim";
  expect(p.norm).toBe(n);
  expect(p.marks.map(([a, b]) => p.norm.slice(a, b))).toEqual(["cümə günü"]);
});

test("RU: ordinary words that start like a weekday keep every word; the real day forms still work", () => {
  const wed = new Date(2026, 11, 23, 10, 0), ru = (s: string) => lang("ru", () => run(s, wed));
  for (const s of ["Купить средство от моли", "Пятнадцать минут", "Пятно на ковре", "Четвертый квартал", "Вторая смена", "Вторжение в сад", "Воскресная школа", "Субботник", "Среднее образование", "Купить средство", "в среде разработчиков", "Понедельный план", "Четверка по алгебре"]) {
    const p = ru(s);
    expect([s, p.hasDay, p.text]).toEqual([s, false, s[0].toUpperCase() + s.slice(1)]);
  }
  const days: [string, string, string][] = [["в среду врач", "2026-12-23", "Врач"], ["к пятнице отчёт", "2026-12-25", "Отчёт"], ["во вторник", "2026-12-29", ""], ["до воскресенья", "2026-12-27", ""], ["в субботу", "2026-12-26", ""], ["пятница: отчёт", "2026-12-25", "Отчёт"], ["В ПЯТНИЦУ Отчёт", "2026-12-25", "Отчёт"], ["Понедельник: планёрка", "2026-12-28", "Планёрка"], ["к среде отчёт", "2026-12-23", "Отчёт"], ["в пн планёрка", "2026-12-28", "Планёрка"], ["в четверг йога", "2026-12-24", "Йога"]];
  for (const [s, date, text] of days) expect([s, ru(s).date, ru(s).text]).toEqual([s, date, text]);
});

test("EN and AZ: day words do not eat longer words", () => {
  const wed = new Date(2026, 11, 23, 10, 0), en = (s: string) => run(s, wed), az = (s: string) => lang("az", () => run(s, wed));
  for (const s of ["Buy sunscreen", "Fried rice", "Wedding gift", "Buy satin", "Moneybox", "Thursday", "Tuesdays are busy", "Mondays"]) {
    const p = en(s);
    if (/^(Thursday)$/.test(s)) expect(p.hasDay).toBe(true); else expect([s, p.hasDay]).toEqual([s, false]);
  }
  expect(en("sunscreen on friday")).toMatchObject({ text: "Sunscreen", date: "2026-12-25" });
  expect(en("Monday")).toMatchObject({ date: "2026-12-28" });
  for (const s of ["Bazarlıq et", "Cümələ bax", "Şənbələr üçün plan", "Çərşənbəlik"]) expect([s, az(s).hasDay]).toEqual([s, false]);
});

test("AZ: 'bazar' before a shopping word is a market, 'bazar günü' and a plain 'bazar həkim' stay Sunday", () => {
  const wed = new Date(2026, 11, 23, 10, 0), az = (s: string) => lang("az", () => run(s, wed));
  expect(az("Bazar alış-verişi")).toMatchObject({ hasDay: false, text: "Bazar alış-verişi" });
  expect(az("bazar alışveriş siyahısı")).toMatchObject({ hasDay: false });
  expect(az("Bazar günü alış-veriş")).toMatchObject({ date: "2026-12-27", text: "Alış-veriş" });
  expect(az("bazar həkim")).toMatchObject({ date: "2026-12-27", text: "Həkim" });
});

test("normText keeps a joined emoji (U+200D) and drops the hidden marks", () => {
  const fam = "👨\u200D👩\u200D👧", n = normText(fam + " a\u200Bb\u200Cc\u200Ed\u200Fe\u2060f\uFEFFg\u00ADh");
  expect(n).toBe(fam + " abcdefgh");
});
