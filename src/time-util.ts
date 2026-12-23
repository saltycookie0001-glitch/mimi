/** A song time as 00:00 (minutes can pass 99: 100:05). The music card and the Spotify mod show the same format. */
export function fmtTrack(sec: number): string {
  const s = Math.max(0, Math.floor(Number.isFinite(sec) ? sec : 0));
  return String(Math.floor(s / 60)).padStart(2, "0") + ":" + String(s % 60).padStart(2, "0");
}
