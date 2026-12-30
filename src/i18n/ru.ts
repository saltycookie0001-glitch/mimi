// Russian. Typed against the English keys: a missing key is a compile error.
import type { en } from "./en";
import { ruHtml } from "./ru/html";
import { ruCore } from "./ru/core";
import { ruA } from "./ru/a";
import { ruB } from "./ru/b";
import { ruC } from "./ru/c";
import { ruG } from "./ru/g";
import { ruS } from "./ru/s";
import { ruBeam } from "./ru/beam";
import { ruGrow } from "./ru/grow";
import { ruToday } from "./ru/today";

export const ru: Record<keyof typeof en, string> = { ...ruHtml, ...ruCore, ...ruA, ...ruB, ...ruC, ...ruG, ...ruS, ...ruBeam, ...ruGrow, ...ruToday };
