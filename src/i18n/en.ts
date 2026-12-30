// English: the source language. Every other language has the same keys (tests/i18n.test.ts checks it).
import { enHtml } from "./en/html";
import { enCore } from "./en/core";
import { enA } from "./en/a";
import { enB } from "./en/b";
import { enC } from "./en/c";
import { enG } from "./en/g";
import { enS } from "./en/s";
import { enBeam } from "./en/beam";
import { enGrow } from "./en/grow";
import { enToday } from "./en/today";

export const en = { ...enHtml, ...enCore, ...enA, ...enB, ...enC, ...enG, ...enS, ...enBeam, ...enGrow, ...enToday } as const;
