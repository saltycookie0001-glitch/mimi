import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { alarmAt, bump, dayOf, parseCommand, stepAlarm, type AlarmStep, type Cmd } from "../src/ask-cmd";
import { route } from "../src/ask-route";
import { hourOf } from "../src/ask-time";
import { commit, type Deps } from "../src/ask-act";
import { Chat } from "../src/ask-chat";
import { askCloses } from "../src/ask-util";
import { setPref, te } from "../src/i18n";

const a = (h: number, min = 0, tomorrow = false, today = false): Cmd => ({ kind: "alarm", h, min, tomorrow, ...(today ? { today: true } : {}) });
const tm = (minutes: number, secs?: number): Cmd => ({ kind: "timer", minutes, ...(secs ? { secs } : {}) });
const NOON = new Date(2026, 11, 24, 12, 0).getTime();
const src = (f: string) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8");

test("H1: a notice or a ring only covers Ask; leaving to another panel still closes it", () => {
  expect(askCloses("ask", "notice", true)).toBe(false);
  expect(askCloses("ask", "ring", true)).toBe(false);
  expect(askCloses("notice", "ask", true)).toBe(false);
  expect(askCloses("ring", "notice", true)).toBe(false);
  expect(askCloses("notice", "home", true)).toBe(true); // the notice ended and Ask is not shown again (the island closed)
  expect(askCloses("ring", "idle", true)).toBe(true);
  expect(askCloses("ask", "home", true)).toBe(true);
  expect(askCloses("ask", "settings", true)).toBe(true);
  expect(askCloses("notice", "home", false)).toBe(false); // Ask was not open
  const main = src("src/main.ts");
  expect(main).toContain("askCloses(S.mode, next, ask.active())");
  expect(main).toContain("ask.resume()");
  expect(main).not.toContain('leftAsk = S.mode === "ask" && next !== "ask"'); // the old rule closed Ask on every notice
});

test("H2a: relative, half-hour, number-word, today and second forms in en, ru and az", () => {
  const ok: [string, Cmd][] = [
    ["wake me in 20 minutes", tm(20)], ["set an alarm in 20 minutes", tm(20)], ["remind me in 10 minutes", tm(10)], ["Set a timer for 10", tm(10)], ["timer 10", tm(10)],
    ["30 second timer", tm(0, 30)], ["set timer 30 seconds", tm(0, 30)], ["half hour timer", tm(30)], ["timer for half an hour", tm(30)], ["timer for ten minutes", tm(10)], ["1 and a half hour timer", tm(90)], ["timer 1h30", tm(90)],
    ["wake me at half past 7", a(7, 30)], ["wake me at half past seven", a(7, 30)], ["wake me at quarter to 8", a(7, 45)], ["wake me at seven", a(7)], ["wake me at 7 30", a(7, 30)], ["wake me at 1930", a(19, 30)], ["wake me at 730", a(7, 30)],
    ["wake me today at 7 pm", a(19, 0, false, true)],
    ["разбуди меня через 20 минут", tm(20)], ["поставь будильник через час", tm(60)], ["напомни через 10 минут", tm(10)], ["таймер 10", tm(10)], ["таймер на 30 секунд", tm(0, 30)], ["таймер на 1 час 20 минут", tm(80)], ["поставь таймер на десять минут", tm(10)],
    ["разбуди меня в половине восьмого", a(7, 30)], ["разбуди меня в полвосьмого", a(7, 30)], ["разбуди меня в семь", a(7)], ["разбуди меня в час ночи", a(1)], ["разбуди меня сегодня вечером в 7", a(19, 0, false, true)],
    ["20 dəqiqə sonra oyat", tm(20)], ["məni 20 dəqiqədən sonra oyat", tm(20)], ["20 dəqiqəyə məni oyat", tm(20)], ["1 saat 30 dəqiqə taymer", tm(90)], ["bir saat yarım taymer", tm(90)], ["taymer 10", tm(10)], ["30 saniyəlik taymer", tm(0, 30)],
    ["məni saat yeddidə oyat", a(7)], ["mənə 7-də zəng qoy", a(7)], ["məni bu axşam 7-də oyat", a(19)], ["saat 7-də məni oyat", a(7)],
  ];
  for (const [t, c] of ok) expect([t, parseCommand(t)]).toEqual([t, c]);
});

