// Does the card show its lyric row? Pure rule (music.ts). A media event can carry an old position: the row then stays until media_position answers.
export function rowShown(p: { idx: number; shown: boolean; hasLines: boolean; holding: boolean }): boolean {
  if (p.idx >= 0) return true; // a line is due
  return p.shown && p.hasLines && p.holding; // no line for the old position: keep the row while the real position is on its way
}
