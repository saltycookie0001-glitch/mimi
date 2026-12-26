// Small sounds (off by default; Settings "Small sounds"). Made with WebAudio: no files. The alarm has its own audio.
import * as prefs from "./prefs";
import { gain } from "./test-mute";
import { MASTER, plan, type Name } from "./sound-defs";

let ctx: AudioContext | null = null;
let musicOn = () => false, inFlight = 0;
const last: Partial<Record<Name, number>> = {};

export function init(isMusicPlaying: () => boolean) { musicOn = isMusicPlaying; }

/** Plays the sound if the owner turned small sounds on. Never throws; the same sound twice within 150 ms is dropped. */
export function play(name: Name) {
  try {
    if (!prefs.getBool("sounds", false) || document.hidden) return;
    if ((name === "open" || name === "close") && musicOn()) return; // do not poke the music
    const now = performance.now();
    if (now - (last[name] ?? -1e9) < 150) return;
    last[name] = now;
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") void ctx.resume();
    const out = ctx.createGain();
    out.gain.value = gain(MASTER);
    out.connect(ctx.destination);
    const t0 = ctx.currentTime + 0.01;
    let end = t0;
    for (const s of plan(name)) {
      const o = ctx.createOscillator(), g = ctx.createGain(), a = t0 + s.t, b = a + s.d;
      o.type = s.type;
      o.frequency.setValueAtTime(s.f, a);
      if (s.f2) o.frequency.exponentialRampToValueAtTime(s.f2, b);
      g.gain.setValueAtTime(0.0001, a);
      g.gain.linearRampToValueAtTime(s.g, a + 0.005);
      g.gain.exponentialRampToValueAtTime(0.0001, b);
      o.connect(g).connect(out);
      o.start(a);
      o.stop(b + 0.02);
      end = Math.max(end, b + 0.02);
    }
    inFlight++;
    setTimeout(() => {
      out.disconnect(); // the notes have ended: free the graph
      if (--inFlight === 0 && ctx?.state === "running") void ctx.suspend(); // an open audio context keeps the audio device awake
    }, (end - t0) * 1000 + 100);
  } catch { /* no audio device: stay quiet */ }
}
