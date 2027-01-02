//! Typed text becomes a task: title, day, time (mimi-1.2: task-parse.ts). Strict: a time must be plainly a time ("at 5",
//! "5pm", "15:00", "через 25 мин"); a bare number stays in the title. What the preview shows is what is saved.

use super::time::{clock, is, seconds, weekday_of};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use std::sync::atomic::{AtomicU32, Ordering};

use super::MAX_TITLE;

#[derive(PartialEq, Debug, Clone)]
pub struct Parsed {
    pub text: String,
    pub date: NaiveDate,
    /// Minutes of the day.
    pub time: Option<u32>,
    /// The text named the day (or a length of time like "in 25 min").
    pub has_day: bool,
    pub has_time: bool,
    /// No day was named and the time had passed: the task is for tomorrow (the preview says so).
    pub rolled: bool,
    /// A day was named, it is today, and the time has passed.
    pub past: bool,
    /// The words that were read (byte ranges of "norm"), for the highlight.
    pub marks: Vec<(usize, usize)>,
    pub norm: String,
}

/// "HH:MM".
pub fn hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// Composed letters (NFC).
fn nfc(s: &str) -> String {
    use w62::Win32::Globalization::{NormalizationC, NormalizeString};
    let wide: Vec<u16> = s.encode_utf16().collect();
    if wide.is_empty() {
        return String::new();
    }
    let mut out = vec![0u16; wide.len() * 3 + 16];
    // SAFETY: both buffers live for the call and their lengths are passed with them.
    let n = unsafe { NormalizeString(NormalizationC, &wide, Some(&mut out)) };
    // A lone surrogate or the like: the text stays as typed.
    if n <= 0 { s.to_owned() } else { String::from_utf16_lossy(&out[..n as usize]) }
}

/// The text as it is read: NFC, the Azerbaijani schwa typed as U+01DD or U+018E, no hidden marks (U+200D joins emoji
/// and stays), a no-break space is a space. The marks of a parse index this text.
pub fn norm_text(s: &str) -> String {
    let fixed: String = nfc(s)
        .chars()
        .filter_map(|c| match c {
            '\u{01DD}' => Some('ə'),
            '\u{018E}' => Some('Ə'),
            '\u{200B}' | '\u{200C}' | '\u{200E}' | '\u{200F}' | '\u{00AD}' | '\u{2060}' | '\u{FEFF}' => None,
            '\u{00A0}' => Some(' '),
            c => Some(c),
        })
        .collect();
    nfc(&fixed)
}

/// Lower case that keeps Azerbaijani İ as a plain i.
fn low(s: &str) -> String {
    s.replace('İ', "i").to_lowercase().replace('\u{0307}', "")
}

/// A word without the brackets, quotes and marks around it.
fn bare(s: &str) -> &str {
    s.trim_start_matches(['(', '"', '\'', '«', '[', '{']).trim_end_matches([')', '"', '\'', '»', ']', '}', '.', ',', ';', ':', '!', '?'])
}

/// A weekday of an Azerbaijani phrase: "cümə günü", also without the special letters ("cume gunu"). A one-word name
/// without them needs the "gunu" after it, so that ordinary words stay in the title.
fn az_weekday(p: &str, on: bool, prev: &str, lang: usize) -> Option<u32> {
    const FULL: [(&str, u32); 7] = [("bazar", 0), ("bazar ertəsi", 1), ("çərşənbə axşamı", 2), ("çərşənbə", 3), ("cümə axşamı", 4), ("cümə", 5), ("şənbə", 6)];
    let fold = |w: &str| low(w).replace('ə', "e").replace('ü', "u").replace('ö', "o").replace('ı', "i").replace('ş', "s").replace('ç', "c").replace('ğ', "g");
    let (core, suffix) = [" günü", " gün", " gunu", " gun"].iter().find_map(|s| p.strip_suffix(s).map(|c| (c, true))).unwrap_or((p, false));
    weekday_of(core, on, prev, lang).or_else(|| {
        let f = fold(core);
        FULL.iter().find(|(name, _)| fold(name) == f && (name.contains(' ') || suffix)).map(|(_, d)| *d)
    })
}

