//! Words for a clock time, a length of time and a weekday in English, Russian and Azerbaijani (mimi-1.2: ask-time.ts and
//! alarm-parse.ts weekdayOf). Strict: the WHOLE text must be a time, else None. Languages: 0 EN, 1 RU, 2 AZ.

use regex::Regex;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

static CACHE: Mutex<Option<HashMap<String, Arc<Regex>>>> = Mutex::new(None);

/// A compiled pattern; each is built once and kept until `forget` (the patterns are a fixed set).
pub(super) fn re(pattern: &str) -> Arc<Regex> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_default();
    if let Some(found) = map.get(pattern) {
        return found.clone();
    }
    let made = Arc::new(Regex::new(pattern).expect("a fixed pattern"));
    map.insert(pattern.to_owned(), made.clone());
    made
}

/// Frees the patterns (about 25 MB): they are built again at the next use.
pub(super) fn forget() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) fn is(pattern: &str, text: &str) -> bool {
    re(pattern).is_match(text)
}

/// Replaces a whole word (no letter right before or after it).
fn word(text: &str, pattern: &str, with: &str) -> String {
    let r = re(&format!(r"(^|[^\p{{L}}])(?:{pattern})($|[^\p{{L}}])"));
    r.replace_all(text, |c: &regex::Captures| format!("{}{with}{}", &c[1], &c[c.len() - 1])).into_owned()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Clock {
    pub h: u32,
    pub min: u32,
    pub tomorrow: bool,
    pub today: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    None,
    Morning,
    Afternoon,
    Evening,
    Tonight,
    Night,
}

/// (hour, minutes) from the typed number, "am"/"pm" and the part of the day. None when they contradict each other.
fn hour_of(h: u32, min: u32, ap: &str, part: Part) -> Option<(u32, u32)> {
    use Part::{Afternoon, Evening, Morning, Night, Tonight};
    if min > 59 || h > 23 {
        return None;
    }
    if !ap.is_empty() {
        let night = matches!(part, Night | Tonight);
        if !(1..=12).contains(&h) || (part != Part::None && !night && (part == Morning) != (ap == "am")) {
            return None;
        }
        if night && !(if ap == "am" { h == 12 || h <= 5 } else { (9..=11).contains(&h) }) {
            return None;
        }
        return Some((if ap == "pm" { h % 12 + 12 } else { h % 12 }, min));
    }
    if part == Part::None {
        return Some((h, min));
    }
    if !(1..=12).contains(&h) {
        return None;
    }
    let h = match part {
        Morning => Some(if h == 12 { 0 } else { h }),
        Afternoon => (h == 12 || h <= 6).then(|| if h == 12 { 12 } else { h + 12 }),
        Evening => (h == 12 || h >= 4).then(|| if h == 12 { 0 } else { h + 12 }),
        Tonight => Some(if h == 12 {
            0
        } else if h <= 4 {
            h
        } else {
            h + 12
        }),
        _ => (h == 12 || h <= 5 || h >= 9).then(|| {
            if h == 12 {
                0
            } else if h <= 5 {
                h
            } else {
                h + 12
            }
        }),
    };
    h.map(|h| (h, min))
}

const EN_W: [&str; 12] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
const RU_W: [&str; 12] = ["час", "два", "три", "четыре", "пять", "шесть", "семь", "восемь", "девять", "десять", "одиннадцать", "двенадцать"];
/// "в половине восьмого" = 7:30; "первого" (12:30) is left out: it is not clear.
const RU_GEN: [&str; 12] = ["", "второго", "третьего", "четвертого", "пятого", "шестого", "седьмого", "восьмого", "девятого", "десятого", "одиннадцатого", "двенадцатого"];
const AZ_W: [&str; 12] = ["bir", "iki", "üç", "dörd", "beş", "altı", "yeddi", "səkkiz", "doqquz", "on", "on bir", "on iki"];

fn number(list: &[&str], w: &str) -> Option<u32> {
    list.iter().position(|x| *x == w).map(|i| i as u32 + 1)
}

fn half(t: &str, lang: usize) -> Option<(u32, u32)> {
    if lang == 0 {
        let c = re(r"^(half past|quarter past|quarter to) (\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)$").captures(t)?;
        let n = c[2].parse().ok().or_else(|| number(&EN_W, &c[2]))?;
        return match &c[1] {
            "quarter to" => (2..=12).contains(&n).then(|| (n - 1, 45)),
            which => (1..=12).contains(&n).then(|| (n, if which == "half past" { 30 } else { 15 })),
        };
    }
    if lang == 1 {
        let c = re(r"^(?:половине|пол) ?(\p{L}+)$").captures(t)?;
        return number(&RU_GEN, &c[1].replace('ё', "е")).map(|n| (n - 1, 30));
    }
    None
}

/// The text must be a time, the whole of it (the words for "today" and "tomorrow" included).
pub(super) fn clock(rest: &str, lang: usize) -> Option<Clock> {
    let day = ["tomorrow", "завтра", "sabah"][lang];
    let today_word = ["today", "сегодня", "bu gün"][lang];
    let part_re = [
        r"(?:(?:^| )(?:in the|this|at|for))?(^|[^\p{L}])(morning|afternoon|evening|tonight|night)($|[^\p{L}])",
        r"(^|[^\p{L}])(утра|утром|дня|днём|днем|вечера|вечером|ночи|ночью)($|[^\p{L}])",
        r"(?:(?:^| )bu)?(^|[^\p{L}])(səhər|gündüz|axşam|gecə)($|[^\p{L}])",
    ][lang];
    let prep = [r"^(?:at |for |by |around |about )", r"^(?:в |на |к |около |ровно )", r"^saat "][lang];
    let suffix = [r"^(?: ?o'?clock)?$", r"^(?: ?час(?:а|ов)?)?$", r"^(?:-?(?:də|da|dən|dan|ə|a|yə|ya))?$"][lang];
    let mut t = format!(" {rest} ");
    let tomorrow = is(&format!(r"(^|[^\p{{L}}]){day}($|[^\p{{L}}])"), &t);
    let today = is(&format!(r"(^|[^\p{{L}}]){today_word}($|[^\p{{L}}])"), &t);
    if tomorrow && today {
        return None;
    }
    // the first one only, as in mimi-1.2: "tomorrow for tomorrow" is not a time
    t = re(&format!(r"(^|[^\p{{L}}]){day}($|[^\p{{L}}])")).replace(&t, "${1} ${2}").into_owned();
    t = re(&format!(r"(^|[^\p{{L}}]){today_word}($|[^\p{{L}}])")).replace(&t, "${1} ${2}").into_owned();
    let mut part = Part::None;
    // "gecə yarısı" is midnight, not the night.
    let found = re(part_re).captures(&t).filter(|c| !(lang == 2 && &c[2] == "gecə" && t[c.get(2).map_or(0, |m| m.end())..].starts_with(" yarısı")));
    if let Some(c) = found {
        part = match &c[2] {
            "morning" | "утра" | "утром" | "səhər" => Part::Morning,
            "afternoon" | "дня" | "днём" | "днем" | "gündüz" => Part::Afternoon,
            "evening" | "вечера" | "вечером" | "axşam" => Part::Evening,
            "tonight" => Part::Tonight,
            _ => Part::Night,
        };
        let whole = c.get(0).map_or(0..0, |m| m.range());
        t.replace_range(whole, " ");
    }
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for _ in 0..2 {
        t = re(prep).replace(&t, "").into_owned(); // "for at 8" is what is left of "for tomorrow at 8"
    }
    // "tomorrow night at 1" could mean two nights: not guessed.
    let out =
        |r: Option<(u32, u32)>| r.filter(|(h, _)| !((tomorrow || today) && matches!(part, Part::Night | Part::Tonight | Part::Evening) && *h < 6)).map(|(h, min)| Clock { h, min, tomorrow, today });
    if is([r"^noon$", r"^полдень$", r"^günorta$"][lang], &t) {
        return out(Some((12, 0)));
    }
    if is([r"^midnight$", r"^полночь$", r"^gecə yarısı$"][lang], &t) {
        return if tomorrow { None } else { out(Some((0, 0))) };
    }
    if let Some((h, min)) = half(&t, lang) {
        return out(hour_of(h, min, "", part));
    }
    // number words for the hour, the small safe ones only
    let words: &[&str] = [&EN_W, &RU_W, &AZ_W][lang];
    // the longest first: "on bir" before "on"
    let mut order: Vec<usize> = (0..12).collect();
    order.sort_by_key(|i| std::cmp::Reverse(words[*i].len()));
    for i in order {
        let after = ["(?: |$)", "(?: |$)", "(?:də|da|dən|dan|ə|a|yə|ya)?$"][lang];
        if let Some(rest) = t.strip_prefix(words[i])
            && is(&format!("^{after}"), rest)
        {
            t = format!("{}{rest}", i + 1);
            break;
        }
    }
    let (h, min, ap, tail) = if let Some(c) = re(r"^(\d{1,2})(\d{2})$").captures(&t) {
        (c[1].to_owned(), c[2].to_owned(), String::new(), String::new())
    } else {
        let c = re(r"^(\d{1,2})(?:[:.](\d{2})| (\d{2}))?(?: ?(a\.?m\.?|p\.?m\.?))?(.*)$").captures(&t)?;
        let get = |i| c.get(i).map_or(String::new(), |m: regex::Match| m.as_str().to_owned());
        // " 30" followed by one more digit is not minutes
        if c.get(3).is_some() && get(5).starts_with(|x: char| x.is_ascii_digit()) {
            return None;
        }
        (get(1), if c.get(2).is_some() { get(2) } else { get(3) }, get(4), get(5))
    };
    let ap = match ap.chars().next() {
        Some('a') => "am",
        Some(_) => "pm",
        None => "",
    };
    if !is(suffix, &tail) || (!ap.is_empty() && lang != 0) {
        return None;
    }
    out(hour_of(h.parse().ok()?, min.parse().unwrap_or(0), ap, part))
}

// ---- lengths of time, in seconds ----

fn pre(s: &str, lang: usize) -> String {
    let mut s = s.to_owned();
    let swap = |s: &mut String, p: &str, with: &str| *s = re(p).replace(s, with).into_owned();
    if lang == 0 {
        swap(&mut s, r"^half (?:an? )?hour$", "30 minutes");
        swap(&mut s, r"^(?:an?|one) hour and a half$", "90 minutes");
        if let Some(c) = re(r"^(\d{1,4}) and a half hours?$").captures(&s) {
            s = format!("{} minutes", c[1].parse::<u32>().unwrap_or(0) * 60 + 30);
        }
        swap(&mut s, r"^an? (hour|minute|second)$", "1 $1");
        swap(&mut s, r"^(\d+)h(\d+)$", "$1 h $2 m");
        for (w, d) in [
            ("fifteen", "15"),
            ("one", "1"),
            ("two", "2"),
            ("three", "3"),
            ("four", "4"),
            ("five", "5"),
            ("six", "6"),
            ("seven", "7"),
            ("eight", "8"),
            ("nine", "9"),
            ("ten", "10"),
            ("twenty", "20"),
            ("thirty", "30"),
            ("forty five", "45"),
            ("forty", "40"),
            ("sixty", "60"),
        ] {
            swap(&mut s, &format!(r"\b{w}\b"), d);
        }
    } else {
        let whole: &[(&str, &str)] = if lang == 1 {
            &[(r"^(?:полчаса|пол часа)$", "30 минут"), (r"^полтора часа$", "90 минут"), (r"^час$", "1 час"), (r"^минуту$", "1 минуту"), (r"^секунду$", "1 секунду")]
        } else {
            &[(r"^yarım saat\p{L}*$", "30 dəqiqə"), (r"^bir saat yarım\p{L}*$", "90 dəqiqə")]
        };
        for (p, with) in whole {
            swap(&mut s, p, with);
        }
        let numbers: &[(&str, &str)] = if lang == 1 {
            &[
                ("сорок пять", "45"),
                ("одну|один", "1"),
                ("две|два", "2"),
                ("три", "3"),
                ("четыре", "4"),
                ("пять", "5"),
                ("десять", "10"),
                ("пятнадцать", "15"),
                ("двадцать", "20"),
                ("тридцать", "30"),
                ("сорок", "40"),
            ]
        } else {
            &[("qırx beş", "45"), ("on beş", "15"), ("bir", "1"), ("iki", "2"), ("üç", "3"), ("dörd", "4"), ("beş", "5"), ("on", "10"), ("iyirmi", "20"), ("otuz", "30"), ("qırx", "40")]
        };
        for (p, d) in numbers {
            s = word(&s, p, d);
        }
    }
    s.trim().to_owned()
}

/// A length of time in seconds (1 second to 24 hours), or None. A bare number is minutes.
pub(super) fn seconds(text: &str, lang: usize) -> Option<u32> {
    if is(r"\d,\d{3}($|\D)", text) {
        return None; // "1,000 seconds": a comma of thousands, not a decimal
    }
    let mut rest = pre(text.trim(), lang);
    if is(r"^\d+$", &rest) {
        rest.push_str([" m", " мин", " dəq"][lang]);
    }
    let units = [
        [r"^(?:h|hrs?|hours?)$", r"^(?:m|mins?|minutes?)$", r"^(?:s|secs?|seconds?)$"],
        [r"^(?:ч|час\p{L}*)$", r"^(?:м|мин\p{L}*)$", r"^(?:с|сек\p{L}*)$"],
        [r"^saat\p{L}*$", r"^dəq\p{L}*$", r"^san\p{L}*$"],
    ][lang];
    let (mut total, mut last) = (0.0f64, None);
    while !rest.is_empty() {
        let c = re(r"^(\d+(?:[.,]\d+)?) ?(\p{L}+)(?:,? (?:and|и|\+) |,? )?").captures(&rest)?;
        let i = units.iter().position(|u| is(u, &c[2]))?;
        if last.is_some_and(|l| i <= l) {
            return None; // the units out of order
        }
        last = Some(i);
        total += c[1].replace(',', ".").parse::<f64>().ok()? * [3600.0, 60.0, 1.0][i];
        let used = c[0].len();
        rest.drain(..used);
    }
    let total = total.round();
    (last.is_some() && (1.0..=86_400.0).contains(&total)).then_some(total as u32)
}

// ---- weekdays ----

const EN_FULL: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
/// The real case forms only: a stem also ate ordinary words.
const RU_FORMS: [(&[&str], &[&str]); 7] = [
    (&["воскресенье", "воскресенья", "воскресенью", "воскресеньем"], &["вс", "вск"]),
    (&["понедельник", "понедельника", "понедельнику", "понедельником", "понедельнике"], &["пн", "пнд"]),
    (&["вторник", "вторника", "вторнику", "вторником", "вторнике"], &["вт", "втр"]),
    (&["среда", "среду"], &["ср", "срд"]),
    (&["четверг", "четверга", "четвергу", "четвергом", "четверге"], &["чт", "чтв"]),
    (&["пятница", "пятницы", "пятнице", "пятницу", "пятницей"], &["пт", "птн"]),
    (&["суббота", "субботы", "субботе", "субботу", "субботой"], &["сб", "сбт"]),
];
const AZ_DAY: [&str; 7] = [r"baz(?:ar)?", r"bazar\s+ertəsi|b\.?\s?e", r"çərşənbə\s+axşamı|ç\.?\s?a", r"çərşənbə|çər", r"cümə\s+axşamı|c\.?\s?a", r"cümə|cüm", r"şənbə|şən"];

/// The weekday (0 = Sunday) that a whole word or phrase names. Full names always; the short forms only with "short"
/// (after "on" or a Russian preposition), because "sat", "mon" and "wed" are ordinary words too. prev: the word before.
pub(super) fn weekday_of(s: &str, short: bool, prev: &str, lang: usize) -> Option<u32> {
    let w = lower(&s.split_whitespace().collect::<Vec<_>>().join(" "), lang);
    if let Some(i) = EN_FULL.iter().position(|n| w == *n || (short && w.chars().count() >= 3 && n.starts_with(&w))) {
        return Some(i as u32);
    }
    let prev = prev.to_lowercase();
    // "среде" and "среды" are also ordinary nouns: a day only right after the preposition that makes them one.
    if (w == "среде" && prev == "к") || (w == "среды" && prev == "до") {
        return Some(3);
    }
    if let Some(i) = RU_FORMS.iter().position(|(f, abbr)| f.contains(&w.as_str()) || (short && abbr.contains(&w.as_str()))) {
        return Some(i as u32);
    }
    AZ_DAY
        .iter()
        .position(|d| {
            let d = if short { d } else { d.split('|').next().unwrap_or(d) };
            is(&format!("(?i)^(?:{d})$"), &w)
        })
        .map(|i| i as u32)
}

/// Lower case; with Azerbaijani on screen I is ı and İ is i.
pub(super) fn lower(s: &str, lang: usize) -> String {
    if lang == 2 { s.replace('I', "ı").replace('İ', "i").to_lowercase() } else { s.to_lowercase() }
}
