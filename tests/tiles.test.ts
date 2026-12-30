import { expect, test } from "bun:test";
import { GRID, layoutTiles } from "../src/tiles-util";

test("every row of the menu is full: the spans of a row add up to the whole grid", () => {
  for (let n = 1; n <= 12; n++) {
    const { cols, rows, spans } = layoutTiles(n);
    expect(spans.length).toBe(n);
    expect(rows).toBe(Math.ceil(n / cols));
    for (let r = 0; r < rows; r++) {
      const row = spans.slice(r * cols, r * cols + cols);
      const last = r === rows - 1 && n % cols !== 0;
      const sum = row.reduce((a, b) => a + b, 0);
      expect(sum <= GRID && (last ? sum >= GRID - row.length : sum === GRID)).toBe(true); // the last row may lose a few columns to rounding
    }
  }
});

test("the common counts: 6 tiles are two rows of 3, 8 are two rows of 4, 5 are 3 + 2 wide", () => {
  expect(layoutTiles(6)).toEqual({ cols: 3, rows: 2, spans: [20, 20, 20, 20, 20, 20] });
  expect(layoutTiles(8).spans.every((s) => s === 15)).toBe(true);
  expect(layoutTiles(8).rows).toBe(2);
  expect(layoutTiles(5).spans).toEqual([20, 20, 20, 30, 30]);
  expect(layoutTiles(7).spans).toEqual([15, 15, 15, 15, 20, 20, 20]);
  expect(layoutTiles(4).spans).toEqual([15, 15, 15, 15]);
  expect(layoutTiles(2).spans).toEqual([30, 30]);
  expect(layoutTiles(9)).toEqual({ cols: 3, rows: 3, spans: [20, 20, 20, 20, 20, 20, 20, 20, 20] }); // Today and music: three columns, three rows (the owner's choice)
  expect(layoutTiles(10)).toMatchObject({ cols: 4, rows: 3 }); // music playing, no Next-alarm card: four columns, three rows (five cut the words)
  expect(layoutTiles(11).cols).toBe(5);
});
