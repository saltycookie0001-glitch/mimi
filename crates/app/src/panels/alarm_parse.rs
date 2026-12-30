//! Turns typed text into an alarm (mimi-1.2: alarm-parse.ts), in English, Russian and Azerbaijani:
//! "12:00 Meeting", "9:30pm call mom", "in 25 min Tea", "every mon, wed 18:00 Football", "через 25 мин Чай",
//! "по будням 9:30", "в 9 вечера", "25 dəq sonra Çay", "hər gün 7:00", "axşam 9".
// ponytail: whole words separated by spaces; 1.2 used regular expressions that also cut inside "word,word".

use chrono::{DateTime, Datelike, Days, TimeZone};
use mimi_core::alarms::wall_times;

#[derive(PartialEq, Debug)]
pub struct Parsed {
    /// Empty: no name was typed.
    pub label: String,
    pub at: i64,
    pub days: Vec<u8>,
}

#[derive(PartialEq, Debug)]
pub enum Refused {
    Range,
    NoTime,
    BadTime,
}

struct Word {
    typed: String,
    /// Lower case, all forms of i as "i", no comma or full stop at the end.
    plain: String,
    used: bool,
    /// Its place in the input, and whether a space came before it there ("bread,milk" is two words without one).
    at: usize,
    spaced: bool,
}

fn plain(s: &str) -> String {
    let folded: String = s.chars().map(|c| if matches!(c, 'İ' | 'I' | 'ı') { 'i' } else { c }).collect();
    folded.to_lowercase().trim_end_matches([',', '.', ';', ':', '!', '?', '-']).to_owned()
}

/// The words: split at spaces, and after a comma that is not inside a number ("mon,wed" is two, "1,5" is one).
fn split(input: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    for word in input.split_whitespace() {
        let (bytes, mut from, first) = (word.as_bytes(), 0, out.len());
        for (i, _) in word.match_indices(',') {
            if !(i > 0 && bytes[i - 1].is_ascii_digit() && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) {
                out.push((&word[from..=i], out.len() == first));
                from = i + 1;
            }
        }
        if from < word.len() {
            out.push((&word[from..], out.len() == first));
        }
    }
    out
}

/// The words at `i` when they are `phrase` (words split by spaces, choices by "|"): how many.
fn phrase(words: &[Word], i: usize, phrases: &str) -> Option<usize> {
    phrases.split('|').find_map(|p| {
        let parts: Vec<&str> = p.split(' ').collect();
        parts.iter().enumerate().all(|(k, part)| words.get(i + k).is_some_and(|w| !w.used && w.plain == plain(part))).then_some(parts.len())
    })
}

fn take(words: &mut [Word], i: usize, n: usize) {
    words.iter_mut().skip(i).take(n).for_each(|w| w.used = true);
}

/// Splits "25min" into the number and the rest.
fn number(s: &str) -> Option<(f64, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(s.len());
    s[..end].replace(',', ".").parse().ok().map(|n| (n, &s[end..]))
}

/// Minutes per unit.
fn unit(s: &str) -> Option<f64> {
    if ["m", "min", "mins", "minute", "minutes", "м"].contains(&s) || s.starts_with("мин") || s.starts_with("dəq") {
        Some(1.0)
    } else {
        (["h", "hr", "hrs", "hour", "hours", "ч", "saat"].contains(&s) || s.starts_with("час")).then_some(60.0)
    }
}

/// "in 25 min", "через 2 часа", "25 dəq sonra": takes the words, gives the minutes.
fn relative(words: &mut [Word]) -> Option<f64> {
    for i in 0..words.len() {
        let lead = usize::from(phrase(words, i, "in|через").is_some());
        let Some((n, rest)) = words.get(i + lead).and_then(|w| number(&w.plain)) else { continue };
        let (per, mut len) = if rest.is_empty() {
            let Some(per) = words.get(i + lead + 1).and_then(|w| unit(&w.plain)) else { continue };
            (per, lead + 2)
        } else {
            let Some(per) = unit(rest) else { continue };
            (per, lead + 1)
        };
        if lead == 0 {
            // Azerbaijani: the number comes first and "sonra" (later) ends it.
            if phrase(words, i + len, "sonra").is_none() {
                continue;
            }
            len += 1;
        }
        take(words, i, len);
        return Some(n * per);
    }
    None
}

