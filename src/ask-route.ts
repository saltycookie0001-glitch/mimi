// Ask Mimi: what to do with a text. A command (ask-cmd.ts), a LOCAL card ("Nothing was set ..."), or null: a normal question for the AI.
// Only text that is clearly an alarm, timer or stop request gets a local card; every local card has an "Ask the AI" key that sends the same text as a question, so a wrong guess costs one tap.
// Pure and DOM-free.
import { clock } from "./ask-time";
import { forms, parseCommand, todayPassed, type Cmd, type Local } from "./ask-cmd";

export type Route = { cmd: Cmd } | { local: Local } | null;

// ---- polite forms: only the exact parser runs on the result ----
// A greeting at the start and "please" at the end are dropped first ("hey mimi, ... , пожалуйста").
const GREET = /^(?:(?:hey|hi|hello|ok|okay|mimi|эй|привет|мими|salam)[, ]+)+/iu;
const PLEASE = /[, ]+(?:please|pls|пожалуйста|zəhmət olmasa)$/iu;
const clean = (s: string) => { const t = s.trim(), q = /[?？]+$/.exec(t)?.[0] ?? ""; return t.slice(0, t.length - q.length).trim().replace(GREET, "").replace(PLEASE, "").trim() + q; };
// Group 1 = a direct request ("can you", "можешь"): only then may a music word be taken after the polite start ("let's play" or "I want to pause" is not a command)
const POLITE_EN = /^(?:(?:please|pls),? )?(?:((?:can|could|would|will) (?:you|u))|i (?:want|need|would like) you to|i'd like you to|i want to|i need to|let's|lets)(?:,? (?:please|pls))? /iu;
const POLITE_RU = /^(?:(?:мими|пожалуйста),? )*(?:ты )?(?:(можешь|можете|сможешь|сможете|не мог бы ты|не могли бы вы|не мог бы|будь добр|будьте добры)|я хочу|мне нужно|мне надо|нужно|надо)(?:,? пожалуйста)? /iu;
const RU_VERB: Record<string, string> = { поставить: "поставь", завести: "заведи", установить: "установи", включить: "включи", сделать: "сделай", создать: "создай", запустить: "запусти", разбудить: "разбуди", напомнить: "напомни", отменить: "отмени", удалить: "удали", убрать: "убери", выключить: "выключи", остановить: "останови", отключить: "отключи", сбросить: "сбрось" };
const AZ_VERB: Record<string, string> = { oyada: "oyat", qura: "qur", qoya: "qoy", başlada: "başlat", quraşdıra: "quraşdır" };

/** The texts to try with the exact parser; music: a music word is allowed in this one. */
function candidates(s: string): { x: string; music: boolean }[] {
  const out = new Map<string, boolean>([[s, true]]);
  const put = (x: string, music: boolean) => { x = x.trim(); if (x && !out.get(x)) out.set(x, music); };
  const en = POLITE_EN.exec(s), ru = POLITE_RU.exec(s);
  put(s.replace(POLITE_EN, ""), !!en?.[1]);
  put(s.replace(POLITE_RU, "").replace(/^(\p{L}+)(?= |$)/u, (w) => RU_VERB[w.toLowerCase()] ?? w), !!ru?.[1]);
  put(s.replace(/(oyada|qura|qoya|başlada|quraşdıra) bil(?:ərsən|ərsiniz)(?:mi)?$/iu, (_, v: string) => AZ_VERB[v.toLowerCase()]), true);
  for (const x of [...out.keys()]) { // the time first: "in 20 minutes wake me", "завтра в 7 разбуди меня"
    const m = /^(.+?),? (wake me(?: up)?|remind me|разбуди(?: меня)?|напомни(?: мне)?)$/iu.exec(x);
    if (m) put(`${m[2]} ${m[1]}`, false);
  }
  return [...out].map(([x, music]) => ({ x, music }));
}
/** The command in a polite or reordered text, or null. A final "?" is dropped, but then a music key is not taken (a question). */
export function exactCommand(text: string): Cmd | null {
  const t = clean(text);
  const q = /[?？]+$/.test(t), s = t.replace(/[?？]+$/, "").trim();
  if (!s || s.length > 120 || /[?？]/.test(s)) return null;
  for (const { x, music } of candidates(s)) {
    const c = x.length <= 90 ? parseCommand(x) : null;
    if (c && !(c.kind === "music" && (q || !music))) return c;
  }
  return null;
}

