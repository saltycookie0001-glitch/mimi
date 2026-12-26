import { expect, test } from "bun:test";
import { Chat, ANSWER_MAX, HIST_TURNS, MAX_TURNS, cut } from "../src/ask-chat";
import { commit, music, undo, type Deps, type MediaLite } from "../src/ask-act";
import type { Cmd } from "../src/ask-cmd";

const qa = (c: Chat, q: string, a: string) => { const { id } = c.addQa(q); c.chunk(id, a); c.end(id, "done", a, ""); return id; };

test("chunks of a stopped request never reach the next turn", () => {
  const c = new Chat();
  const old = c.addQa("first").id;
  c.chunk(old, "Hel");
  expect(c.stop()).toBe(old);
  const cur = c.addQa("second").id;
  expect(c.chunk(old, "lo, late")).toBe(false);
  expect(c.end(old, "done", "late answer", "")).toBe(false);
  expect(c.chunk(cur, "Right")).toBe(true);
  expect(c.end(cur, "done", "Right answer", "")).toBe(true);
  const [t1, t2] = c.turns;
  expect(t1.kind === "qa" && [t1.a, t1.st]).toEqual(["Hel", "stopped"]);
  expect(t2.kind === "qa" && [t2.a, t2.st]).toEqual(["Right answer", "done"]);
});
test("a request that ended cannot write again, and an unknown id is dropped", () => {
  const c = new Chat();
  const id = c.addQa("q").id;
  expect(c.chunk("other-1", "x")).toBe(false);
  expect(c.chunk("", "x")).toBe(false);
  expect(c.end(id, "done", "A", "")).toBe(true);
  expect(c.chunk(id, "more")).toBe(false);
  expect(c.end(id, "error", "", "x")).toBe(false);
  expect(c.busy).toBe(false);
});
test("Stop keeps the text so far and marks it; a stop with no text keeps the question", () => {
  const c = new Chat();
  const id = c.addQa("q").id;
  c.chunk(id, "partial text");
  c.stop();
  const t = c.last!;
  expect(t.kind === "qa" && [t.a, t.st]).toEqual(["partial text", "stopped"]);
  const id2 = c.addQa("q2").id;
  expect(c.stop()).toBe(id2);
  expect(c.last!.kind === "qa" && (c.last as { st: string }).st).toBe("stopped");
  expect(c.stop()).toBe(""); // nothing runs: nothing to cancel
});
test("an error in mid-stream keeps the text (cut); an error with no text is an error", () => {
  const c = new Chat();
  const a = c.addQa("q").id; c.chunk(a, "Half an ans");
  c.end(a, "error", "", "Ask Mimi is not available right now.");
  expect((c.last as { st: string; a: string; err: string })).toMatchObject({ st: "cut", a: "Half an ans", err: "Ask Mimi is not available right now." });
  const b = c.addQa("q").id;
  c.end(b, "error", "", "Ask Mimi is not available right now.");
  expect((c.last as { st: string }).st).toBe("error");
});
test("close clears everything and the running id", () => {
  const c = new Chat();
  const id = qa(c, "q1", "a1");
  const r = c.addQa("q2").id;
  expect(c.close()).toBe(r);
  expect(c.turns).toEqual([]);
  expect(c.history()).toEqual([]);
  expect(c.chunk(r, "x")).toBe(false);
  expect(id).not.toBe(r);
});
test("answers are capped at 800 characters", () => {
  const c = new Chat();
  const id = c.addQa("q").id;
  c.chunk(id, "x".repeat(700)); c.chunk(id, "y".repeat(700));
  expect((c.last as { a: string }).a.length).toBe(ANSWER_MAX);
});
test("history: the last 3 answered turns, in order, only user and assistant", () => {
  const c = new Chat();
  for (let i = 1; i <= 5; i++) qa(c, "q" + i, "a" + i);
  const h = c.history();
  expect(h.length).toBe(HIST_TURNS * 2);
  expect(h.map((x) => x.text)).toEqual(["q3", "a3", "q4", "a4", "q5", "a5"]);
  expect(h.every((x) => x.role === "user" || x.role === "assistant")).toBe(true);
  expect(h.map((x) => x.role)).toEqual(["user", "assistant", "user", "assistant", "user", "assistant"]);
});
test("history leaves out commands, errors and unanswered questions; the new question is not in what it sends", () => {
  const c = new Chat();
  qa(c, "q1", "a1");
  c.addAct("wake me at 7", { kind: "alarm", h: 7, min: 0, tomorrow: false }, "done");
  const e = c.addQa("q2").id; c.end(e, "error", "", "x");
  const s = c.addQa("q3").id; c.stop(); void s;
  qa(c, "q4", "a4");
  const sent = c.addQa("q5");
  expect(sent.history.map((x) => x.text)).toEqual(["q1", "a1", "q4", "a4"]);
});
test("a stopped answer with text goes into the history", () => {
  const c = new Chat();
  const id = c.addQa("q").id; c.chunk(id, "part"); c.stop();
  expect(c.history()).toEqual([{ role: "user", text: "q" }, { role: "assistant", text: "part" }]);
});
test("at most 12 turns are kept", () => {
  const c = new Chat();
  for (let i = 0; i < 20; i++) qa(c, "q" + i, "a");
  expect(c.turns.length).toBe(MAX_TURNS);
  expect((c.turns[0] as { q: string }).q).toBe("q8");
});
test("a new turn drops an old confirm card: it can no longer be tapped", () => {
  const c = new Chat();
  const t = c.addAct("wake me at 7", { kind: "alarm", h: 7, min: 0, tomorrow: false }, "confirm", 1);
  c.addQa("something else");
  expect(t.kind === "act" && t.st).toBe("canceled");
});

