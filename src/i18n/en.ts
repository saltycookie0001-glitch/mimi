// English: the source language. Every other language has the same keys (tests/i18n.test.ts checks it).
import { enHtml } from "./en/html";
import { enCore } from "./en/core";
import { enA } from "./en/a";
import { enB } from "./en/b";
import { enC } from "./en/c";

export const en = { ...enHtml, ...enCore, ...enA, ...enB, ...enC } as const;
