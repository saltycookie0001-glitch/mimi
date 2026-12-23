import { expect, test } from "bun:test";
import { fmtTrack } from "../src/time-util";

test("song times are 00:00 in the card and the Spotify mod", () => {
  expect(fmtTrack(0)).toBe("00:00");
  expect(fmtTrack(84)).toBe("01:24");
  expect(fmtTrack(200.9)).toBe("03:20");
  expect(fmtTrack(6005)).toBe("100:05");
  expect(fmtTrack(-3)).toBe("00:00");
  expect(fmtTrack(NaN)).toBe("00:00");
});
