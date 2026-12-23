import { expect, test } from "bun:test";
import { rowShown } from "../src/lyric-rule";

test("a due line shows the row", () => expect(rowShown({ idx: 0, shown: false, hasLines: true, holding: false })).toBe(true));
test("no line and nothing held: the row is hidden", () => expect(rowShown({ idx: -1, shown: true, hasLines: true, holding: false })).toBe(false));
test("an old position while media_position is on its way: the shown row stays", () => expect(rowShown({ idx: -1, shown: true, hasLines: true, holding: true })).toBe(true));
test("holding never shows a hidden row", () => expect(rowShown({ idx: -1, shown: false, hasLines: true, holding: true })).toBe(false));
test("a real track change (no lines yet) hides the row even while holding", () => expect(rowShown({ idx: -1, shown: true, hasLines: false, holding: true })).toBe(false));
