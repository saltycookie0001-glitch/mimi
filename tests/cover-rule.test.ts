import { expect, test } from "bun:test";
import { coversToClose } from "../src/cover-rule";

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
