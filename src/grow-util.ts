// The Kiln: pure rules (tested with bun). The one piece table is grow-pieces.json (Rust reads the same file, src-tauri/src/grow.rs).
// Finished focus sessions are counted in Rust; the page only reads the counter, the worn look and the "seen" list.
import table from "./grow-pieces.json";
import { t, tp, type Key, type PluralKey } from "./i18n";

export type Kind = "hat" | "glaze" | "tint" | "mood";
export type Piece = { id: string; kind: Kind; at: number };
export type Worn = { hat: string | null; glaze: string | null; tint: string | null; mood: string | null };
/** What Rust sends: the grow_status answer and the grow-update event (new_piece only in the event). */
export type Grow = { sessions: number; welcome: boolean; worn: Worn; seen: string[]; new_piece?: string | null };

export const PIECES: readonly Piece[] = table as Piece[];
export const NONE: Worn = { hat: null, glaze: null, tint: null, mood: null };
export const KINDS: readonly Kind[] = ["hat", "glaze", "tint", "mood"];

export const find = (id: string | null | undefined) => PIECES.find((p) => p.id === id);
export const earned = (n: number) => PIECES.filter((p) => p.at <= n);
export const nextPiece = (n: number) => PIECES.find((p) => p.at > n) ?? null;
/** Sessions at which the last earned piece fired (0 before the first one). */
export const prevAt = (n: number) => earned(n).reduce((a, p) => Math.max(a, p.at), 0);
export const isWorn = (w: Worn, p: Piece) => w[p.kind] === p.id;

/** The pips between two pieces: how many sessions it takes and how many are done. Null when everything is earned. */
export function pips(n: number): { done: number; total: number } | null {
  const nx = nextPiece(n);
  return nx ? { done: n - prevAt(n), total: nx.at - prevAt(n) } : null;
}

/** Earned pieces whose reward scene was not shown yet, oldest first. */
export const unseen = (g: Pick<Grow, "sessions" | "seen">) => earned(g.sessions).filter((p) => !g.seen.includes(p.id));
/** Several unseen pieces (the island was closed for a while): the scene plays for the newest; the others show as "New" in Pieces. */
export const rewardPiece = (g: Pick<Grow, "sessions" | "seen">) => { const u = unseen(g); return u[u.length - 1] ?? null; };

/** Where Mimi may open on the Kiln instead of the menu: only when she is closed (a notice, the music card or a panel is no such place: the user did not open her). */
export const OPENS_FROM: ReadonlySet<string> = new Set(["idle", "sleep", "mini", "tucked"]);
export const opensKiln = (from: string, g: Pick<Grow, "sessions" | "seen">, loaded = true) => loaded && OPENS_FROM.has(from) && !!rewardPiece(g);

/** Anything from outside becomes a safe Worn: only known ids of the right kind (Rust validates too; this keeps a bad answer from reaching the CSS class names). */
export function cleanWorn(w: Partial<Record<string, unknown>> | null | undefined): Worn {
  const out: Worn = { ...NONE };
  for (const k of KINDS) { const p = find(typeof w?.[k] === "string" ? (w[k] as string) : null); if (p && p.kind === k) out[k] = p.id; }
  return out;
}

export const pieceName = (id: string) => t(`grow.p_${id}` as Key);
export const kindName = (k: Kind) => t(`grow.kind_${k}` as Key);
/** "Fires after 2 more sessions." */
export const firesText = (need: number) => tp("grow.fires" as PluralKey, need);
export const need = (p: Piece, n: number) => Math.max(0, p.at - n);
