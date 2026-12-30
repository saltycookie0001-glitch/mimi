// Writes src/themes.rs (the 7 colours of Mimi) from mockup/themes/themes.json. Run: bun gen-themes.ts
import { readFileSync, writeFileSync } from "node:fs";

const json = JSON.parse(readFileSync(import.meta.dir + "/../../../mockup/themes/themes.json", "utf8"));
const named = (id: string) => [...json.themes, ...json.variants].find((t: any) => t.id === id);
// The Amber of the app is the light variant B ("apricot caramel"), not the dark amber of the list.
const picks: [string, string, string][] = [
  ["cocoa", "cocoa", "#b07a5c"], ["mint", "mint", "#7ce8c3"], ["sky", "sky", "#8fb8ff"], ["rose", "rose", "#ff9ec4"],
  ["amber", "amber-b", "#ffc861"], ["lilac", "lilac", "#c4a8ff"], ["white", "white", "#f4f1f8"],
];

function argb(css: string): number {
  const rgba = css.match(/^rgba?\(([^)]*)\)$/);
  if (rgba) {
    const [r, g, b, a = 1] = rgba[1].split(",").map(Number);
    return ((Math.round(a * 255) << 24) | (r << 16) | (g << 8) | b) >>> 0;
  }
  const hex = css.match(/^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/)?.[1];
  if (!hex) throw new Error("not a colour: " + css);
  const full = hex.length === 3 ? [...hex].map((c) => c + c).join("") : hex;
  const alpha = full.length === 8 ? full.slice(6) : "ff";
  return parseInt(alpha + full.slice(0, 6), 16) >>> 0;
}
const mix = (a: number, b: number, k: number) =>
  [24, 16, 8, 0].reduce((out, s) => out | (Math.round(((a >>> s) & 255) * (1 - k) + ((b >>> s) & 255) * k) << s), 0) >>> 0;
const colour = /(#[0-9a-fA-F]+|rgba?\([^)]*\))/;
/// The colour of the box-shadow layer that starts with these lengths; 0 (nothing) when there is none.
function layer(shadow: string, lengths: RegExp): number {
  const found = shadow.split(/,(?![^(]*\))/).map((s) => s.trim()).find((s) => lengths.test(s));
  return found ? argb(found.match(colour)![1]) : 0;
}

const themes = picks.map(([id, source, swatch]) => {
  const t = named(source);
  const k = (name: string) => argb(t.tokens[name] ?? t.extra[name]);
  const light = t.mode === "light";
  const { "--puff": puff, "--puff-s": small, "--press": press, "--hl": sheen } = t.tokens;
  const face = t.extra["--face-shadow"];
  const sel = argb(t.tokens["--sel"].match(colour)[1]);
  const black = 0xff000000;
  const c: Record<string, number> = {
    swatch: argb(swatch),
    ink: k("--ink"), band: k("--band"), clay: k("--clay"), raised: k("--raised"), groove: k("--groove"),
    lip: k("--drop"), txt: k("--txt"), dim: k("--dim"), rim: k("--rim"), am: k("--am"), win: k("--win"), led: k("--led"),
    jelly_hi: k("--accent-hi"), jelly_lo: k("--accent-lo"), jelly_lip: k("--accent-lip"), sel_hi: sel, am_hi: k("--accent-spark"),
    // Not in the mockup's list: shades between its clay, raised and groove.
    clay_hi: mix(k("--clay"), k("--raised"), 0.8), tile_hi: k("--raised"), tile_hover: k("--hover-clay"),
    tile_press: mix(k("--clay"), k("--groove"), 0.5), slot_press: mix(k("--groove"), black, light ? 0.08 : 0.45),
    hover: k("--hover-raised"), switch_off: k("--sw-off"), knob_off: k("--sw-knob"), knob_on: k("--knob-on"), vknob: k("--vknob"),
    sw_ring: k("--sw-ring"), on_accent: k("--on-accent"), fill: k("--fill"), fill_hi: k("--fill-hi"), hair: k("--hair"),
    hair_soft: k("--hair-soft"), slot_dash: k("--slot-dash"), bad: k("--bad"), alarm_back: k("--rgh"),
    // The depth of keys, tiles and fields (skin.rs): inset light and shade of a raised and of a sunk face.
    inset_hi: layer(small, /^inset 0 1.5px 0 /), inset_shade: layer(small, /^inset 0 -2px 0 /),
    press_shade: layer(press, /^inset 0 2px 3px /), press_hi: layer(press, /^inset 0 -1px 0 /), hl: argb(sheen.match(colour)![1]),
    // The pet.
    sheen: k("--sheen"), body_lip: layer(puff, /^inset 0 -3px 0 /), body_shadow: layer(puff, /^0 4px 6px /),
    face: k("--face-a"), face_lo: k("--face-b"), face_ring: layer(face, /^0 0 0 1.5px /), face_top: layer(face, /^inset 0 2px 0 /),
    face_edge: layer(face, /^inset 0 -3px 0 /), face_drop: layer(face, /^0 2px 0 /), face_shadow: layer(face, /^0 \dpx \dpx /),
    cheek: k("--blush"), bead: k("--bead"), bead_glow: k("--bead-glow"), lamp: k("--lamp-am"),
  };
  // Cocoa stays as it was before the themes.
  if (id === "cocoa") Object.assign(c, { clay_hi: 0xff46342c, tile_hi: 0xff4a372f, tile_press: 0xff2e201c, slot_press: 0xff100a08 });
  return { id, name: id[0].toUpperCase() + id.slice(1), light, c };
});

const hex = (v: number) => "0x" + v.toString(16).toUpperCase().padStart(8, "0");
const names = Object.keys(themes[0].c);
writeFileSync(import.meta.dir + "/src/themes.rs", `//! Made by gen-themes.ts from mockup/themes/themes.json. Do not edit. Colours are 0xAARRGGBB.

/// One colour of Mimi: the pet and the panels. Token names of the mockup and of mimi-1.2 tokens.css.
#[derive(PartialEq, Debug)]
pub struct Theme {
    /// The saved name of the choice.
    pub id: &'static str,
    /// The name a screen reader says for the swatch.
    pub name: &'static str,
    /// Light clay with dark text.
    pub light: bool,
${names.map((n) => `    pub ${n}: u32,`).join("\n")}
}

pub const THEMES: [Theme; ${themes.length}] = [
${themes.map((t) => `    Theme {\n        id: "${t.id}",\n        name: "${t.name}",\n        light: ${t.light},\n${names.map((n) => `        ${n}: ${hex(t.c[n])},`).join("\n")}\n    },`).join("\n")}
];
`);
