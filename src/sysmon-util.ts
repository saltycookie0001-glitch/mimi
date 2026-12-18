// System panel: pure helpers (units, chart points). DOM-free so bun can test it.
export const SAMPLES = 60; // seconds of CPU history in the chart
export const CHART_W = 240, CHART_H = 64;

export type Units = { kbs: string; mbs: string; gb: string };

const num = (n: number, d: number, loc: string) => n.toLocaleString(loc, { minimumFractionDigits: d, maximumFractionDigits: d });

/** Bytes per second as KB/s below 1 MB/s, else MB/s (1024 steps). */
export function fmtRate(bytes: number, u: Units, loc = "en-US"): string {
  const b = Math.max(0, bytes);
  return b < 1024 * 1024 ? `${num(Math.round(b / 1024), 0, loc)} ${u.kbs}` : `${num(b / 1048576, 1, loc)} ${u.mbs}`;
}

/** "11.2 / 31.8 GB" */
export function fmtMem(used: number, total: number, u: Units, loc = "en-US"): string {
  const g = (b: number) => num(b / 1073741824, 1, loc);
  return `${g(used)} / ${g(total)} ${u.gb}`;
}

/** SVG points for the CPU line: newest sample at the right edge, 0 % at the bottom, 100 % at the top. */
export function chartPoints(samples: number[], w = CHART_W, h = CHART_H): string {
  const s = samples.slice(-SAMPLES), pad = 2;
  return s
    .map((v, i) => {
      const x = ((SAMPLES - s.length + i) / (SAMPLES - 1)) * w;
      const y = pad + (1 - Math.min(100, Math.max(0, v)) / 100) * (h - 2 * pad);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

/** Keep the last 60 samples. */
export const push = (samples: number[], v: number) => [...samples, v].slice(-SAMPLES);
