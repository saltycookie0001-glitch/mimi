// The main menu grid: full rows, no half-empty ones. A 60-column grid; a tile spans 60 / columns, and the tiles of the last row grow to fill it.
// 1 to 4 tiles: one row. 5 or 6: three columns. 7 or 8: four. 9: three (the owner chose this with Today: five columns cut the Russian and Azerbaijani words at 85 px). 10: four (3 rows; five columns cut words). More: five.
// menu.ts hides the Alarm tile while the Next-alarm card shows (the card opens the alarm list), so 10 tiles with music and the card become 9.
export const GRID = 60;

export const columns = (n: number) => (n <= 4 ? Math.max(1, n) : n <= 6 || n === 9 ? 3 : n <= 8 || n === 10 ? 4 : 5);

export function layoutTiles(n: number): { cols: number; rows: number; spans: number[] } {
  const cols = columns(n), rows = Math.max(1, Math.ceil(n / cols)), full = n - (n % cols || cols) * (n % cols ? 1 : 0);
  const lastRow = n - full;
  const spans = Array.from({ length: n }, (_, i) => (i < full ? GRID / cols : Math.floor(GRID / lastRow)));
  return { cols, rows, spans };
}