// ---- actions with a fake app ----
function fake(over: Partial<Deps> = {}, media: MediaLite[] = [null]) {
  let alarms: { id: string; at: number; label: string }[] = [{ id: "other", at: 1_000, label: "Timer" }];
  const calls: [string, unknown][] = [];
  let seq = 0, mi = 0, now = 1_700_000_000_000;
  const d: Deps = {
    now: () => now,
    media: () => media[Math.min(mi, media.length - 1)],
    sleep: async () => { mi++; now += 100; },
    invoke: (async (cmd: string, args?: Record<string, unknown>) => {
      calls.push([cmd, args]);
      if (cmd === "alarm_add") { const a = { id: "m" + ++seq, at: args!.at as number, label: args!.label as string }; alarms.push(a); return a; }
      if (cmd === "alarms_list") return alarms;
      if (cmd === "alarm_delete") { alarms = alarms.filter((x) => x.id !== args!.id); return null; }
      return null;
    }) as Deps["invoke"],
    ...over,
  };
  return { d, calls, list: () => alarms, setNow: (n: number) => { now = n; } };
}
const alarm7: Cmd = { kind: "alarm", h: 7, min: 0, tomorrow: false };

test("a timer rings at the tap plus N minutes, to the millisecond", async () => {
  const f = fake();
  const r = await commit(f.d, { kind: "timer", minutes: 25 }, 0, "Timer");
  expect(r).toMatchObject({ ok: true });
  const add = f.calls.find((c) => c[0] === "alarm_add")![1] as { at: number; label: string; days: number[] };
  expect(add).toEqual({ label: "Timer", at: 1_700_000_000_000 + 25 * 60_000, days: [] });
});
test("an alarm is saved only with the time that was shown; a passed time asks again", async () => {
  const f = fake();
  const now = f.d.now();
  const shown = new Date(now); shown.setHours(7, 0, 0, 0); if (shown.getTime() <= now) shown.setDate(shown.getDate() + 1);
  const ok = await commit(f.d, alarm7, shown.getTime(), "Alarm");
  expect(ok).toMatchObject({ ok: true, at: shown.getTime() });
  f.setNow(shown.getTime() + 1000); // the owner waited past 07:00
  const before = f.list().length;
  const stale = await commit(f.d, alarm7, shown.getTime(), "Alarm");
  expect(stale).toMatchObject({ ok: false });
  expect("stale" in stale && stale.stale).toBeGreaterThan(shown.getTime());
  expect(f.list().length).toBe(before); // nothing was saved
});
test("Undo removes exactly that alarm, not another with the same label or time", async () => {
  const f = fake();
  const first = await commit(f.d, { kind: "timer", minutes: 5 }, 0, "Timer");
  const second = await commit(f.d, { kind: "timer", minutes: 5 }, 0, "Timer");
  if (!first.ok || !second.ok) throw new Error("add failed");
  expect((await undo(f.d, second.id)).ok).toBe(true);
  expect(f.list().map((a) => a.id)).toEqual(["other", first.id]);
  const again = await undo(f.d, second.id);
  expect(again).toMatchObject({ ok: false, gone: true }); // honest: it is not there
  expect(f.list().map((a) => a.id)).toEqual(["other", first.id]);
  expect(f.calls.filter((c) => c[0] === "alarm_delete").map((c) => (c[1] as { id: string }).id)).toEqual([second.id]);
});
test("Undo is an error, not Done, when the alarm stays", async () => {
  const f = fake({ invoke: (async (cmd: string) => (cmd === "alarms_list" ? [{ id: "m1", at: 1 }] : null)) as Deps["invoke"] });
  expect(await undo(f.d, "m1")).toMatchObject({ ok: false, gone: false });
  const g = fake({ invoke: (async () => { throw "boom"; }) as Deps["invoke"] });
  expect(await undo(g.d, "m1")).toMatchObject({ ok: false, error: "boom" });
});
test("a failed save is an error", async () => {
  const f = fake({ invoke: (async () => { throw "That time has passed."; }) as Deps["invoke"] });
  expect(await commit(f.d, { kind: "timer", minutes: 5 }, 0, "Timer")).toEqual({ ok: false, error: "That time has passed." });
  const g = fake({ invoke: (async () => ({})) as Deps["invoke"] });
  expect(await commit(g.d, { kind: "timer", minutes: 5 }, 0, "Timer")).toMatchObject({ ok: false });
});
const song = (title: string, playing: boolean): MediaLite => ({ title, artist: "A", app: "p", playing });
test("music: no player is an error, and nothing is sent", async () => {
  const f = fake({}, [null]);
  expect(await music(f.d, "pause")).toMatchObject({ ok: false, reason: "no_player" });
  expect(f.calls.length).toBe(0);
});
test("music: pause and play wait for the player; a player that does not change is an error", async () => {
  const p = fake({}, [song("s", true), song("s", false)]);
  expect(await music(p.d, "pause")).toEqual({ ok: true, already: false });
  expect(p.calls[0]).toEqual(["media_control", { action: "pause" }]);
  const dead = fake({}, [song("s", true)]);
  expect(await music(dead.d, "pause", 500)).toMatchObject({ ok: false, reason: "no_answer" });
  expect(await music(fake({}, [song("s", false)]).d, "pause")).toEqual({ ok: true, already: true });
  const pl = fake({}, [song("s", false), song("s", true)]);
  expect(await music(pl.d, "play")).toEqual({ ok: true, already: false });
  expect(pl.calls[0]).toEqual(["media_control", { action: "toggle" }]); // the media thread has no "play" key
  expect(await music(fake({}, [song("s", true)]).d, "play")).toEqual({ ok: true, already: true });
});
test("music: next needs another song; a failing invoke is an error", async () => {
  expect(await music(fake({}, [song("a", true), song("b", true)]).d, "next")).toEqual({ ok: true, already: false });
  expect(await music(fake({}, [song("a", true)]).d, "next", 500)).toMatchObject({ ok: false, reason: "no_answer" });
  const bad = fake({ invoke: (async () => { throw "nope"; }) as Deps["invoke"] }, [song("a", true)]);
  expect(await music(bad.d, "prev")).toMatchObject({ ok: false, reason: "error", error: "nope" });
  expect(await music(fake({}, [song("a", true)]).d, "prev")).toEqual({ ok: true, already: false });
});

