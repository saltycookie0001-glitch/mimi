import { expect, test } from "bun:test";
import { alarmAt, bump, dayOf, parseCommand, type Cmd } from "../src/ask-cmd";

const a = (h: number, min = 0, tomorrow = false): Cmd => ({ kind: "alarm", h, min, tomorrow });
const tm = (minutes: number): Cmd => ({ kind: "timer", minutes });
const mu = (action: "pause" | "play" | "next" | "prev"): Cmd => ({ kind: "music", action });

test("alarm commands in English", () => {
  const ok: [string, Cmd][] = [
    ["wake me at 7", a(7)], ["Wake me up at 7:30", a(7, 30)], ["wake me at 7 pm", a(19)], ["wake me at 7pm", a(19)], ["wake me at 7 am", a(7)], ["wake me at 12 am", a(0)], ["wake me at 12pm", a(12)],
    ["wake me at 7 in the evening", a(19)], ["wake me at 7 in the morning", a(7)], ["wake me tomorrow at 6.45", a(6, 45, true)], ["wake me at 7 tomorrow", a(7, 0, true)], ["set an alarm for 7", a(7)],
    ["Set alarm for 19:00", a(19)], ["set an alarm for tomorrow at 8", a(8, 0, true)], ["alarm for tomorrow at 7", a(7, 0, true)], ["alarm for 6:15 am", a(6, 15)], ["please wake me at 8", a(8)], ["wake me at 8, please.", a(8)], ["wake me at noon", a(12)], ["set an alarm for midnight", a(0)],
    ["wake me at 11 at night", a(23)], ["wake me at 7 o'clock", a(7)], ["wake me at 19", a(19)], ["Mimi, set an alarm for tonight at 9", a(21)],
  ];
  for (const [t, c] of ok) expect([t, parseCommand(t)]).toEqual([t, c]);
});
test("alarm commands in Russian", () => {
  const ok: [string, Cmd][] = [
    ["разбуди меня в 7", a(7)], ["Разбуди меня в 7:30", a(7, 30)], ["разбуди меня в 7 вечера", a(19)], ["разбуди меня в 7 утра", a(7)], ["разбуди меня завтра в 6", a(6, 0, true)],
    ["поставь будильник на 7", a(7)], ["Заведи будильник на 19:00", a(19)], ["будильник на 7:15 утра", a(7, 15)], ["разбуди в 8 пожалуйста", a(8)], ["пожалуйста, разбуди меня в 9", a(9)],
    ["разбуди меня в 11 ночи", a(23)], ["разбуди меня в 3 дня", a(15)], ["разбуди меня в полдень", a(12)], ["разбуди меня в 7 часов", a(7)],
  ];
  for (const [t, c] of ok) expect([t, parseCommand(t)]).toEqual([t, c]);
});
test("alarm commands in Azerbaijani", () => {
  const ok: [string, Cmd][] = [
    ["məni saat 7-də oyat", a(7)], ["Məni saat 7:30-da oyat", a(7, 30)], ["məni axşam saat 7-də oyat", a(19)], ["məni 7-də oyat", a(7)], ["məni səhər saat 6-da oyat", a(6)], ["məni sabah saat 7-də oyat", a(7, 0, true)],
    ["saat 8-də oyat", a(8)], ["saat 7-də məni oyat", a(7)], ["gecə yarısı oyat", a(0)], ["zəngli saatı 7-yə qur", a(7)], ["həyəcan saatı qur 7:30", a(7, 30)], ["MƏNİ SAAT 7-DƏ OYAT", a(7)], ["məni gecə saat 11-də oyat", a(23)], ["zəhmət olmasa məni saat 9-da oyat", a(9)],
  ];
  for (const [t, c] of ok) expect([t, parseCommand(t)]).toEqual([t, c]);
});
test("timer commands in three languages", () => {
  const ok: [string, Cmd][] = [
    ["timer for 25 minutes", tm(25)], ["Set a timer for 25 minutes", tm(25)], ["25 minute timer", tm(25)], ["25-minute timer", tm(25)], ["set a 5 min timer", tm(5)], ["timer 10 min", tm(10)], ["start a timer for 1 hour", tm(60)],
    ["timer for half an hour", tm(30)], ["timer for 1.5 hours", tm(90)], ["timer for 1 hour 30 minutes", tm(90)], ["set a timer for an hour", tm(60)], ["a 90 minute timer", tm(90)],
    ["таймер на 25 минут", tm(25)], ["Поставь таймер на 25 минут", tm(25)], ["таймер 5 мин", tm(5)], ["поставь таймер на час", tm(60)], ["таймер на полчаса", tm(30)], ["поставь таймер на 1,5 часа", tm(90)], ["таймер на 1 минуту", tm(1)],
    ["25 dəqiqəlik taymer", tm(25)], ["taymer qur 25 dəqiqə", tm(25)], ["25 dəqiqəlik taymer qur", tm(25)], ["taymeri 10 dəqiqəyə qur", tm(10)], ["bir saatlıq taymer", tm(60)], ["yarım saatlıq taymer qur", tm(30)], ["25-dəqiqəlik taymer", tm(25)], ["25 DƏQİQƏLİK TAYMER", tm(25)],
  ];
  for (const [t, c] of ok) expect([t, parseCommand(t)]).toEqual([t, c]);
});
test("music commands in three languages", () => {
  const ok: [string, Cmd][] = [
    ["pause", mu("pause")], ["Pause the music", mu("pause")], ["stop the music", mu("pause")], ["play", mu("play")], ["resume", mu("play")], ["play music", mu("play")], ["next song", mu("next")], ["skip", mu("next")], ["skip this track", mu("next")],
    ["previous song", mu("prev")], ["play the previous track", mu("prev")], ["go back a song", mu("prev")],
    ["пауза", mu("pause")], ["поставь на паузу", mu("pause")], ["останови музыку", mu("pause")], ["включи музыку", mu("play")], ["продолжи музыку", mu("play")], ["следующий трек", mu("next")], ["следующая песня", mu("next")], ["предыдущий трек", mu("prev")], ["пожалуйста, пауза", mu("pause")],
    ["pauza", mu("pause")], ["musiqini dayandır", mu("pause")], ["musiqini davam et", mu("play")], ["musiqini aç", mu("play")], ["növbəti mahnı", mu("next")], ["əvvəlki mahnı", mu("prev")], ["MUSİQİNİ DAYANDIR", mu("pause")],
  ];
  for (const [t, c] of ok) expect([t, parseCommand(t)]).toEqual([t, c]);
});
test("anything that is not clearly a command is a normal question", () => {
  const no = [
    "how do alarm clocks work?", "what is a pause in music?", "What is a VPN, in two lines?", "Does it make me anonymous?", "Say it simpler", "Give an example", "wake me up when september ends", "wake me at 7 and make coffee", "wake me up",
    "set an alarm", "alarm clocks are loud", "alarm for", "timer", "set a timer", "what is a timer for 25 minutes?", "how long should a 25 minute timer be", "timer for 0 minutes", "timer for 5000 minutes", "wake me at 25", "wake me at 7:75", "wake me at 13 pm", "wake me at 7 am in the evening",
    "next", "previous", "stop", "pause the car", "play chess with me", "pause music for a minute then play it", "play some jazz", "skip the intro of the book", "tell me a joke about alarms", "Call 2 clients at 15:00", "remind me to call mom",
    "разбуди меня когда рассветёт", "как работает будильник?", "что такое пауза в музыке", "разбуди меня в 7 и приготовь кофе", "поставь будильник", "таймер", "таймер на 0 минут", "как выбрать таймер на 25 минут", "включи свет", "следующий", "пауза в разговоре была долгой",
    "məni oyat", "həyəcan saatı necə işləyir?", "taymer nədir", "taymer qur", "musiqidə pauza nədir", "məni saat 7-də oyat və çay hazırla", "25 dəqiqə", "saat neçədir", "mahnı oxu mənə",
    "продолжай", "продолжи", "играй", "воспроизведи", "davam et", "oxut", "", "   ", "?", "wake me at 7?", "a".repeat(200),
  ];
  for (const t of no) expect([t, parseCommand(t)]).toEqual([t, null]);
});
test("the fixed example and chip texts: examples are commands, chips are questions", () => {
  expect(parseCommand("Timer for 25 minutes")).toEqual(tm(25));
  expect(parseCommand("Wake me at 7")).toEqual(a(7));
  expect(parseCommand("What is a VPN, in two lines?")).toBeNull();
});

