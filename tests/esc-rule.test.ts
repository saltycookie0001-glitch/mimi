import { expect, test } from "bun:test";
import { escStep } from "../src/esc-rule";

test("Esc in a text field only leaves the field", () => {
  expect(escStep(true, true)).toBe("blur");
});
test("Esc outside a field is the Back key, and nothing on a panel without one", () => {
  expect(escStep(false, true)).toBe("back");
  expect(escStep(false, false)).toBe("none");
  expect(escStep(true, false)).toBe("none");
});
