import { expect, test } from "bun:test";
import { coversForNote, coversToClose } from "../src/cover-rule";

const none = { ringing: false, alarms: false, spsetup: false, gcal: false, convert: false };

test("nothing on top: nothing to close", () => expect(coversToClose(none)).toEqual([]));
test("the Alarms panel, Spotify setup, Calendar and Convert close for Settings", () => {
  expect(coversToClose({ ...none, alarms: true })).toEqual(["alarms"]);
  expect(coversToClose({ ringing: false, alarms: true, spsetup: true, gcal: true, convert: true })).toEqual(["alarms", "spsetup", "gcal", "convert"]);
});
test("a ringing alarm is never closed", () => {
  expect(coversToClose({ ...none, ringing: true, alarms: true })).toEqual([]);
  expect(coversToClose({ ...none, ringing: true, alarms: true, gcal: true })).toEqual(["gcal"]);
});
test("the update panel closes for tray Settings; a ringing alarm still stays", () => {
  expect(coversToClose({ ...none, update: true })).toEqual(["update"]);
  expect(coversToClose({ ...none, ringing: true, alarms: true, update: true })).toEqual(["update"]);
  expect(coversToClose(none)).toEqual([]);
});
test("Ctrl+Alt+N closes Settings and the update panel (they would hide the note field)", () => {
  expect(coversForNote({ settings: false, update: false })).toEqual([]);
  expect(coversForNote({ settings: true, update: false })).toEqual(["settings"]);
  expect(coversForNote({ settings: false, update: true })).toEqual(["update"]);
  expect(coversForNote({ settings: true, update: true })).toEqual(["settings", "update"]);
});
