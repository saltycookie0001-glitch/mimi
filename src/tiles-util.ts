// The main menu grid: full rows, no half-empty ones. A 60-column grid; a tile spans 60 / columns, and the tiles of the last row grow to fill it.
// 1 to 4 tiles: one row. 5 or 6: three columns. 7 or 8: four. More: five.
export const GRID = 60;

export const columns = (n: number) => (n <= 4 ? Math.max(1, n) : n <= 6 ? 3 : n <= 8 ? 4 : 5);

export function layoutTiles(n: number): { cols: number; rows: number; spans: number[] } {
  const cols = columns(n), rows = Math.max(1, Math.ceil(n / cols)), full = n - (n % cols || cols) * (n % cols ? 1 : 0);
  const lastRow = n - full;
  const spans = Array.from({ length: n }, (_, i) => (i < full ? GRID / cols : Math.floor(GRID / lastRow)));
  return { cols, rows, spans };
}