const AZ_DAYS: [&str; 7] = ["bazar|baz", "bazar ertəsi|b.e|be", "çərşənbə axşamı|ç.a|ça", "çərşənbə|çər", "cümə axşamı|c.a|ca", "cümə|cüm", "şənbə|şən"];
const RU_DAYS: [&[&str]; 7] = [&["воскр", "вс"], &["понед", "пн"], &["втор", "вт"], &["сред", "ср"], &["четв", "чт"], &["пятн", "пт"], &["субб", "сб"]];
const EN_DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// One day name at `i` of the list of one language: (day, words). "Cümə axşamı" (Thursday) is tried before "cümə".
fn day_at(words: &[Word], i: usize, lang: usize) -> Option<(u8, usize)> {
    let word = words.get(i).filter(|w| !w.used)?;
    let p = word.plain.as_str();
    match lang {
        0 => EN_DAYS.iter().position(|d| p.starts_with(d)).map(|d| (d as u8, 1)),
        1 => RU_DAYS.iter().position(|d| p.starts_with(d[0]) || p == d[1]).map(|d| (d as u8, 1)),
        _ => (0..7u8).filter_map(|d| phrase(words, i, AZ_DAYS[usize::from(d)]).map(|n| (d, n))).max_by_key(|(_, n)| *n),
    }
}

/// "every mon, wed", "по пн и ср", "hər bazar ertəsi və cümə".
fn named_days(words: &mut [Word]) -> Vec<u8> {
    for i in 0..words.len() {
        let lead = &words[i];
        let lang = match lead.plain.as_str() {
            "every" => 0,
            "по" => 1,
            p if p.starts_with("кажд") => 1,
            "hər" => 2,
            _ => continue,
        };
        let (mut at, mut days) = (i + 1, Vec::new());
        loop {
            if let Some((d, n)) = day_at(words, at, lang) {
                days.push(d);
                at += n;
            } else if !days.is_empty() && phrase(words, at, "and|&|и|və").is_some() && day_at(words, at + 1, lang).is_some() {
                at += 1;
            } else {
                break;
            }
        }
        if !days.is_empty() {
            take(words, i, at - i);
            days.sort_unstable();
            days.dedup();
            return days;
        }
    }
    Vec::new()
}

/// Takes the first of `phrases`.
fn find(words: &mut [Word], phrases: &str) -> bool {
    let found = (0..words.len()).find_map(|i| phrase(words, i, phrases).map(|n| (i, n)));
    if let Some((i, n)) = found {
        take(words, i, n);
    }
    found.is_some()
}

/// "по будням", "по будним дням".
fn on_work_days(words: &mut [Word]) -> bool {
    let found = (0..words.len()).find(|&i| phrase(words, i, "по").is_some() && words.get(i + 1).is_some_and(|w| !w.used && w.plain.starts_with("будн")));
    if let Some(i) = found {
        take(words, i, 2 + usize::from(phrase(words, i + 2, "дням|дни").is_some()));
    }
    found.is_some()
}

fn repeat(words: &mut [Word]) -> Vec<u8> {
    if find(words, "every day|everyday|daily|каждый день|ежедневно|hər gün|hərgün|gündəlik") {
        return vec![0, 1, 2, 3, 4, 5, 6];
    }
    if find(words, "every weekday|every weekdays|weekdays|будни|каждый будний день|hər iş günü|iş günləri|iş günü") || on_work_days(words) {
        return vec![1, 2, 3, 4, 5];
    }
    named_days(words)
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Am,
    Pm,
    Night,
}

fn part(s: &str) -> Option<Part> {
    match s {
        "am" | "утра" => Some(Part::Am),
        "pm" | "дня" | "вечера" => Some(Part::Pm),
        "ночи" => Some(Part::Night),
        _ if s == plain("səhər") => Some(Part::Am),
        _ if s == plain("gündüz") || s == plain("axşam") => Some(Part::Pm),
        _ if s == plain("gecə") => Some(Part::Night),
        _ => None,
    }
}

/// A clock time: "9", "9:30", "9.30", "9pm".
struct Clock {
    at: usize,
    len: usize,
    hour: u32,
    minute: u32,
    /// The separator of the minutes.
    sep: Option<char>,
    part: Option<Part>,
    lead: bool,
}

fn clock(words: &[Word], i: usize) -> Option<Clock> {
    let word = words.get(i).filter(|w| !w.used)?;
    let s = word.plain.as_str();
    let digits = |s: &str| s.len() <= 2 && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let end = s.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.').unwrap_or(s.len());
    let (time, tail) = s.split_at(end);
    let (hour, minute, sep) = match time.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 && digits(m) => (h, m.parse().ok()?, time.chars().find(|c| !c.is_ascii_digit())),
        Some(_) => return None,
        None => (time, 0, None),
    };
    if !digits(hour) {
        return None;
    }
    let mut found = Clock { at: i, len: 1, hour: hour.parse().ok()?, minute, sep, part: None, lead: false };
    if !tail.is_empty() {
        found.part = Some(part(tail)?);
    } else if let Some(p) = words.get(i + 1).filter(|w| !w.used).and_then(|w| part(&w.plain)) {
        (found.part, found.len) = (Some(p), 2);
    }
    if i > 0 && !words[i - 1].used && ["at", "saat", "в"].contains(&words[i - 1].plain.as_str()) {
        (found.at, found.len, found.lead) = (i - 1, found.len + 1, true);
    }
    Some(found)
}