test("H2a: today with a time that is over is a local card, never moved to tomorrow", () => {
  expect(route("wake me today at 7", NOON)).toEqual({ local: "past" });
  expect(route("разбуди меня сегодня в 7", NOON)).toEqual({ local: "past" });
  expect(route("wake me today at 7 pm", NOON)).toEqual({ cmd: a(19, 0, false, true) });
});

test("H2b: a repeat or a reminder text is never dropped silently: a local card", () => {
  for (const t of ["wake me at 7 every day", "alarm at 7 every day", "wake me up at 7 on Monday", "set an alarm for 7 on weekdays", "разбуди меня в 7 каждый день", "разбуди меня в 7 по будням", "məni hər gün saat 7-də oyat"]) expect([t, route(t, NOON)]).toEqual([t, { local: "repeat" }]);
  for (const t of ["remind me to call mom", "remind me in 10 minutes to call mom", "remind me at 7 to take the pills", "напомни позвонить маме", "напомни через 10 минут позвонить маме"]) expect([t, route(t, NOON)]).toEqual([t, { local: "text" }]);
  for (const t of ["wake me at 7 every day", "remind me to call mom"]) expect(parseCommand(t)).toBeNull();
});

test("H2c: text that looks like a command but cannot be set is a local card; clear questions go to the AI", () => {
  for (const t of ["set an alarm", "wake me when september ends", "alarm 7 days", "wake me tomorrow", "timer for 1:30", "wake me at 24", "wake me at 6 at night", "set an alarm for tonight at 13", "таймер", "поставь будильник", "разбуди меня в 6 ночи", "məni oyat", "taymer qur", "saat yarım taymer"])
    expect([t, route(t, NOON)]).toEqual([t, { local: "unparsed" }]);
  for (const t of ["how do I set a timer in python?", "what is an alarm clock", "how do alarm clocks work", "alarm clocks are loud", "egg timer", "a kitchen timer", "taymer 20 dəqiqə nə qədərdir", "həyəcan saatı necə işləyir", "как работает будильник", "what time is it", "tell me a joke about alarms", "write me a python timer", "play some jazz", "volume up", "stop", "next", "cancel the alarm?", "set a timer in python"])
    expect([t, route(t, NOON)]).toEqual([t, null]);
  expect(route("wake me at 7", NOON)).toEqual({ cmd: a(7) });
  expect(route("pause", NOON)).toEqual({ cmd: { kind: "music", action: "pause" } });
});

test("N1b: undo, cancel and make it 8 are about the card only right after a Done alarm or timer, and only when the rest is a clock time", () => {
  for (const t of ["undo", "cancel", "cancel it", "make it 8", "change it to 8", "make it 7:30 pm", "отмени", "сделай его на 8", "ləğv et", "bunu 8-ə dəyiş"]) {
    expect([t, route(t, NOON, true)]).toEqual([t, { local: "change" }]);
    expect([t, route(t, NOON, false)]).toEqual([t, null]); // no Done card: a normal text
  }
  for (const t of ["make it 2 lines", "change it to 3 sentences", "make it rhyme in 4 lines", "make it shorter", "сделай это в 2 предложениях", "bunu 3 sətir et", "cancel the plan for tomorrow"])
    for (const after of [true, false]) expect([t, after, route(t, NOON, after)]).toEqual([t, after, null]);
});

test("N1c: reminder words without a time, and alarm words in a coding question, go to the AI", () => {
  for (const q of ["напомни столицу Перу", "напомни рецепт блинов", "remind me the capital of Peru", "create a timer in React", "таймер на Python", "Hamletin məzmununu xatırlat", "поставь таймер на Python", "set an alarm in python"])
    expect([q, route(q, NOON)]).toEqual([q, null]);
  for (const q of ["remind me to call mom", "напомни позвонить маме", "remind me at 7 to take the pills"]) expect([q, route(q, NOON)]).toEqual([q, { local: "text" }]);
});