test("the alarm time: the next 7:00, or the day the text said", () => {
  const at = (h: number, m = 0, y = 2026, mo = 11, d = 24) => new Date(y, mo, d, h, m, 0, 0).getTime();
  const now = at(6, 30);
  expect(alarmAt({ h: 7, min: 0, tomorrow: false }, now)).toBe(at(7)); // not yet 7:00: today, never 19:00
  expect(alarmAt({ h: 7, min: 0, tomorrow: false }, at(7, 0))).toBe(at(7, 0, 2026, 11, 25)); // exactly 7:00 is past
  expect(alarmAt({ h: 7, min: 0, tomorrow: false }, at(8))).toBe(at(7, 0, 2026, 11, 25));
  expect(alarmAt({ h: 7, min: 0, tomorrow: true }, now)).toBe(at(7, 0, 2026, 11, 25));
  expect(alarmAt({ h: 19, min: 0, tomorrow: false }, now)).toBe(at(19));
  expect(dayOf(at(7), now)).toBe("Today");
  expect(dayOf(at(7, 0, 2026, 11, 25), now)).toBe("Tomorrow");
  expect(dayOf(at(7, 0, 2026, 11, 31), now)).toMatch(/\d/);
  expect(alarmAt({ h: 7, min: 0, tomorrow: false }, at(6, 30, 2026, 2, 28))).toBe(at(7, 0, 2026, 2, 28)); // a date change is plain wall-clock time
});
test("Change steps", () => {
  expect(bump(a(7, 0), "h", 1)).toEqual(a(8, 0));
  expect(bump(a(23, 0), "h", 1)).toEqual(a(0, 0));
  expect(bump(a(0, 0), "h", -1)).toEqual(a(23, 0));
  expect(bump(a(7, 0), "min", 1)).toEqual(a(7, 5));
  expect(bump(a(7, 7), "min", 1)).toEqual(a(7, 10));
  expect(bump(a(7, 55), "min", 1)).toEqual(a(7, 0));
  expect(bump(a(7, 0), "min", -1)).toEqual(a(7, 55));
  expect(bump(tm(25), "min", 1)).toEqual(tm(30));
  expect(bump(tm(5), "min", -1)).toEqual(tm(4));
  expect(bump(tm(1), "min", -1)).toEqual({ kind: "timer", minutes: 0, secs: 55 });
  expect(bump(tm(1440), "min", 1)).toEqual(tm(1440));
  expect(bump(tm(10), "min", -1)).toEqual(tm(9));
});
