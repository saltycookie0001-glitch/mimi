// Ask Mimi: the conversation in memory (never on disk, never logged). Pure and DOM-free, so bun tests it.
// One request may write at a time: its id is in `run`. A chunk or an end with another id (an old, stopped request) is dropped.
import type { Cmd, Local } from "./ask-cmd";

export type Hist = { role: "user" | "assistant"; text: string };
export type QaState = "wait" | "live" | "done" | "stopped" | "cut" | "error";
export type ActState = "confirm" | "done" | "undone" | "canceled" | "failed";
export type QaTurn = { kind: "qa"; q: string; a: string; st: QaState; err: string };
export type ActTurn = { kind: "act"; q: string; cmd: Cmd; st: ActState; shownAt: number; msg: string; made: { id: string; at: number } | null; edit: boolean; warn: string; gone: boolean }; // gone: the alarm left the list (it rang, or was removed elsewhere); the card is no longer active
/** A text that looks like a command but could not be set: a local card says so (never the AI). */
export type LocalTurn = { kind: "local"; q: string; why: Local; sent: boolean }; // sent: "Ask the AI" was tapped (once)
export type Turn = QaTurn | ActTurn | LocalTurn;

/** The first n UTF-16 units, without a lone half of an emoji at the end (Rust would refuse it). */
export const cut = (s: string, n: number) => (s.length <= n ? s : s.slice(0, n).replace(/[\ud800-\udbff]$/, ""));
export const MAX_TURNS = 12; // the dots must fit the card
export const HIST_TURNS = 3; // earlier turns that go with a follow-up
export const ANSWER_MAX = 800; // the same cap as Rust (net.rs)

export class Chat {
  turns: Turn[] = [];
  /** The turn on show (an index); -1 = the newest. */
  view = -1;
  /** The id of the request that may still write ("" = none). */
  run = "";
  private n = 0;
  private readonly salt = Math.random().toString(36).slice(2, 8);

  /** A new id: unique for this page load, so an event from before a reload never matches. */
  nextId = () => `${this.salt}-${++this.n}`;

  private push(t: Turn) {
    // A confirm card that was never tapped is dropped: nothing was saved, and an old card must not be tapped later.
    for (const o of this.turns) if (o.kind === "act" && o.st === "confirm") { o.st = "canceled"; o.edit = false; }
    this.turns.push(t);
    if (this.turns.length > MAX_TURNS) this.turns.shift();
    this.view = -1;
  }
  /** Index on show. */
  get at() { return this.view < 0 || this.view >= this.turns.length ? this.turns.length - 1 : this.view; }
  get last(): Turn | undefined { return this.turns[this.turns.length - 1]; }
  /** True while a request may still write. */
  get busy() { return this.run !== ""; }

  /** A question for the AI. Returns the request id and the history to send (the new turn is not in it). */
  addQa(q: string): { id: string; history: Hist[] } {
    const history = this.history();
    const id = this.nextId();
    this.push({ kind: "qa", q, a: "", st: "wait", err: "" });
    this.run = id;
    return { id, history };
  }
  /** A command (never sent to the AI). */
  addAct(q: string, cmd: Cmd, st: ActState, shownAt = 0, msg = ""): ActTurn {
    const t: ActTurn = { kind: "act", q, cmd, st, shownAt, msg, made: null, edit: false, warn: "", gone: false };
    this.push(t);
    return t;
  }

  /** Text that looks like a command but cannot be set exactly: nothing was set, and the AI does not see it. */
  addLocal(q: string, why: Local): LocalTurn {
    const t: LocalTurn = { kind: "local", q, why, sent: false };
    this.push(t);
    return t;
  }

  private live(id: string): (Turn & { kind: "qa" }) | null {
    const t = this.last;
    return id !== "" && id === this.run && t?.kind === "qa" && (t.st === "wait" || t.st === "live") ? t : null;
  }
  /** Text from the stream. false = dropped (not the running request). */
  chunk(id: string, text: string): boolean {
    const t = this.live(id);
    if (!t) return false;
    t.a = cut(t.a + text, ANSWER_MAX);
    t.st = "live";
    return true;
  }
  /** The request ended. text: the final answer from Rust (it replaces the streamed text). */
  end(id: string, state: "done" | "stopped" | "error", text: string, err: string): boolean {
    const t = this.live(id);
    if (!t) return false;
    this.run = "";
    if (text) t.a = cut(text, ANSWER_MAX);
    if (state === "error") { t.err = err; t.st = t.a ? "cut" : "error"; } else t.st = state === "stopped" ? "stopped" : t.a ? "done" : "error";
    if (t.st === "error" && !t.err) t.err = "empty";
    return true;
  }
  /** Stop, Esc, a new question: keeps the text so far, marks it. Returns the id to cancel in Rust ("" = nothing ran). */
  stop(): string {
    const id = this.run, t = this.last;
    this.run = "";
    if (id && t?.kind === "qa" && (t.st === "wait" || t.st === "live")) t.st = "stopped";
    return id;
  }
  /** The alarm list changed: a Done card whose alarm is not in it any more (it rang, or it was removed elsewhere) loses its Undo key. Returns true when a card changed. */
  dropGone(ids: ReadonlySet<string>): boolean {
    let any = false;
    for (const t of this.turns) if (t.kind === "act" && t.st === "done" && t.made && !ids.has(t.made.id)) { t.made = null; t.gone = true; any = true; }
    return any;
  }
  /** The panel closed, or the address, model or key changed: nothing is kept. Returns the id to cancel. */
  close(): string {
    const id = this.run;
    this.run = "";
    this.turns = [];
    this.view = -1;
    return id;
  }
  /** The last turns that have an answer, as the AI sees them. A command, an error and an unanswered question are not in it. */
  history(): Hist[] {
    const out: Hist[] = [];
    for (const t of this.turns.filter((x) => x.kind === "qa" && (x.st === "done" || x.st === "stopped" || x.st === "cut") && x.a.trim()).slice(-HIST_TURNS))
      if (t.kind === "qa") out.push({ role: "user", text: t.q }, { role: "assistant", text: t.a });
    return out;
  }
}