test("N3: polite starts, a final ?, and the time first reach only the exact parser", () => {
  const ok: [string, Cmd][] = [
    ["can you set a timer for 10 minutes", tm(10)], ["Could you wake me at 7?", a(7)], ["wake me at 7?", a(7)], ["can you wake me up in 20 minutes", tm(20)], ["please can you set a timer for 5 minutes", tm(5)],
    ["in 20 minutes wake me", tm(20)], ["tomorrow at 7 wake me", a(7, 0, true)], ["can you pause", { kind: "music", action: "pause" }],
    ["можешь поставить будильник на 7", a(7)], ["ты можешь поставить таймер на 10 минут", tm(10)], ["завтра в 7 разбуди меня", a(7, 0, true)], ["через 20 минут разбуди меня", tm(20)], ["разбуди меня в 7?", a(7)],
    ["məni saat 7-də oyada bilərsən?", a(7)], ["20 dəqiqə sonra oyada bilərsiniz", tm(20)],
  ];
  for (const [t, c] of ok) expect([t, route(t, NOON)]).toEqual([t, { cmd: c }]);
  for (const q of ["how do I set a timer for 10 minutes?", "what is a timer for 10 minutes?", "why can't you wake me at 7", "can you explain alarms", "can you set a timer in python", "pause?", "can you pause the music?", "how do I wake me at 7"]) expect([q, route(q, NOON)]).toEqual([q, null]);
});

test("N3: stop and remove words give the honest local card that points to Alarms", () => {
  for (const t of ["kill the timer", "stop the timer", "cancel the alarm", "delete that alarm", "turn off the alarm", "убери будильник", "останови таймер", "отмени будильник", "taymeri dayandır", "zəngli saatı söndür", "taymeri ləğv et"]) {
    expect([t, route(t, NOON, false)]).toEqual([t, { local: "stop" }]);
    expect([t, route(t, NOON, true)]).toEqual([t, { local: "stop" }]);
  }
});

test("H2c: a local card is in the turns but never in the history for the AI", () => {
  const c = new Chat();
  const { id } = c.addQa("hello"); c.end(id, "done", "hi", "");
  c.addLocal("make it 8", "change");
  expect(c.history()).toEqual([{ role: "user", text: "hello" }, { role: "assistant", text: "hi" }]);
  expect(c.addQa("why?").history.length).toBe(2);
});

test("M1: a Tomorrow card left open past midnight saves exactly the time it shows", async () => {
  const c = a(7, 0, true);
  const shown = alarmAt(c, new Date(2026, 11, 24, 23, 59).getTime()); // 25 Dec 07:00
  const at = new Date(2026, 11, 25, 7, 0).getTime();
  expect(shown).toBe(at);
  let saved = 0;
  const dep = (now: number): Deps => ({ invoke: (async (_c: string, args: { at: number }) => { saved = args.at; return { id: "m1", at: args.at }; }) as Deps["invoke"], now: () => now, media: () => null, sleep: async () => {} });
  const after = new Date(2026, 11, 25, 0, 1).getTime();
  const r = await commit(dep(after), c, shown, "Alarm");
  expect(r).toEqual({ ok: true, id: "m1", at });
  expect(saved).toBe(at); // the old code saved 26 Dec 07:00
  expect(dayOf(shown, new Date(2026, 11, 24, 23, 59).getTime())).not.toBe(dayOf(shown, after)); // the label changes with the day ("Tomorrow" -> "Today")
  expect(dayOf(shown, after)).toBe(dayOf(after, after));
  const late = await commit(dep(new Date(2026, 11, 25, 7, 0, 1).getTime()), c, shown, "Alarm"); // the shown time has passed: nothing is saved
  expect("stale" in late && late.stale).toBe(new Date(2026, 11, 26, 7, 0).getTime());
});

