// Writes the words of the panels from those of the real Mimi (mimi-1.2/src/i18n). Run: bun gen-words.ts [panel]
//   ui/shared/words.txt  -> ui/shared/i18n.slint        (global Tr: the language and the shared words)
//   ui/panels/<name>.txt -> ui/panels/<name>.words.slint (global <Name>Words)
// A line of a .txt file:
//   set.volume                          a key of mimi-1.2; the property is set-volume
//   grow.count {n=0} {m=8}              the key with its placeholders filled ({x=en/ru/az} for words)
//   focus.len_chip as focus.len_15 {n=15}
//   today.left split {n}                today-left-pre and today-left-post, around {n} or {left}, known at run time
//   = name | English | Русский | Azərbaycanca       words that only the native app has
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";

const here = import.meta.dir + "/";
const src = here + "../../../mimi-1.2/src/i18n/";
const langs = ["en", "ru", "az"].map((l) => {
  const map: Record<string, string> = {};
  for (const f of readdirSync(src + l)) {
    for (const m of readFileSync(src + l + "/" + f, "utf8").matchAll(/^\s*"([a-z0-9_.]+)":\s*("(?:[^"\\]|\\.)*")/gm)) map[m[1]] = JSON.parse(m[2]);
  }
  return map;
});
const q = (s: string) => '"' + s.replaceAll("\\", "\\\\").replaceAll('"', '\\"') + '"';

function property(name: string, [en, ru, az]: string[], lang: string): string {
  return `    out property <string> ${name.replaceAll(/[._]/g, "-")}: ${lang} == 1 ? ${q(ru)} : ${lang} == 2 ? ${q(az)} : ${q(en)};\n`;
}

function words(file: string, lang: string): string {
  let out = "";
  for (const line of readFileSync(file, "utf8").split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !l.startsWith("#"))) {
    if (line.startsWith("=")) {
      const [name, ...texts] = line.slice(1).split("|").map((s) => s.trim());
      if (texts.length !== 3) throw new Error(file + ": " + line);
      out += property(name, texts, lang);
      continue;
    }
    const fills = [...line.matchAll(/\{(\w+)=([^}]*)\}/g)].map((m) => [m[1], m[2].split("/")] as const);
    const [key, verb, as] = line.replace(/\{[^}]*\}/g, "").trim().split(/\s+/);
    const texts = langs.map((m, i) => {
      if (m[key] === undefined) throw new Error("no word for " + key);
      return m[key].replace(/\{(\w+)\}/g, (all, p) => {
        const values = fills.find((f) => f[0] === p)?.[1];
        return values ? values[i] ?? values[0] : all;
      });
    });
    if (verb === "split") {
      const parts = texts.map((t) => t.split(/\{(?:n|left)\}/));
      out += property(key + "-pre", parts.map((p) => p[0]), lang) + property(key + "-post", parts.map((p) => p[1] ?? ""), lang);
    } else {
      out += property(verb === "as" ? as : key, texts, lang);
    }
  }
  return out;
}

const head = (file: string) => `// Made by gen-words.ts from ${file}. Do not edit.\n`;
const only = process.argv[2];
if (!only) {
  writeFileSync(here + "ui/shared/i18n.slint", head("words.txt") + "export global Tr {\n    in property <int> lang;\n" + words(here + "ui/shared/words.txt", "lang") + "}\n");
}
const panels = only ? [only] : readdirSync(here + "ui/panels").filter((f) => f.endsWith(".txt")).map((f) => f.slice(0, -4));
for (const name of panels) {
  const file = here + "ui/panels/" + name + ".txt";
  if (!existsSync(file)) throw new Error("no file " + file);
  const global = name.split("-").map((p) => p[0].toUpperCase() + p.slice(1)).join("") + "Words";
  const body = words(file, "Tr.lang");
  writeFileSync(here + "ui/panels/" + name + ".words.slint", head(name + ".txt") + 'import { Tr } from "../shared/i18n.slint";\nexport global ' + global + " {\n" + body + "}\n");
}
