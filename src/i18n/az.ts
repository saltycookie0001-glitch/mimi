// Azerbaijani (Latin script). Typed against the English keys: a missing key is a compile error; tests/i18n.test.ts also fails on extra keys.
import type { en } from "./en";
import { azHtml } from "./az/html";
import { azCore } from "./az/core";
import { azA } from "./az/a";
import { azB } from "./az/b";
import { azC } from "./az/c";
import { azG } from "./az/g";
import { azS } from "./az/s";
import { azBeam } from "./az/beam";
import { azGrow } from "./az/grow";
import { azToday } from "./az/today";

export const az: Record<keyof typeof en, string> = { ...azHtml, ...azCore, ...azA, ...azB, ...azC, ...azG, ...azS, ...azBeam, ...azGrow, ...azToday };