test("M2: the hours of the night", () => {
  const h = (n: number, part: "morning" | "afternoon" | "evening" | "tonight" | "night") => hourOf(n, 0, "", part)?.h ?? null;
  expect([h(12, "tonight"), h(1, "tonight"), h(4, "tonight"), h(5, "tonight"), h(9, "tonight")]).toEqual([0, 1, 4, 17, 21]);
  expect([h(12, "evening"), h(7, "evening"), h(1, "evening")]).toEqual([0, 19, null]);
  expect([h(12, "night"), h(1, "night"), h(5, "night"), h(6, "night"), h(8, "night"), h(11, "night")]).toEqual([0, 1, 5, null, null, 23]);
  for (const [t, c] of [["tonight at 12", a(0)], ["wake me tonight at 1", a(1)], ["wake me at 12 tonight", a(0)], ["разбуди меня в 12 вечера", a(0)], ["разбуди меня в 12 ночи", a(0)], ["məni axşam 12-də oyat", a(0)], ["məni gecə 12-də oyat", a(0)]] as [string, Cmd][]) {
    const t2 = t === "tonight at 12" ? "set an alarm for tonight at 12" : t;
    expect([t2, parseCommand(t2)]).toEqual([t2, c]);
  }
  for (const t of ["разбуди меня в 6 ночи", "разбуди меня в 7 ночи", "разбуди меня в 8 ночи", "wake me at 6 at night"]) expect([t, parseCommand(t)]).toEqual([t, null]);
  expect(alarmAt({ h: 0, min: 0, tomorrow: false }, new Date(2026, 11, 24, 22, 0).getTime())).toBe(new Date(2026, 11, 25, 0, 0).getTime()); // the coming night
});

test("timers in seconds: the stepper uses 5 s steps; a minute timer keeps its old steps", () => {
  expect(bump(tm(0, 30), "min", 1)).toEqual(tm(0, 35));
  expect(bump(tm(0, 55), "min", 1)).toEqual(tm(1));
  expect(bump(tm(0, 5), "min", -1)).toEqual(tm(0, 5));
  expect(bump(tm(25), "min", 1)).toEqual(tm(30));
  expect(bump(tm(5), "min", -1)).toEqual(tm(4));
});

test("the hint texts of the local cards and the examples parse as commands", () => {
  for (const t of ["Wake me at 7", "Wake me in 20 minutes", "Timer for 25 minutes", "Remind me in 10 minutes", "Разбуди меня в 7", "Разбуди меня через 20 минут", "Таймер на 25 минут", "Напомни через 10 минут", "Məni saat 7-də oyat", "20 dəqiqə sonra oyat", "25 dəqiqəlik taymer", "10 dəqiqə sonra oyat"])
    expect([t, parseCommand(t)?.kind]).not.toEqual([t, undefined]);
});

test("L4: the alarm errors and the setup error have Russian and Azerbaijani text", () => {
  const errs = ["The alarm was not saved.", "The alarm was not removed.", "The setup changed. Ask again.", "That time has passed."];
  try {
    for (const l of ["ru", "az"] as const) {
      setPref(l);
      for (const e of errs) expect([l, e, te(e) !== e && te(e).length > 3]).toEqual([l, e, true]);
    }
    setPref("en");
    for (const e of errs) expect(te(e)).toBe(e);
  } finally { setPref("en"); }
});

test("L1 and L2 wiring: a question carries the setup number; a save has its own token; the card cannot be changed while it saves", () => {
  const ask = src("src/ask.ts"), view = src("src/ask-view.ts");
  expect(ask).toContain('invoke("ask_start", { id, prompt: q, history, setup })');
  expect(ask).toContain("const mine = saving === tok");
  expect(ask).not.toMatch(/\bacting = /); // the old flag that a late result of an older save reset
  expect(view).toContain("ch.disabled = cn.disabled = s.acting");
  expect(view).not.toContain("ak-stop2");
});

test("review round 2: chat follow-ups and plain questions are not captured as commands", () => {
  for (const q of ["make it shorter", "make it more formal", "change it to a table", "make me laugh", "make me a poem about cats", "create me a logo idea", "start me a story", "delete me from the list", "set me free lyrics", "undo a git commit", "wake on lan setup", "make it 2 lines", "change it to 3 sentences", "make it rhyme in 4 lines", "сделай это в 2 предложениях", "bunu 3 sətir et",
    "timer function in javascript", "alarm bells meaning", "remind me what a VPN is", "remind me why the sky is blue", "set me up with a good morning routine", "сделай это короче", "напомни мне что такое VPN", "bunu sadə izah et", "taymer funksiyası javascript", "mənə zəng qoy"])
    expect([q, route(q, NOON)]).toEqual([q, null]);
  expect(route("make it 8", NOON, true)).toEqual({ local: "change" });
  expect(route("сделай его на 8", NOON, true)).toEqual({ local: "change" });
});

