// Alarm sounds, made in code with Web Audio (no sound file): the warning beeps and the wail.
import { gain } from "./test-mute";
let ctx: AudioContext | null = null;
let siren: (() => void) | null = null;
function audio() {
  ctx ??= new AudioContext();
  void ctx.resume();
  return ctx;
}
export function beep(times: number, freq: number) {
  const c = audio();
  for (let i = 0; i < times; i++) {
    const o = c.createOscillator(), g = c.createGain(), t = c.currentTime + i * 0.22;
    o.type = "sine"; o.frequency.value = freq;
    g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(gain(0.25), t + 0.02); g.gain.exponentialRampToValueAtTime(0.001, t + 0.35);
    o.connect(g).connect(c.destination); o.start(t); o.stop(t + 0.4);
  }
}
/** A wail: two slightly detuned tones that slide up and down. */
export function startSiren() {
  if (siren) return;
  const c = audio(), t = c.currentTime;
  const out = c.createGain(), lp = c.createBiquadFilter(), lfo = c.createOscillator(), depth = c.createGain();
  lp.type = "lowpass"; lp.frequency.value = 2800;
  lfo.frequency.value = 0.55; depth.gain.value = 420;
  out.gain.setValueAtTime(0, t); out.gain.linearRampToValueAtTime(gain(0.2), t + 0.4);
  const tones = (["sawtooth", "square"] as OscillatorType[]).map((type, i) => {
    const o = c.createOscillator();
    o.type = type; o.frequency.value = 960 + i * 4;
    depth.connect(o.frequency); o.connect(lp); o.start(t);
    return o;
  });
  lfo.connect(depth); lfo.start(t);
  lp.connect(out).connect(c.destination);
  siren = () => {
    const e = c.currentTime;
    out.gain.cancelScheduledValues(e); out.gain.setValueAtTime(out.gain.value, e); out.gain.linearRampToValueAtTime(0, e + 0.25);
    for (const o of [...tones, lfo]) o.stop(e + 0.3);
  };
}
export function stopSiren() { siren?.(); siren = null; }