const LEAD: &str = r"^(?:at|on|by|until|before|next|this|в|во|на|к|до|около|saat|bu|следующ\p{L}+|ближайш\p{L}+|növbəti)$";
/// "next friday" is never today.
const NEXT: &str = r"(?i)^(?:next|следующ\p{L}+|ближайш\p{L}+|növbəti)$";
const MARKET: &str = r"^(?:alış|alver|ticarət|ərzaq|meyvə|tərəvəz|qiymət)";
/// "по вторникам", "every monday": a habit, not a day.
const EVERY: &str = r"(?i)^(?:по|каждый|каждую|каждое|every|each|hər)$";
/// "at 5 min" is a length of time, not 17:00.
const MINUTES: &str = r"^(?:min|mins|minute|minutes|мин\p{L}*|dəq\p{L}*)$";
const DAY_OFF: [&str; 3] = [r"^(?:today|сегодня|bu gün)$", r"^(?:tomorrow|завтра|sabah)$", r"^(?:day after tomorrow|послезавтра|birisi gün|biri gün)$"];

fn day_off(p: &str) -> Option<i64> {
    DAY_OFF.iter().position(|r| is(r, p)).map(|i| i as i64)
}

#[derive(Clone, Copy, Default)]
struct Cand {
    i: usize,
    j: usize,
    score: f64,
    h: u32,
    min: u32,
    off: Option<i64>,
    rel: u32,
    amb: bool,
    bare: bool,
    pm: bool,
}

/// How plainly the phrase is a time (None: not, or not plain enough) and its parts.
fn time_of(p: &str, order: [usize; 3]) -> Option<Cand> {
    let mut p = p.to_owned();
    for lang in order {
        let rel = super::time::re([r"^in (.+)$", r"^через (.+)$", r"^(.+) sonra$"][lang]).captures(&p);
        // "in 2" alone stays in the title: a length of time needs its unit
        if let Some(s) = rel.filter(|c| !is(r"^\d+$", c[1].trim())).and_then(|c| seconds(&c[1], lang)) {
            return Some(Cand { score: 2.5, rel: s, ..Cand::default() });
        }
        // "at 9.30" is "at 9:30" (only after a preposition: "costs 9.30" is a price)
        p = super::time::re(r"((?:^|\s)(?:at|by|around|about|в|во|к|около|saat)\s+\d{1,2})\.(\d{2})$").replace(&p, "$1:$2").into_owned();
        let ampm = is(r"\d\s?(?:a\.?m\.?|p\.?m\.?)($|[^\p{L}])", &p);
        let minutes = is(r"\d{1,2}[:.]\d{2}", &p);
        if !minutes && !ampm && is(r"\d{3,}", &p) {
            continue; // "at 930", "в 2026 году": without a colon or am/pm a time has at most two digits
        }
        let Some(c) = clock(&p, lang) else { continue };
        let colon = is(r"\d{1,2}:\d{2}", &p);
        let prep = is(r"(?:^|\s)(?:at|by|around|about|в|во|к|около|saat)\s+\d", &p);
        let part = is(r"\d.*(?:утра|утром|дня|днём|днем|вечера|вечером|ночи|ночью|səhər|gündüz|axşam|gecə|morning|afternoon|evening|night)|(?:səhər|gündüz|axşam|gecə)\s+(?:saat\s+)?\d", &p);
        let noon = || {
            let rest = super::time::re(r"(?:tomorrow|today|завтра|сегодня|sabah|bu gün) ?").replace(&p, "").trim().to_owned();
            is(r"^(?:(?:at|в|saat) )?(?:noon|midnight|полдень|полночь|günorta|gecə yarısı)$", &rest)
        };
        let score = if colon || ampm {
            3.0
        } else if prep {
            2.5
        } else if part || noon() {
            2.0
        } else {
            continue;
        };
        // "at 5" may mean the evening: parse picks 17:00 when 05:00 has passed and 17:00 has not
        let amb = score == 2.5 && !colon && !ampm && !part && (1..=11).contains(&c.h);
        // a bare H:MM counts only at the end of the text or after a lead word (the caller checks the place)
        let bare = score == 3.0 && !ampm && !c.tomorrow && !c.today && !p.contains(char::is_whitespace);
        // az: "saat 3" is 15:00 (small hours are the afternoon in daily speech)
        let pm = lang == 2 && amb && c.h <= 6;
        let off = if c.tomorrow {
            Some(1)
        } else if c.today {
            Some(0)
        } else {
            None
        };
        return Some(Cand { score, h: c.h, min: c.min, off, amb, bare, pm, ..Cand::default() });
    }
    None
}