test("review round 2: contradictions and ambiguous forms are refused", () => {
  for (const q of ["wake me at 11 am at night", "wake me tomorrow at midnight", "set an alarm for midnight tomorrow", "timer 1,000 seconds"]) expect([q, parseCommand(q)]).toEqual([q, null]);
  expect(parseCommand("wake me at 3 am at night")).toEqual(a(3));
  expect(parseCommand("wake me at 11 pm at night")).toEqual(a(23));
  expect(parseCommand("set an alarm for midnight")).toEqual(a(0));
});

test("N4: minus takes a 1:30 timer below 1:05, down to 5 s, and plus climbs back", () => {
  let c: Cmd = tm(1, 30);
  const seen: string[] = [];
  for (let i = 0; i < 20; i++) { c = bump(c, "min", -1); seen.push(c.kind === "timer" ? `${c.minutes}:${c.secs ?? 0}` : "?"); }
  expect(seen.slice(0, 8)).toEqual(["1:25", "1:20", "1:15", "1:10", "1:5", "1:0", "0:55", "0:50"]);
  expect(seen[seen.length - 1]).toBe("0:5"); // the floor is 5 s
  expect(bump(tm(0, 55), "min", 1)).toEqual(tm(1));
  expect(bump(tm(1), "min", -1)).toEqual(tm(0, 55));
  expect(bump(tm(1), "min", 1)).toEqual(tm(2));
  expect(bump(tm(5, 30), "min", -1)).toEqual(tm(5, 25));
});

test("N2: Change on an alarm card keeps its date; midnight is crossed by absolute time", () => {
  const at = (d: number, h: number, m = 0) => new Date(2026, 11, d, h, m).getTime();
  const sa = (shown: number, f: "h" | "min", d: 1 | -1, now: number) => { const r = stepAlarm({ base: shown, off: 0 }, f, d, now); const x = new Date(r.at); return [x.getDate(), x.getHours(), x.getMinutes(), r.cmd.kind === "alarm" && r.cmd.tomorrow]; };
  // a Tomorrow 07:00 card (shown 24 Dec) opened at 23:50, now it is 00:10 on the 25th: 07:00 on the 25th is TODAY now
  expect(sa(at(25, 7), "h", 1, at(25, 0, 10))).toEqual([25, 8, 0, false]);
  expect(sa(at(25, 7), "min", 1, at(25, 0, 10))).toEqual([25, 7, 5, false]);
  expect(sa(at(25, 7), "h", -1, at(24, 20))).toEqual([25, 6, 0, true]); // still tomorrow
  expect(sa(at(24, 23), "h", 1, at(24, 20))).toEqual([25, 0, 0, true]); // 23:00 + 1 h is 00:00 of the next day
  expect(sa(at(24, 23, 58), "min", 1, at(24, 20))).toEqual([25, 0, 0, true]);
  expect(sa(at(25, 0, 0), "h", -1, at(24, 20))).toEqual([24, 23, 0, false]); // back over midnight
  expect(sa(at(25, 0, 0), "min", -1, at(24, 20))).toEqual([24, 23, 55, false]);
  expect(sa(at(24, 9), "h", -1, at(24, 8, 30))).toEqual([25, 8, 0, true]); // 08:00 is over: a day later
  expect(sa(at(24, 9), "min", -1, at(24, 8, 57))).toEqual([25, 8, 55, true]); // 08:55 is over too
  expect(sa(at(24, 9), "min", -1, at(24, 8, 40))).toEqual([24, 8, 55, false]); // still ahead: today
});

