// One short line per release for the "Updated to X" notice. Write the line for the new version BEFORE building a release:
// add a key "whatsnew.n_x_y_z" to src/i18n/en/c.ts, ru/c.ts and az/c.ts and list it here.
// The notice must fit the 400 px notice in every language (tests/whatsnew.test.ts checks the length).
import { t, type Key } from "./i18n";

const NOTE_KEYS: Record<string, Key> = {
  "0.2.6": "whatsnew.n_0_2_6",
  "0.2.7": "whatsnew.n_0_2_7",
  "0.2.8": "whatsnew.n_0_2_8",
  "0.2.9": "whatsnew.n_0_2_9",
  "0.2.10": "whatsnew.n_0_2_10",
  "0.2.11": "whatsnew.n_0_2_11",
  "0.2.12": "whatsnew.n_0_2_12",
  "0.2.13": "whatsnew.n_0_2_13",
  "0.2.14": "whatsnew.n_0_2_14",
  "0.2.15": "whatsnew.n_0_2_15",
  "0.3.0": "whatsnew.n_0_3_0",
  "0.3.1": "whatsnew.n_0_3_1",
  "0.3.2": "whatsnew.n_0_3_2",
  "1.0.0": "whatsnew.n_1_0_0",
  "1.0.1": "whatsnew.n_1_0_1",
  "1.0.2": "whatsnew.n_1_0_2",
  "1.0.3": "whatsnew.n_1_0_3",
  "1.1.0": "whatsnew.n_1_1_0",
  "1.2.0": "whatsnew.n_1_2_0",
};
/** Release lines in the language in use, by version. */
export const notes = (): Record<string, string> => Object.fromEntries(Object.entries(NOTE_KEYS).map(([v, k]) => [v, t(k)]));
export const fallback = () => t("whatsnew.fallback");
/** The most characters of the whole notice that fit one line (measured: about 7 px each in a 316 px text area). */
export const MAX_TOTAL = 46;
/** The longest version number the length test assumes. */
export const LONG_VERSION = "0.10.10";

/** The notice text for a new version. */
export const noteText = (version: string, list: Record<string, string> = notes()) => t("whatsnew.updated", { v: version, line: list[version] ?? fallback() });