// ---- text that looks like a command but is not one we can set ----
const ASK_EN = /^(?:what|how|why|when|where|who|which|is|are|can|could|does|do|did|will|would|should|tell me|explain|define|write|translate|give me|describe)\b/;
const ASK_RU = /^(?:что|как|почему|зачем|когда|где|кто|какой|какая|какие|сколько|объясни|расскажи|напиши|переведи|опиши)(?![\p{L}])/u;
const ASK_AZ = /(?<![\p{L}])(?:nə|necə|niyə|harada|kim|hansı|neçə|nədir|izah et|yaz|tərcümə)(?![\p{L}])/u;
// a time word: without one, "create a timer in React" or "remind me the capital of Peru" is a normal question
const TIME_EN = /\d|\b(?:hours?|hrs?|minutes?|mins?|seconds?|secs?|half|quarter|noon|midnight|morning|afternoon|evening|tonight|night|tomorrow|today|every|daily|weekdays?|weekends?|days?|week|monday|tuesday|wednesday|thursday|friday|saturday|sunday|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b/;
const TIME_RU = /\d|(?<![\p{L}])(?:час\p{L}*|минут\p{L}*|секунд\p{L}*|мин|сек|полчаса|полдень|полночь|утра|утром|вечера|вечером|ночи|ночью|дня|днём|днем|завтра|сегодня|кажд\p{L}+|ежедневно|будням|выходным|через|одну|две|два|три|четыре|пять|шесть|семь|восемь|девять|десять|одиннадцать|двенадцать|половине|пол\p{L}+ого)(?![\p{L}])/u;
const TIME_AZ = /\d|(?<![\p{L}])(?:dəqiqə\p{L}*|dəq|saat\p{L}*|saniyə\p{L}*|sabah|bu gün|axşam|səhər|gecə|günorta|gündüz|hər|sonra|yarım|bir|iki|üç|dörd|beş|altı|yeddi|səkkiz|doqquz|on)(?![\p{L}])/u;
const VERB_NOUN_EN = /^(?:set|make|start|create|add|schedule|snooze|change|edit)\b.*?\b(?:alarms?|timers?|reminders?)\b(.*)$/;
const VERB_NOUN_RU = /^(?:поставь|заведи|установи|включи|сделай|создай|запусти|перенеси)(?![\p{L}]).*?(?:будильн\p{L}*|таймер\p{L}*|напомин\p{L}*)(.*)$/u;
const NOUN_FIRST_EN = /^(?:alarm|timer|reminder)s?(?: (.*))?$/;
const NOUN_FIRST_RU = /^(?:будильник|таймер|напоминание)(?: (.*))?$/u;
const REPEAT = /(?<![\p{L}])(?:every|each|daily|weekdays?|weekends?|monday|tuesday|wednesday|thursday|friday|saturday|sunday|mondays|every day)(?![\p{L}])|(?<![\p{L}])(?:кажд\p{L}+|ежедневно|по будням|по выходным|понедельник|вторник|сред[ауы]|четверг|пятниц[ауы]|суббот[ауы]|воскресенье)(?![\p{L}])|(?<![\p{L}])(?:hər|gündəlik|iş günləri|bazar ertəsi|çərşənbə|cümə|şənbə|bazar)(?![\p{L}])/u;
const REMIND = /(?<![\p{L}])(?:remind|напомни|xatırlat\p{L}*)/u;

function shaped(a: string, z: string): boolean {
  let m = VERB_NOUN_EN.exec(a);
  if (m && (!m[1].trim() || TIME_EN.test(a))) return true;
  if (/^wake me\b/.test(a)) return true;
  if (/^remind me\b/.test(a)) return !/^remind me (?:what|why|how|when|where|who|which|if|whether|that)\b/.test(a) && (/^remind me to\b/.test(a) || TIME_EN.test(a)); // "remind me the capital of Peru" is a question
  m = NOUN_FIRST_EN.exec(a);
  if (m && (!m[1] || TIME_EN.test(m[1]))) return true;
  m = VERB_NOUN_RU.exec(a);
  if (m && (!m[1].trim() || TIME_RU.test(a))) return true;
  if (/^разбуди/u.test(a)) return true;
  if (/^напомни/u.test(a)) return !/^напомни(?: мне)? (?:что|почему|как|когда|где|кто|какой|какая|какие|зачем|сколько)(?![\p{L}])/u.test(a) && (/^напомни(?: мне)? \p{L}+(?:ть|ться|ти)(?![\p{L}])/u.test(a) || TIME_RU.test(a));
  m = NOUN_FIRST_RU.exec(a);
  if (m && (!m[1] || TIME_RU.test(m[1]))) return true;
  if (/(?<![\p{L}])oyat(?![\p{L}])/u.test(z)) return true;
  if (/(?<![\p{L}])xatırlat\p{L}*/u.test(z)) return TIME_AZ.test(z);
  if (/(?<![\p{L}])(?:taymer\p{L}*|zəngli saat\p{L}*|həyəcan saatı\p{L}*|oyadıcı) (?:qur|quraşdır|qoy|başlat)(?![\p{L}])|^(?:qur|quraşdır|qoy|başlat) (?:taymer|zəngli saat|həyəcan saatı)/u.test(z))
    return !z.replace(/taymer\p{L}*|zəngli saat\p{L}*|həyəcan saatı\p{L}*|oyadıcı|qur|quraşdır|qoy|başlat/gu, "").trim() || TIME_AZ.test(z);
  // a timer or alarm with a time, in a word order we do not know ("saat yarım taymer"): unclear, so a local card, never a guess
  if (/(?<![\p{L}])(?:taymer|zəngli saat|həyəcan saatı)\p{L}*/u.test(z) && /\d|(?<![\p{L}])(?:saat\p{L}*|dəqiqə\p{L}*|saniyə\p{L}*|yarım|rüb)(?![\p{L}])/u.test(z)) return true;
  return false;
}

// "stop the timer", "убери будильник", "taymeri dayandır": the card says it cannot be done here and points to Alarms
const STOP = [
  /^(?:cancel|delete|remove|stop|kill|turn off|switch off|dismiss|disable|clear|end)(?: (?:the|my|that|this|all|an?|our))?(?: [\p{L}\d:.\-']+){0,3}? (?:alarms?|timers?|reminders?)(?! (?:in|on|using|with|from|when|if|that|which|for each)(?![\p{L}]))(?: [\p{L}\d:.\-']+){0,3}$|^(?:alarms?|timers?) off$/u,
  /^(?:отмени|удали|убери|выключи|останови|отключи|сбрось)(?: [\p{L}\d:.\-]+){0,4}? (?:будильник\p{L}*|таймер\p{L}*|напоминани\p{L}*),?(?! (?:из|когда|если|при|используя|с)(?![\p{L}]))(?: [\p{L}\d:.\-]+){0,3}$/u,
  /^(?:[\p{L}\d:.\-]+ ){0,3}(?:taymer|zəngli saat|həyəcan saat|oyadıcı|xatırlatma)\p{L}* (?:dayandır|ləğv et|sil|söndür|at)(?: [\p{L}\d]+){0,2}$|^(?:dayandır|ləğv et|sil|söndür) (?:taymer|zəngli saat|həyəcan saat)\p{L}*$/u,
];
// right after a Done alarm or timer card only: "undo", "cancel", "make it 8"
const BARE = [/^(?:undo(?: that| it)?|(?:cancel|dismiss)(?: it| that| this)?|snooze(?: it)?)$/, /^(?:отмени(?: его| её| это)?|отмена|удали(?: его| её| это)?)$/u, /^(?:ləğv et|sil|(?:onu|bunu) (?:ləğv et|sil))$/u];
const RESET: [RegExp, "en" | "ru" | "az"][] = [[/^(?:make|change|move|set) it(?: to)? (.+)$/, "en"], [/^(?:сделай|поставь|перенеси) (?:его|её|это) (.+)$/u, "ru"], [/^(?:onu|bunu) (.+?)(?: (?:et|dəyiş|qoy|elə))$/u, "az"]];

/** What the page does with a text. now: for "today" times that are over. afterDone: the newest card is a Done alarm or timer (only then "undo", "cancel" and "make it 8" are about it). */
export function route(text: string, now: number = Date.now(), afterDone: boolean | "gone" = false): Route {
  const t = clean(text);
  if (!t || t.length > 120) return null;
  const c = exactCommand(t);
  if (c) return c.kind === "alarm" && c.today && todayPassed(c, now) ? { local: "past" } : { cmd: c }; // "today at 7" when 7 is over: not moved to tomorrow
  if (/[?？]/.test(t)) return null; // a question
  const f = forms(t);
  if (!f) return null;
  const [a, z] = f;
  if (STOP.some((re) => re.test(z) || candidates(a).some(({ x }) => re.test(x)))) return { local: "stop" }; // also "can you cancel my alarm"
  if (afterDone) {
    const hit: Route = { local: afterDone === "gone" ? "gone" : "change" }; // "gone": the card's alarm is already gone, so the answer says so
    if (BARE.some((re) => re.test(a) || re.test(z))) return hit;
    for (const [re, l] of RESET) { const m = re.exec(l === "az" ? z : a); if (m && clock(m[1], l)) return hit; } // only when the rest is a clock time
  }
  if (ASK_EN.test(a) || ASK_RU.test(a) || ASK_AZ.test(z)) return null;
  if (!shaped(a, z)) return null;
  if (REPEAT.test(a) || REPEAT.test(z)) return { local: "repeat" };
  if (REMIND.test(a) || REMIND.test(z)) return { local: "text" }; // a reminder: its text cannot be kept
  return { local: "unparsed" };
}