struct Day {
    i: usize,
    j: usize,
    off: Option<i64>,
    wd: Option<u32>,
    next: bool,
}

/// Counts `forget`: a `warm` that was still building then frees its own work.
static FORGOTTEN: AtomicU32 = AtomicU32::new(0);

/// Frees what `warm` built.
pub fn forget() {
    FORGOTTEN.fetch_add(1, Ordering::SeqCst);
    super::time::forget();
}

/// Builds the patterns before the first typed letter: run on a thread of its own when a field gets the focus.
pub fn warm() {
    let round = FORGOTTEN.load(Ordering::SeqCst);
    const SAMPLES: [&str; 12] = [
        "call mom tomorrow at 9:30 pm",
        "tea in 2 hours 15 minutes",
        "rent on next friday 5pm",
        "gym at half past nine in the evening",
        "pay 5 march noon",
        "позвонить завтра в 9 утра",
        "чай через 2 часа",
        "встреча в следующий понедельник вечером",
        "отчет 5 марта в полдень",
        "sabah saat 9 da zəng",
        "2 saat sonra çay",
        "cümə günü axşam 7",
    ];
    let now = chrono::Local::now().naive_local();
    for (i, sample) in SAMPLES.iter().enumerate() {
        parse_task(sample, now, i % 3);
    }
    if FORGOTTEN.load(Ordering::SeqCst) != round {
        super::time::forget();
    }
}

