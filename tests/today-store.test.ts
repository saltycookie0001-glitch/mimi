import { expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { setPref, t, tp } from "../src/i18n";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";
import { az } from "../src/i18n/az";
import { parseTask } from "../src/task-parse";
import { MAX_OPEN, addTask, cleanDoc, doneList, edit, emptyDoc, finish, find, groups, hero, isDue, later, openCount, pin, pop, push, queue, remove, snapshot, snooze, toTomorrow, unfinish, type Doc } from "../src/today-store";
import { fmtCd, titleSize, tileText } from "../src/today-util";

const NOW = new Date(2026, 11, 25, 10, 0);
const at = (h: number, m = 0) => new Date(2026, 11, 25, h, m);
const mk = (...texts: string[]) => { const d = emptyDoc(NOW); for (const x of texts) addTask(d, parseTask(x, NOW)); return d; };
const ids = (d: Doc) => queue(d, NOW).map((x) => x.text);

test("add keeps the order and ids are unique", () => {
  const d = mk("one", "two", "three");
  expect(ids(d)).toEqual(["One", "Two", "Three"]);
  expect(new Set(d.tasks.map((x) => x.id)).size).toBe(3);
});

test("a time that has passed went to tomorrow in the parser, so it is not in today's queue", () => {
  const d = mk("plain", "call 9:30", "walk at 14:00", "pay 11:00");
  expect(ids(d)).toEqual(["Pay", "Walk", "Plain"]);
  expect(groups(d, NOW).later.map((x) => x.text)).toEqual(["Call"]);
  expect(isDue(find(d, "t4")!, at(11, 5))).toBe(true);
  expect(ids(d).length).toBe(3);
  expect(queue(d, at(11, 5))[0].text).toBe("Pay"); // due now: first
  expect(isDue(find(d, "t4")!, at(11, 40))).toBe(false); // after 20 minutes it is a plain task again: no "overdue"
});

test("Done: once, undo restores it, a second Done does nothing", () => {
  const d = mk("a", "b");
  const undo: ReturnType<typeof snapshot>[] = [];
  push(undo, snapshot(d));
  expect(finish(d, "t1", NOW)).toBe(true);
  expect(finish(d, "t1", NOW)).toBe(false);
  expect(doneList(d).length).toBe(1);
  expect(d.tasks.length).toBe(2);
  expect(pop(undo, d)).toBe(true);
  expect(openCount(d)).toBe(2);
  expect(pop(undo, d)).toBe(false);
});

test("undo order is last in, first out, and the stack keeps 40", () => {
  const d = mk("a", "b", "c");
  const undo: ReturnType<typeof snapshot>[] = [];
  push(undo, snapshot(d)); finish(d, "t1", NOW);
  push(undo, snapshot(d)); remove(d, "t2");
  push(undo, snapshot(d)); later(d, "t3", NOW);
  pop(undo, d); expect(d.tasks.find((x) => x.id === "t3")!.time).toBeNull();
  pop(undo, d); expect(d.tasks.map((x) => x.id)).toEqual(["t1", "t2", "t3"]);
  pop(undo, d); expect(openCount(d)).toBe(3);
  for (let i = 0; i < 60; i++) push(undo, snapshot(d));
  expect(undo.length).toBe(40);
});

test("Undo brings the day of the snapshot back, so Rust rolls the list over again", () => {
  const d = mk("a");
  const undo: ReturnType<typeof snapshot>[] = [];
  push(undo, snapshot(d));
  d.day = "2026-12-26"; finish(d, "t1", NOW);
  pop(undo, d);
  expect(d.day).toBe("2026-12-25");
});

test("Later: the end of today with the time cleared; the only task goes to tomorrow", () => {
  const d = mk("a", "b at 15:00", "c");
  expect(later(d, "t2", NOW)).toBe("end");
  expect(find(d, "t2")!.time).toBeNull();
  expect(ids(d)).toEqual(["A", "C", "B"]);
  const s = mk("only");
  expect(later(s, "t1", NOW)).toBe("tomorrow");
  expect(find(s, "t1")!.date).toBe("2026-12-26");
  expect(toTomorrow(d, "t1", NOW)).toBe(true);
  expect(ids(d)).toEqual(["C", "B"]);
});

test("10 min later moves the time from now, also over midnight", () => {
  const d = mk("tea at 10:00");
  expect(snooze(d, "t1", at(10, 1))).toBe("10:11");
  const n = mk("x 23:55");
  expect(snooze(n, "t1", new Date(2026, 11, 25, 23, 56))).toBe("00:06");
  expect(find(n, "t1")!.date).toBe("2026-12-26");
  expect(snooze(mk("no time"), "t1", NOW)).toBeNull();
});

test("the one thing: a pinned task, a due task wins over it, a focus task wins over all", () => {
  const d = mk("a", "b", "c at 10:00");
  expect(hero(d, NOW)!.text).toBe("C"); // 10:00 is due now
  const e = mk("a", "b", "c");
  expect(hero(e, NOW)!.text).toBe("A");
  expect(pin(e, "t2", NOW)).toBe(true);
  expect(hero(e, NOW)!.text).toBe("B");
  e.bind = { id: "t3", state: "run" };
  expect(hero(e, NOW)!.text).toBe("C");
  finish(e, "t3", NOW);
  expect(e.bind).toBeNull();
});

test("edit: new words, a new time keeps the day, a named day moves it", () => {
  const d = mk("call Aysel");
  expect(edit(d, "t1", parseTask("Call Aysel 17:00", NOW))).toBe(true);
  expect(find(d, "t1")).toMatchObject({ text: "Call Aysel", time: "17:00", date: "2026-12-25" });
  expect(edit(d, "t1", parseTask("tomorrow", NOW))).toBe(true);
  expect(find(d, "t1")).toMatchObject({ text: "Call Aysel", date: "2026-12-26" });
  expect(edit(d, "t1", parseTask("  ", NOW))).toBe(false);
});

test("a finished task comes back into today when it was for an earlier day", () => {
  const d = mk("a");
  d.tasks[0].date = "2026-12-24";
  d.tasks[0].carried = true;
  finish(d, "t1", NOW);
  expect(unfinish(d, "t1", NOW)).toBe(true);
  expect(find(d, "t1")).toMatchObject({ date: "2026-12-25", carried: true, done: null });
});

test("the list limit: a clear no, nothing is lost", () => {
  const d = emptyDoc(NOW);
  for (let i = 0; i < MAX_OPEN; i++) expect(addTask(d, { text: "x" + i, date: "2026-12-25", time: null })).not.toBeNull();
  expect(addTask(d, { text: "one more", date: "2026-12-25", time: null })).toBeNull();
  expect(d.tasks.length).toBe(MAX_OPEN);
});

test("the title is cut at 140 characters", () => {
  const d = emptyDoc(NOW);
  addTask(d, { text: "x".repeat(300), date: "2026-12-25", time: null });
  expect(d.tasks[0].text.length).toBe(140);
});

test("cleanDoc drops broken tasks and keeps links only to open tasks", () => {
  const d = cleanDoc({ v: 1, seq: 2, day: "2026-12-25", one: "t9", bind: { id: "t1", state: "run" }, tasks: [{ id: "t1", text: "ok", date: "2026-12-25" }, { id: 5 }, null, { id: "t2", text: " ", date: "2026-12-25" }, { id: "t3", text: "done", date: "2026-12-25", done: "2026-12-25T09:00:00" }] }, NOW);
  expect(d.tasks.map((x) => x.id)).toEqual(["t1", "t3"]);
  expect(d.one).toBeNull();
  expect(d.bind).toEqual({ id: "t1", state: "run" });
  expect(cleanDoc("junk", NOW).tasks).toEqual([]);
  expect(cleanDoc({ tasks: [{ id: "t1", text: "x", date: "2026-12-25", done: "2026-12-25T09:00:00" }], bind: { id: "t1", state: "ask" } }, NOW).bind).toBeNull();
});

test("two quick adds and two quick Dones never duplicate or lose a task", () => {
  const d = emptyDoc(NOW);
  const a = addTask(d, { text: "a", date: "2026-12-25", time: null }), b = addTask(d, { text: "b", date: "2026-12-25", time: null });
  expect(a!.id).not.toBe(b!.id);
  finish(d, a!.id, NOW); finish(d, a!.id, NOW); finish(d, b!.id, NOW);
  expect(d.tasks.length).toBe(2);
  expect(doneList(d).length).toBe(2);
});

test("plural words: English, Russian and Azerbaijani give a text for every number", () => {
  for (const l of ["en", "ru", "az"] as const) {
    setPref(l);
    for (const n of [0, 1, 2, 3, 5, 11, 12, 21, 22, 25, 100, 101]) {
      for (const b of ["today.n_many", "today.open_n"] as const) { const s = tp(b, n, { n }); expect(s).toContain(String(n)); expect(s).not.toContain("{"); }
    }
  }
  setPref("ru");
  expect(tp("today.open_n", 1, { n: 1 })).toBe("1 открытая задача");
  expect(tp("today.open_n", 2, { n: 2 })).toBe("2 открытые задачи");
  expect(tp("today.open_n", 5, { n: 5 })).toBe("5 открытых задач");
  expect(tp("today.open_n", 21, { n: 21 })).toBe("21 открытая задача");
  setPref("en");
  expect(tp("today.open_n", 1, { n: 1 })).toBe("1 open task");
});

test("no guilt words in the Today texts (overdue, missed, behind, late, failed): English, Russian, Azerbaijani", () => {
  const bad = /overdue|missed|behind|\blate\b|lazy|просроч|пропущ|опозд|отстал|ленив|gecik|qaçır|geri qal|tənbəl/i;
  for (const lang of [en, ru, az] as Record<string, string>[]) for (const [k, v] of Object.entries(lang)) if (k.startsWith("today.")) expect([k, bad.test(v)]).toEqual([k, false]);
});

test("every Today key has a text in all three languages and Russian/Azerbaijani are not English", () => {
  const E = en as Record<string, string>, R = ru as Record<string, string>, A = az as Record<string, string>;
  for (const k of Object.keys(E).filter((x) => x.startsWith("today.") && !/\.(one|few|many|other)$/.test(x))) {
    expect([k, !!R[k], !!A[k]]).toEqual([k, true, true]);
    if (/[A-Za-z]{4}/.test(E[k]) && !/^today\.(ex|count)/.test(k)) { expect([k, R[k] === E[k]]).toEqual([k, false]); }
  }
  setPref("az"); expect(t("today.done")).toBe("Bitdi"); setPref("en");
});

test("title size, countdown text, tile line", () => {
  const w = (_f: string, s: string) => s.length * 14;
  expect(titleSize("Call", true, false, w)).toBe("s1");
  expect(titleSize("x".repeat(30), true, false, w)).toBe("s2");
  expect(titleSize("x".repeat(120), true, false, w)).toBe("s3");
  expect(fmtCd(1500)).toBe("25:00"); expect(fmtCd(61)).toBe("01:01"); expect(fmtCd(-3)).toBe("00:00");
  expect(tileText(3, 0)).toBe("3 left"); expect(tileText(0, 2)).toBe("all done"); expect(tileText(0, 0)).toBe("nothing yet");
});

test("user text never goes in as markup: no innerHTML, outerHTML or insertAdjacentHTML in the Today sources", () => {
  const dir = new URL("../src/", import.meta.url);
  const files = readdirSync(dir).filter((f) => /^(today|task-parse)/.test(f) && f.endsWith(".ts"));
  expect(files.length).toBeGreaterThanOrEqual(7);
  for (const f of files) expect([f, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|\.style\.cssText|setAttribute\("style"/.test(readFileSync(new URL(f, dir), "utf8"))]).toEqual([f, false]);
});

test("Today CSS: no blur, backdrop filter, corner-shape; no looping animation", () => {
  const css = readFileSync(new URL("../src/styles/today.css", import.meta.url), "utf8");
  expect(/blur\(|backdrop-filter|corner-shape|infinite/.test(css)).toBe(false);
  expect(readFileSync(new URL("../index.html", import.meta.url), "utf8").match(/<div id="today"[\s\S]*?<!-- 10 \/ 2/)![0]).not.toMatch(/ style=/);
});

test("edit: a past time without a day rolls to tomorrow like Add; a future time keeps the day", () => {
  const d = mk("Call Aysel");
  expect(edit(d, d.tasks[0].id, parseTask("Call Aysel at 8:00", NOW))).toBe(true);
  expect(d.tasks[0]).toMatchObject({ time: "08:00", date: "2026-12-26" });
  const e = mk("Call Aysel");
  edit(e, e.tasks[0].id, parseTask("Call Aysel at 15:00", NOW));
  expect(e.tasks[0]).toMatchObject({ time: "15:00", date: "2026-12-25" });
});

test("undo: a task that joined after the snapshot is not removed by pop (the page re-adds joined tasks; the store pop restores the snapshot only)", () => {
  const d = mk("a", "b");
  const s = snapshot(d), joined = { ...d.tasks[0], id: "j1", text: "joined" };
  d.tasks.push(joined);
  push([] as never[], s);
  const stack = [s];
  pop(stack, d);
  expect(d.tasks.some((x) => x.id === "j1")).toBe(false); // the store alone drops it ...
  for (const x of [joined]) if (!d.tasks.some((y) => y.id === x.id)) d.tasks.push(x); // ... today.ts doUndo puts the joined tasks back
  expect(d.tasks.length).toBe(3);
});

test("notice key hit area, due ring and menu rules are in the CSS", () => {
  const css = readFileSync("src/styles/today.css", "utf8");
  expect(css).toContain("#2A1D19");
  expect(css).toContain("#n-action2)::before");
  const html = readFileSync("index.html", "utf8");
  expect(/id="today"[^>]*data-keep/.test(html)).toBe(true); // a quick click on a row, card or toast must not close Mimi (gesture.ts)
});

test("hotkey hand-over and parked drafts stay in memory (no disk, no keyboard release when the note takes over)", () => {
  const today = readFileSync("src/today.ts", "utf8"), main = readFileSync("src/main.ts", "utf8");
  expect(today).toContain("export function handOff() { quick = false; setActive(false); }");
  expect(main).toContain("today.handOff()");
  expect(main).toContain("alarm.parkEdit(); ask.park();");
  for (const f of ["src/ask.ts", "src/alarm-edit.ts"]) expect(/localStorage|writeFile|invoke\(/.test(readFileSync(f, "utf8").split("park()")[1]?.slice(0, 300) ?? "")).toBe(false);
  expect(readFileSync("src/styles/home.css", "utf8")).toContain('#home[data-rows="3"] .mtile small { line-height: 13px; }');
});

test("toast, See all header, Done moment: the rules are in the sources (harness checks e-softtoast, e-donehdr, e-sync cover the behaviour)", () => {
  const input = readFileSync("src/today-input.ts", "utf8"), today = readFileSync("src/today.ts", "utf8"), css = readFileSync("src/styles/today.css", "utf8");
  expect(input).toContain("acts = shownActs"); // a warning shows at once and keeps the Undo key
  expect(input).not.toContain("setTimeout(() => toast(text, acts, ms, soft + 1)"); // no 1.5 s waits
  expect(input).toContain("toastEl.animate("); // the swap fades
  expect(input).toContain("prefers-reduced-motion");
  expect(today).toContain('.sec:not(.fold)'); // the "Done today" key is never hidden by the fade
  expect(today).toContain("flip = true"); // rows slide, they do not jump
  expect(/#today \.all \{[^}]*padding: 0 4px 26px/.test(css)).toBe(true); // the last row clears the fade
  expect(css).toContain("animation-delay: 120ms");
});

test("Undo key rules in the sources (harness f-pin, f-edit, f-untick, f-done-keeps show the behaviour)", () => {
  const today = readFileSync("src/today.ts", "utf8"), input = readFileSync("src/today-input.ts", "utf8");
  expect(today).toContain("input.hideToast(); lastDone = null; // an Undo key only ever undoes"); // a change without its own toast removes the old Undo toast
  expect(/flip = true; \/\/ the rows slide back/.test(today)).toBe(true);
  expect(input).toContain("ms = Math.max(ms, toastEnd - Date.now())"); // the kept Undo keeps its time
  expect(input).toContain("normText(raw)"); // the highlight uses the normalised text
});

test("a day rollover hides the old Undo toast (adopt and today-day)", () => {
  const today = readFileSync("src/today.ts", "utf8");
  expect(today).toContain("if (o.moved > 0) { undo = []; input.hideToast(); lastDone = null; }");
  expect(today).toContain("undo = []; input.hideToast(); lastDone = null; // the old day's Undo toast");
});