/// Azerbaijani names the part of the day first ("axşam 9", "səhər saat 7:30"): the time that follows it.
fn part_first(words: &mut [Word]) -> Option<Clock> {
    for i in 0..words.len() {
        let first = ["səhər", "gündüz", "axşam", "gecə"].iter().any(|p| phrase(words, i, p).is_some());
        let skip = i + 1 + usize::from(phrase(words, i + 1, "saat").is_some());
        let Some(mut found) = first.then(|| clock(words, skip)).flatten() else { continue };
        // With another full time typed, the word belongs to the name ("səhər 5 km qaç 7:30").
        let other = (0..words.len()).any(|j| j != skip && clock(words, j).is_some_and(|c| c.sep == Some(':')));
        if other && found.sep.is_none() {
            continue;
        }
        // "axşam 21:00" is 24 h already.
        if !(found.sep.is_some() && found.hour > 12) {
            found.part = part(&words[i].plain);
        }
        (found.len, found.at, found.lead) = (skip - i + 1, i, true);
        return Some(found);
    }
    None
}

pub fn parse<Tz: TimeZone>(input: &str, now: DateTime<Tz>) -> Result<Parsed, Refused> {
    let mut words: Vec<Word> = split(input).into_iter().enumerate().map(|(at, (w, spaced))| Word { typed: w.to_owned(), plain: plain(w), used: false, at, spaced }).collect();
    let label = |words: &[Word]| {
        let mut rest: Vec<&Word> = words.iter().filter(|w| !w.used).collect();
        if rest.len() > 1 && ["at", "for", "to", "saat", "в", "на", "к"].contains(&rest[0].plain.as_str()) {
            rest.remove(0);
        }
        let mut out = String::new();
        for (i, w) in rest.iter().enumerate() {
            // The name keeps the owner's spelling: no space where none was typed.
            if i > 0 && (w.spaced || w.at != rest[i - 1].at + 1) {
                out.push(' ');
            }
            out.push_str(&w.typed);
        }
        out
    };
    if let Some(min) = relative(&mut words) {
        if !(1.0..=1440.0).contains(&min) {
            return Err(Refused::Range);
        }
        return Ok(Parsed { label: label(&words), at: now.timestamp_millis() + (min * 60_000.0).round() as i64, days: Vec::new() });
    }
    let days = repeat(&mut words);
    let ahead = if find(&mut words, "tomorrow|завтра|sabah") {
        1
    } else if find(&mut words, "послезавтра|birisi gün|biri gün") {
        2
    } else {
        0
    };
    let time = part_first(&mut words).or_else(|| {
        // The most time-like number: "at 9pm" beats "15:00" beats "10.50".
        let score = |c: &Clock| {
            u8::from(c.lead || c.part.is_some()) * 3
                + match c.sep {
                    Some(':') => 2,
                    Some(_) => 1,
                    None => 0,
                }
        };
        let all = (0..words.len()).filter_map(|i| clock(&words, i)).filter(|c| c.sep.is_some() || c.part.is_some());
        all.fold(None, |best: Option<Clock>, c| if best.as_ref().is_none_or(|b| score(&c) > score(b)) { Some(c) } else { best })
    });
    let time = time.ok_or(Refused::NoTime)?;
    take(&mut words, time.at, time.len);
    let mut hour = time.hour;
    if time.hour > 23 || time.minute > 59 || (time.part.is_some() && time.hour > 12) {
        return Err(Refused::BadTime);
    }
    match time.part {
        Some(Part::Pm) if hour < 12 => hour += 12,
        Some(Part::Am) if hour == 12 => hour = 0,
        // "в 11 ночи" = 23:00, "в 3 ночи" = 03:00
        Some(Part::Night) => {
            hour = if hour == 12 {
                0
            } else if hour >= 6 {
                hour + 12
            } else {
                hour
            }
        }
        _ => {}
    }
    // The next instant of that clock time on a day: a time the spring day skips is an hour later, and in the repeated
    // autumn hour the second one still counts when the first has passed.
    let (tz, today, mins) = (now.timezone(), now.date_naive(), hour * 60 + time.minute);
    let on = |add: u64| wall_times(&tz, today.checked_add_days(Days::new(add))?, mins).find(|t| *t > now);
    let at = if days.is_empty() {
        // 12:00 when it is already 13:00 means tomorrow.
        on(ahead).or_else(|| on(ahead + 1))
    } else {
        (ahead..ahead + 8).filter_map(&on).find(|t| days.contains(&(t.weekday().num_days_from_sunday() as u8)))
    };
    Ok(Parsed { label: label(&words), at: at.ok_or(Refused::BadTime)?.timestamp_millis(), days })
}

#[cfg(test)]
#[path = "alarm_parse_tests.rs"]
mod tests;