/// lang: the language on screen (0 EN, 1 RU, 2 AZ); it is tried first, the others still work.
pub fn parse_task(input: &str, now: NaiveDateTime, lang: usize) -> Parsed {
    let norm = norm_text(input);
    let toks: Vec<(usize, &str)> = norm.split_whitespace().map(|s| (s.as_ptr() as usize - norm.as_ptr() as usize, s)).collect();
    // ponytail: the parse looks at every phrase; a typed task is cut at 140 characters, so this stays small.
    let n = toks.len().min(MAX_TITLE);
    let mut order = [lang, 0, 0];
    for (slot, l) in order[1..].iter_mut().zip((0..3).filter(|l| *l != lang)) {
        *slot = l;
    }
    let bare_low = |k: usize| toks.get(k).map_or_else(String::new, |t| low(bare(t.1)));
    let phrase = |i: usize, j: usize| (i..=j).map(bare_low).collect::<Vec<_>>().join(" ");
    let is_day = |p: &str| day_off(p).is_some() || weekday_of(p, true, "", lang).is_some();
    let mut best: Option<Cand> = None;
    for i in 0..n {
        for j in (i..=(i + 4).min(n - 1)).rev() {
            let Some(c) = time_of(&phrase(i, j), order) else { continue };
            if c.rel == 0 && is(MINUTES, &bare_low(j + 1)) {
                continue;
            }
            if c.bare && j + 1 < n && !(i > 0 && is(LEAD, &bare_low(i - 1))) && !is_day(&phrase(j + 1, j + 1)) {
                continue;
            }
            let score = c.score + (j - i) as f64 * 0.3 + i as f64 * 0.001;
            if best.is_none_or(|b| score > b.score) {
                best = Some(Cand { i, j, score, ..c });
            }
        }
    }
    // a separate day word ("friday", "завтра"), the nearest one to the time; the time words may carry their own day
    let mut day: Option<Day> = None;
    if best.is_none_or(|b| b.off.is_none()) {
        let at = best.map_or(n, |b| b.i);
        for i in 0..n {
            for j in (i..=(i + 2).min(n - 1)).rev() {
                if best.is_some_and(|b| i <= b.j && j >= b.i) {
                    continue;
                }
                let p = phrase(i, j);
                let prev = if i > 0 { bare_low(i - 1) } else { String::new() };
                let on = prev == "on" || is(r"^(?:в|во|к|до|на|по)$", &prev);
                let off = day_off(&p);
                let wd = if off.is_none() { az_weekday(&p, on, &prev, lang) } else { None };
                if off.is_none() && wd.is_none() {
                    continue;
                }
                if wd == Some(0) && p == "bazar" && is(MARKET, &bare_low(j + 1)) {
                    continue; // "Bazar alış-verişi": a market, not Sunday
                }
                if i > 0 && is(EVERY, toks[i - 1].1) {
                    continue;
                }
                let near = day.as_ref().map_or(usize::MAX, |x| x.i.abs_diff(at));
                if i.abs_diff(at) <= near {
                    day = Some(Day { i, j, off, wd, next: i > 0 && is(NEXT, toks[i - 1].1) });
                }
                break;
            }
        }
    }
    // the date and the time
    let now_min = now.hour() * 60 + now.minute();
    let mut time = None;
    let mut off = best.and_then(|b| b.off).or_else(|| day.as_ref().and_then(|d| d.off));
    let (mut rolled, mut past, mut has_day) = (false, false, off.is_some());
    let date;
    if let Some(rel) = best.map(|b| b.rel).filter(|r| *r > 0) {
        let at = super::list::after(now, i64::from(rel));
        // up to the next whole minute
        let at = if at.second() > 0 || at.nanosecond() > 0 { at + Duration::seconds(60 - i64::from(at.second())) } else { at };
        time = Some(at.hour() * 60 + at.minute());
        date = at.date();
        has_day = true;
    } else {
        if let Some(b) = best {
            time = Some((b.h + if b.pm { 12 } else { 0 }) * 60 + b.min);
        }
        let today_wd = now.weekday().num_days_from_sunday();
        let wd = day.as_ref().and_then(|d| d.wd);
        if let Some(wd) = wd {
            off = Some(i64::from((wd + 7 - today_wd) % 7));
            has_day = true;
        }
        if let Some(b) = best.filter(|b| b.amb && off.unwrap_or(0) == 0 && b.h * 60 + b.min < now_min && (b.h + 12) * 60 + b.min >= now_min) {
            time = Some((b.h + 12) * 60 + b.min);
        }
        // "friday" said on a Friday after that time, or "next friday": a week on
        if wd.is_some() && off == Some(0) && (time.is_some_and(|t| t < now_min) || day.as_ref().is_some_and(|d| d.next)) {
            off = Some(7);
        }
        match off {
            None if time.is_some_and(|t| t < now_min) => {
                off = Some(1);
                rolled = true;
            }
            Some(0) => past = time.is_some_and(|t| t < now_min),
            _ => {}
        }
        date = now.date() + Duration::days(off.unwrap_or(0));
    }
    // the words that were read leave the title, also a lead word right before them ("at", "on", "в")
    let mut drop = vec![false; toks.len()];
    let mut spans = Vec::new();
    for (i, j) in [best.map(|b| (b.i, b.j)), day.as_ref().map(|d| (d.i, d.j))].into_iter().flatten() {
        let mut lead = if i > 0 && is(LEAD, &bare_low(i - 1)) && !drop[i - 1] { i - 1 } else { i };
        // "в следующий понедельник": the "в" goes too
        while lead < i && lead > 0 && is(NEXT, toks[lead].1) && is(LEAD, &bare_low(lead - 1)) && !drop[lead - 1] {
            lead -= 1;
        }
        drop[lead..=j].fill(true);
        spans.push((lead, j));
    }
    spans.sort_by_key(|s| s.0);
    let mut marks: Vec<(usize, usize)> = Vec::new();
    for (a, b) in spans {
        let (from, to) = (toks[a].0, toks[b].0 + toks[b].1.len());
        match marks.last_mut() {
            Some(last) if from <= last.1 + 1 => last.1 = to,
            _ => marks.push((from, to)),
        }
    }
    let kept: Vec<&str> = toks.iter().zip(&drop).filter(|(_, d)| !**d).map(|(t, _)| t.1).collect();
    let text = kept.join(" ");
    let text = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-' | '–' | '—'));
    let mut chars = text.chars();
    let text = match chars.next() {
        Some('i') if lang == 2 => format!("İ{}", chars.as_str()),
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    };
    let text = text.chars().take(MAX_TITLE).collect::<String>().trim_end().to_owned();
    Parsed { text, date, has_time: time.is_some(), time, has_day, rolled, past, marks, norm }
}