test("a cut never leaves half an emoji (Rust would refuse the follow-up)", () => {
  const s = "a".repeat(799) + "😀";
  expect(cut(s, 800)).toBe("a".repeat(799));
  expect(cut("abc", 800)).toBe("abc");
  const c = new Chat();
  const { id } = c.addQa("q");
  c.chunk(id, s);
  expect(c.last && c.last.kind === "qa" && c.last.a).toBe("a".repeat(799));
  expect(c.history().every((h) => !/[\ud800-\udbff](?![\udc00-\udfff])/.test(h.text))).toBe(true);
});

test("a Done card loses its Undo key when its alarm is gone, and keeps it while the alarm exists", () => {
  const c = new Chat();
  const alarm: Cmd = { kind: "alarm", h: 7, min: 0, tomorrow: true };
  const a = c.addAct("wake me at 7", alarm, "done"); a.made = { id: "A", at: 1 };
  const b = c.addAct("timer 5", { kind: "timer", minutes: 5 }, "done"); b.made = { id: "B", at: 2 };
  const open = c.addAct("wake me at 8", alarm, "confirm"); // not saved yet: untouched
  expect(c.dropGone(new Set(["A", "B"]))).toBe(false);
  expect([a.made?.id, b.made?.id]).toEqual(["A", "B"]);
  expect(c.dropGone(new Set(["A"]))).toBe(true); // the timer rang
  expect([a.made?.id, b.made]).toEqual(["A", null]);
  expect(c.dropGone(new Set())).toBe(true); // the owner removed the rest
  expect([a.made, open.st]).toEqual([null, "confirm"]);
  expect(c.dropGone(new Set())).toBe(false);
});

test("the page listens to the alarm list and redraws when a card lost its alarm", async () => {
  const ask = await Bun.file(new URL("../src/ask.ts", import.meta.url)).text();
  expect(ask).toMatch(/listen<\{ id: string \}\[\]>\("alarms"[\s\S]*?if \(saving \|\| !Array\.isArray\(payload\)\) return;[\s\S]*?chat\.dropGone\(new Set\(payload\.map\(\(x\) => x\.id\)\)\)\) redraw\(\)/);
  const view = await Bun.file(new URL("../src/ask-view.ts", import.meta.url)).text();
  expect(view).toMatch(/tr\.cmd\.kind !== "music" && tr\.made\) \{ const u = btn\("btn36", t\("ask\.undo"\)/); // no made = no Undo key
});