test("N1a/N4b: the wiring: Ask the AI key, no second route(), Esc updates the screen-reader line", async () => {
  const ask = await Bun.file(new URL("../src/ask.ts", import.meta.url)).text();
  const view = await Bun.file(new URL("../src/ask-view.ts", import.meta.url)).text();
  expect(view).toMatch(/"askai"/);
  expect(view).toMatch(/tr\.sent/);
  expect(ask).toMatch(/function askAi\(\)[\s\S]*?tr\.sent = true;[\s\S]*?sendQuestion\(tr\.q\)/);
  expect(ask).not.toMatch(/function askAi\(\)[\s\S]{0,400}route\(/);
  expect(ask).toMatch(/say\(tr\.msg\); redraw\(\)/);
  expect(ask).toMatch(/say\(cardLine\(tr\)\)/);
  expect(ask).toMatch(/stepAlarm\(s, field, dir/);
});

test("P1: music after a polite start only for a direct request", () => {
  for (const q of ["let's skip", "let's play", "I want to play", "I need to pause", "i want you to pause", "давай включим", "я хочу пауза", "мне нужно пауза"]) expect([q, route(q, NOON)]).toEqual([q, null]);
  for (const q of ["can you pause", "could you skip", "можешь поставить на паузу", "hey mimi, pause", "please pause"]) expect([q, route(q, NOON)?.hasOwnProperty("cmd")]).toEqual([q, true]);
  expect(route("let's set a timer for 10 minutes", NOON)).toEqual({ cmd: tm(10) });
});

test("P4: greeting and a closing please", () => {
  expect(route("hey mimi, can you set a 5 minute timer?", NOON)).toEqual({ cmd: tm(5) });
  expect(route("в 7 вечера разбуди меня, пожалуйста", NOON)).toEqual({ cmd: a(19) });
  expect(route("wake me at 7, please", NOON)).toEqual({ cmd: a(7) });
  expect(route("hi mimi wake me at 7 please?", NOON)).toEqual({ cmd: a(7) });
  expect(route("məni saat 7-də oyat, zəhmət olmasa", NOON)).toEqual({ cmd: a(7) });
  expect(route("hey mimi, what is a VPN?", NOON)).toBeNull();
});

test("P5: stop words with a time or a clause still give the local stop card", () => {
  for (const q of ["cancel my 7 am alarm", "delete the alarm I set", "can you cancel my alarm", "remove my 7:30 alarm please", "отмени мой будильник на 7", "удали будильник, который я поставил", "7 saatlı zəngli saatı ləğv et"])
    expect([q, route(q, NOON, false)]).toEqual([q, { local: "stop" }]);
  for (const q of ["how do I cancel an alarm", "cancel the plan for tomorrow", "delete the timer in my python script", "stop the timer from firing in react", "what does cancel alarm do?"])
    expect([q, route(q, NOON, false)]).toEqual([q, null]);
});

test("P2: Ask the AI is blocked while a confirm card waits", async () => {
  const ask = await Bun.file(new URL("../src/ask.ts", import.meta.url)).text(), view = await Bun.file(new URL("../src/ask-view.ts", import.meta.url)).text();
  expect(ask).toMatch(/function askAi\(\)[\s\S]*?st === "confirm"[\s\S]*?return;/);
  expect(view).toMatch(/b\.disabled = [^\n]*st === "confirm"/);
});

// ---- Change on an alarm card: one total offset from the ORIGINAL time ----
const L = (d: number, h: number, m = 0, s = 0) => new Date(2026, 11, d, h, m, s).getTime();
const card = (h: number, min: number, tomorrow: boolean, now: number): AlarmStep => ({ base: alarmAt({ h, min, tomorrow }, now), off: 0 });
const run = (s: AlarmStep, steps: ["h" | "min", 1 | -1][], now: number) => { let r: ReturnType<typeof stepAlarm> | null = null; for (const [f, d] of steps) { r = stepAlarm(r ?? s, f, d, now); } return r!; };
const dmy = (x: number) => { const d = new Date(x); return [d.getDate(), d.getHours(), d.getMinutes()]; };

test("N2b: 'tomorrow at 8' at 08:02 stays tomorrow after a step; 'завтра в 7' at 07:30 + 1 h is tomorrow 08:00", () => {
  const now = L(24, 8, 2);
  const r = run(card(8, 0, true, now), [["min", 1]], now);
  expect(dmy(r.at)).toEqual([25, 8, 5]);
  expect(r.cmd).toEqual({ kind: "alarm", h: 8, min: 5, tomorrow: true });
  const n2 = L(24, 7, 30), r2 = run(card(7, 0, true, n2), [["h", 1]], n2);
  expect(dmy(r2.at)).toEqual([25, 8, 0]);
  expect(r2.cmd).toMatchObject({ tomorrow: true });
});

test("P3: 10:30, '11:00 today', -1 h then +1 h is today 11:00; a Tomorrow 21:00 card keeps its date", () => {
  const now = L(24, 10, 30), s = card(11, 0, false, now);
  const down = run(s, [["h", -1]], now), up = run(s, [["h", -1], ["h", 1]], now);
  expect(dmy(down.at)).toEqual([25, 10, 0]); // 10:00 is over: tomorrow
  expect(dmy(up.at)).toEqual([24, 11, 0]);
  expect(up.cmd).toEqual({ kind: "alarm", h: 11, min: 0, tomorrow: false });
  expect(dmy(run(s, [["min", -1], ["min", 1]], now).at)).toEqual([24, 11, 0]);
  const n2 = L(24, 20), tom = card(21, 0, true, n2);
  expect(dmy(run(tom, [["h", 1]], n2).at)).toEqual([25, 22, 0]);
  expect(dmy(run(tom, [["h", -1], ["h", -1]], n2).at)).toEqual([25, 19, 0]);
});

test("N2c: a card opened at 23:59 and stepped at 00:01 crosses midnight correctly", () => {
  const open = L(24, 23, 59);
  const seven = card(7, 0, false, open); // 07:00 on the 25th
  const now = L(25, 0, 1); // the card stayed open
  expect(dmy(run(seven, [["h", 1]], now).at)).toEqual([25, 8, 0]);
  expect(run(seven, [["h", 1]], now).cmd).toMatchObject({ tomorrow: false }); // it is the 25th, today
  const late = card(0, 1, false, open); // 00:01 on the 25th, seconds before it rings
  expect(dmy(run(late, [["min", 1]], open).at)).toEqual([25, 0, 5]);
  expect(dmy(run(late, [["min", 1]], now).at)).toEqual([25, 0, 5]);
  expect(dmy(run(late, [["min", -1]], now).at)).toEqual([26, 0, 0]); // 00:00 is over: the next day
});

test("Change steps, property: always ahead, a step back undoes a step, 'tomorrow' never falls back to today", () => {
  let seed = 123456789;
  const rnd = (n: number) => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed % n; };
  const day0 = L(24, 0).valueOf();
  for (let i = 0; i < 4000; i++) {
    const now = day0 + rnd(3 * 24 * 3600) * 1000, h = rnd(24), min = rnd(12) * 5, tomorrow = rnd(2) === 1;
    const s0 = card(h, min, tomorrow, now);
    const steps: ["h" | "min", 1 | -1][] = Array.from({ length: 1 + rnd(8) }, () => [rnd(2) ? "h" : "min", rnd(2) ? 1 : -1]);
    const tomorrowStart = new Date(new Date(now).setHours(24, 0, 0, 0)).getTime();
    let s: AlarmStep = s0, r!: ReturnType<typeof stepAlarm>;
    for (const [f, d] of steps) {
      r = stepAlarm(s, f, d, now); s = r;
      expect(r.at).toBeGreaterThan(now);
      // "tomorrow" stays tomorrow, unless the user stepped back across midnight (original + offset before tomorrow 00:00)
      if (tomorrow && s.base + s.off * 60000 >= tomorrowStart) expect(r.at).toBeGreaterThanOrEqual(tomorrowStart);
    }
    for (const [f, d] of [...steps].reverse()) { r = stepAlarm(s, f, -d as 1 | -1, now); s = r; } // the same steps backwards
    expect([i, r.at]).toEqual([i, s0.base]);
  }
});

test("P6: 'можешь отменить будильник' is the local stop card", () => {
  for (const q of ["можешь отменить будильник", "можешь убрать таймер", "можешь выключить будильник"]) expect([q, route(q, NOON)]).toEqual([q, { local: "stop" }]);
  expect(route("можешь отменить", NOON)).toBeNull();
});
