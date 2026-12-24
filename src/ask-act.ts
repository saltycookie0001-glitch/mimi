// Ask Mimi: the actions a command starts (alarm, timer, music). The page's invoke is passed in, so bun tests it with a fake.
// Honest results: Done only when the app said so. Undo removes exactly the alarm that was added, found by its id.
import { alarmAt, timerSecs, type Cmd, type MusicAction } from "./ask-cmd";

export type Invoke = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
export type MediaLite = { title: string; artist: string; app: string; playing: boolean } | null;
export type Deps = { invoke: Invoke; now: () => number; media: () => MediaLite; sleep: (ms: number) => Promise<void> };
type AlarmLite = { id: string; at: number };

export type SetResult = { ok: true; id: string; at: number } | { ok: false; stale: number } | { ok: false; error: string };

/** Saves the alarm or timer. Called by the tap on the confirm key. A timer rings at the tap plus its length (no rounding). An alarm saves exactly the time the card shows while that time is still ahead
 * (a card left open past midnight must not move to the next day). If the shown time has passed meanwhile, nothing is saved: the card shows the new time (stale). */
export async function commit(d: Deps, cmd: Cmd, shownAt: number, label: string): Promise<SetResult> {
  const now = d.now();
  let at: number;
  if (cmd.kind === "timer") at = now + timerSecs(cmd) * 1000;
  else if (cmd.kind === "alarm") { if (shownAt > now) at = shownAt; else return { ok: false, stale: alarmAt(cmd, now) }; } else return { ok: false, error: "no action" };
  try {
    const a = await d.invoke<AlarmLite>("alarm_add", { label, at, days: [] });
    if (!a || typeof a.id !== "string" || !a.id) return { ok: false, error: "The alarm was not saved." };
    return { ok: true, id: a.id, at: a.at ?? at };
  } catch (e) { return { ok: false, error: String(e) }; }
}

export type UndoResult = { ok: true } | { ok: false; gone: boolean; error: string };

/** Removes the alarm with this id and no other. "gone": it is not in the list any more (it rang, or the owner removed it). */
export async function undo(d: Deps, id: string): Promise<UndoResult> {
  try {
    const has = async () => (await d.invoke<AlarmLite[]>("alarms_list")).some((a) => a.id === id);
    if (!(await has())) return { ok: false, gone: true, error: "" };
    await d.invoke("alarm_delete", { id });
    if (await has()) return { ok: false, gone: false, error: "The alarm was not removed." };
    return { ok: true };
  } catch (e) { return { ok: false, gone: false, error: String(e) }; }
}

export type MusicResult = { ok: true; already: boolean } | { ok: false; reason: "no_player" | "no_answer" | "error"; error: string };

/** Runs a music key on the Windows media session. media_control cannot report back, so pause and play wait for the state to change and next waits for another song. */
export async function music(d: Deps, action: MusicAction, waitMs = 2500): Promise<MusicResult> {
  const m0 = d.media();
  if (!m0) return { ok: false, reason: "no_player", error: "" };
  if (action === "pause" && !m0.playing) return { ok: true, already: true };
  if (action === "play" && m0.playing) return { ok: true, already: true };
  try {
    await d.invoke("media_control", { action: action === "play" ? "toggle" : action });
  } catch (e) { return { ok: false, reason: "error", error: String(e) }; }
  if (action === "prev") return { ok: true, already: false }; // ponytail: "previous" may restart the same song, so it cannot be told from a miss. Upgrade: compare the position
  const changed = () => {
    const m = d.media();
    if (!m) return false;
    return action === "next" ? m.title !== m0.title || m.artist !== m0.artist || m.app !== m0.app : m.playing === (action === "play");
  };
  for (let t = 0; t < waitMs; t += 100) {
    await d.sleep(100);
    if (changed()) return { ok: true, already: false };
  }
  return { ok: false, reason: "no_answer", error: "" };
}
