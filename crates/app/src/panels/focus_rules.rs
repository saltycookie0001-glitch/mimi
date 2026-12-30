//! The focus timer: the pure rules of mimi-1.2 (focus-util.ts) and the plural forms of its words.

/// The three lengths of mimi-1.2, in minutes.
pub const LENGTHS: [u32; 3] = [15, 25, 45];

/// A saved length is one of the three choices, else 25.
pub fn length_or(saved: u32) -> u32 {
    if LENGTHS.contains(&saved) { saved } else { 25 }
}

/// The countdown "24:59". A second that has begun counts as a whole one.
pub fn clock(ms_left: i64) -> String {
    let s = (ms_left.max(0) + 999) / 1000;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// The share of the round that is over, 0 to 1.
pub fn progress(end_at: i64, len_min: u32, now: i64) -> f32 {
    let total = i64::from(len_min) * 60_000;
    if total <= 0 {
        return 0.0;
    }
    (1.0 - (end_at - now) as f64 / total as f64).clamp(0.0, 1.0) as f32
}

/// Which of the four forms (one, few, many, other) the number takes. lang: 0 EN, 1 RU, 2 AZ.
pub fn form(lang: i32, n: u32) -> usize {
    let (tens, hundreds) = (n % 10, n % 100);
    match lang {
        1 if tens == 1 && hundreds != 11 => 0,
        1 if (2..=4).contains(&tens) && !(12..=14).contains(&hundreds) => 1,
        1 => 2,
        _ if n == 1 => 0,
        _ => 3,
    }
}

/// The word of this number out of the four forms, with "{n}" filled.
pub fn plural(forms: &[String], lang: i32, n: u32) -> String {
    forms.get(form(lang, n)).map_or_else(String::new, |w| w.replace("{n}", &n.to_string()))
}

/// The words of the streak line: the four forms of "{n} days in a row", " · best {n}", no streak with and without a best.
pub struct StreakWords<'a> {
    pub days: &'a [String],
    pub best_suffix: &'a str,
    pub none_best: &'a str,
    pub none: &'a str,
}

pub fn streak_line(w: &StreakWords, lang: i32, streak: u32, best: u32) -> String {
    if streak == 0 {
        return if best > 0 { w.none_best.replace("{n}", &best.to_string()) } else { w.none.to_owned() };
    }
    let mut line = plural(w.days, lang, streak);
    if best > streak {
        line.push_str(&w.best_suffix.replace("{n}", &best.to_string()));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: [&str; 4]) -> Vec<String> {
        list.map(str::to_owned).to_vec()
    }

    #[test]
    fn the_countdown_and_the_progress() {
        assert_eq!([clock(25 * 60_000), clock(59_100), clock(59_000), clock(1), clock(-5)], ["25:00", "01:00", "00:59", "00:01", "00:00"]);
        assert_eq!([progress(60_000, 1, 0), progress(60_000, 1, 30_000), progress(60_000, 1, 90_000), progress(1, 0, 0)], [0.0, 0.5, 1.0, 0.0]);
        assert_eq!([length_or(45), length_or(7), length_or(0)], [45, 25, 25]);
    }

    #[test]
    fn russian_takes_three_forms_english_and_azerbaijani_two() {
        assert_eq!([1, 2, 5, 11, 12, 21, 22, 25, 111].map(|n| form(1, n)), [0, 1, 2, 2, 2, 0, 1, 2, 2]);
        assert_eq!([0, 1, 2, 21].map(|n| form(0, n)), [3, 0, 3, 3]);
        assert_eq!(form(2, 1), 0);
    }

    #[test]
    fn the_streak_line() {
        let days = words(["{n} day", "{n} days", "{n} days", "{n} days"]);
        let w = StreakWords { days: &days, best_suffix: " · best {n}", none_best: "none, best {n}", none: "none" };
        assert_eq!(streak_line(&w, 0, 0, 0), "none");
        assert_eq!(streak_line(&w, 0, 0, 4), "none, best 4");
        assert_eq!(streak_line(&w, 0, 1, 1), "1 day");
        assert_eq!(streak_line(&w, 0, 7, 9), "7 days · best 9");
    }
}
