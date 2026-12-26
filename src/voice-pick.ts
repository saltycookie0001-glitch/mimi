// Which greeting clip to play. Pure (no DOM, no Tauri), so bun tests it.
// Clips: public/voice/<en|ru|az>/<intro|morning|afternoon|evening|hi>.mp3 (the voice "Sulafat"). All 15 exist (the old Kokoro clips are removed).
export type VoiceLang = "en" | "ru" | "az";
export const VOICE_LANGS: readonly VoiceLang[] = ["en", "ru", "az"];
export const VOICE_NAMES = ["intro", "morning", "afternoon", "evening", "hi"] as const;
export type VoiceName = (typeof VOICE_NAMES)[number];

/** The line for the time of day; "intro" at the very first start, "Hi!" at night (before 05:00). */
export function voiceName(kind: string, hour: number): VoiceName {
  if (kind === "intro") return "intro";
  return hour < 5 ? "hi" : hour < 12 ? "morning" : hour < 17 ? "afternoon" : "evening";
}

/** The files to try, in order. The first that loads is played; when none loads, nothing is played.
 * Every language plays only its own clip. */
export function voiceFiles(lang: string, kind: string, hour: number): string[] {
  if (!(VOICE_LANGS as readonly string[]).includes(lang)) return [];
  const n = voiceName(kind, hour);
  return [`/voice/${lang}/${n}.mp3`]; // each language has its own 5 clips (the old English clips are gone)
}
