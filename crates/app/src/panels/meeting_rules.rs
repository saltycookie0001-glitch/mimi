//! Pure rules of the meeting panel (mimi-1.2: gcal-util.ts, meetings-util.ts, callink-util.ts, alarm-gcal.ts).

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, Timelike};

pub const MAX_DAY: i64 = 90;
pub const TITLE_MAX: usize = 200;
pub const LENGTHS: [u32; 5] = [15, 30, 45, 60, 90];
/// The list shows this many rows, then it scrolls.
pub const MAX_ROWS: usize = 4;

/// The services of the link dialog: the key of the core, and the brand name ("" = a translated word).
pub const PROVIDERS: [(&str, &str); 7] = [("google", "Google"), ("outlook", "Outlook"), ("outlook_work", ""), ("icloud", "iCloud"), ("fastmail", "Fastmail"), ("proton", "Proton"), ("other", "")];

/// The sentences of the core that have a translation; "{x}" stands for a part that varies.
pub const ERRORS: [&str; 60] = [
    "Could not check the calendar.",
    "Paste the calendar link first.",
    "That link is too long.",
    "The link must start with https:// or webcal://.",
    "That does not look like a calendar link.",
    "This is the public link. Copy \"Secret address in iCal format\" instead.",
    "The calendar took too long to answer.",
    "The link redirects to an unsafe address.",
    "Could not reach the calendar. Check the internet.",
    "Calendar not found. Check that you copied the whole link.",
    "The calendar file is too big.",
    "This link is not a calendar.",
    "Unknown calendar service.",
    "Nothing to connect. Copy the link first.",
    "This calendar is already connected.",
    "Too many calendars. Remove one first.",
    "Unknown calendar.",
    "Windows could not save the calendar link.",
    "Windows could not remove the calendar link.",
    "Login is already open in your browser.",
    "Paste the Client ID and the secret first.",
    "Google sent no refresh token. Try again.",
    "Windows could not save the Google login.",
    "Log in to Google first.",
    "Google login expired. Log in again.",
    "Google refused the login. Log in again.",
    "Google login timed out.",
    "Could not reach Google.",
    "Google sent an unreadable answer.",
    "Google sent no event link.",
    "Could not open the browser.",
    "Turn on the Google Calendar API in your Google Cloud project.",
    "The title needs 1 to 200 characters.",
    "The length must be 5 to 480 minutes.",
    "That start time is too far in the past.",
    "That start time is too far away.",
    "That address is not a Google Calendar page.",
    "Google sent too much data.",
    "Google login was removed. Log in again.",
    "Google Calendar kept refusing the event.",
    "Connect Google in Settings.",
    "That alarm cannot go to Google Calendar.",
    "Your time zone is unknown.",
    "That alarm is gone.",
    "This alarm cannot be changed.",
    "The calendar list file is damaged.",
    "The calendar list file could not be read.",
    "The saved link is missing. Remove the calendar and connect it again.",
    "The calendar could not be read.",
    "The address points to a private or unknown host.",
    "This meeting has no link.",
    "The calendar server answered {x}.",
    "Google login was not allowed ({x}).",
    "Google refused the login ({x}).",
    "Google Calendar refused the calendar read ({x}).",
    "Google Calendar refused the event ({x}).",
    "That {x} looks wrong. Copy it again from Google Cloud.",
    "The calendar did not answer.",
    "Some meetings have a time zone or repeat rule that Mimi cannot read.",
    "Windows could not remove the Google login.",
];

/// (which sentence, what stands for {x})
pub fn find_error(text: &str) -> Option<(usize, &str)> {
    ERRORS.iter().enumerate().find_map(|(i, pattern)| match pattern.split_once("{x}") {
        None => (text == *pattern).then_some((i, "")),
        Some((pre, post)) => {
            let x = text.strip_prefix(pre)?.strip_suffix(post)?;
            (x.len() <= 60).then_some((i, x))
        }
    })
}

/// Day and time of a new event.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct When {
    pub day: i64,
    pub mins: i64,
}

impl When {
    /// 30 minutes from now, on a 5-minute mark.
    pub fn default_at(now: DateTime<Local>) -> Self {
        let t = (i64::from(now.hour() * 60 + now.minute()) + 30 + 4) / 5 * 5;
        if t >= 1440 { Self { day: 1, mins: t - 1440 } } else { Self { day: 0, mins: t } }
    }

    /// One step of a unit (0 day, 1 hour, 2 five minutes). Minutes roll into hours and hours into days.
    pub fn bump(self, unit: i32, dir: i64) -> Self {
        if unit == 0 {
            return Self { day: (self.day + dir).clamp(0, MAX_DAY), ..self };
        }
        let total = self.mins + dir * if unit == 1 { 60 } else { 5 };
        let (day, mins) = (self.day + total.div_euclid(1440), total.rem_euclid(1440));
        if day < 0 {
            Self { day: 0, mins: 0 }
        } else if day > MAX_DAY {
            Self { day: MAX_DAY, mins: 1439 }
        } else {
            Self { day, mins }
        }
    }

    pub fn date(self, today: NaiveDate) -> NaiveDate {
        today + Days::new(self.day.max(0) as u64)
    }

    /// Local day and minutes as epoch ms; a time in the spring-forward gap moves an hour on.
    pub fn start_ms(self, today: NaiveDate) -> i64 {
        let time = self.date(today).and_hms_opt((self.mins / 60) as u32, (self.mins % 60) as u32, 0);
        time.and_then(|t| t.and_local_timezone(Local).earliest().or_else(|| (t + chrono::Duration::hours(1)).and_local_timezone(Local).earliest())).map_or(0, |t| t.timestamp_millis())
    }
}

/// "Today", "Tomorrow", else "Tue 17".
pub fn day_text(date: NaiveDate, today: NaiveDate, words: (&str, &str, &[&str; 7])) -> String {
    match (date - today).num_days() {
        0 => words.0.to_owned(),
        1 => words.1.to_owned(),
        _ => format!("{} {}", words.2[date.weekday().num_days_from_sunday() as usize], date.day()),
    }
}

/// The plural form of `n`: 0 one, 1 few, 2 many, 3 other. `lang`: 0 EN, 1 RU, 2 AZ.
pub fn plural(lang: i32, n: usize) -> usize {
    if lang != 1 {
        return if n == 1 { 0 } else { 3 };
    }
    match (n % 10, n % 100) {
        (1, h) if h != 11 => 0,
        (2..=4, h) if !(12..=14).contains(&h) => 1,
        _ => 2,
    }
}

#[derive(PartialEq, Debug)]
pub enum Ago {
    Never,
    Now,
    Min(usize),
    Hour(usize),
}

/// How long ago a calendar was read.
pub fn ago(at: i64, now: i64) -> Ago {
    if at <= 0 {
        return Ago::Never;
    }
    let min = ((now - at) / 60_000).max(0) as usize;
    match min {
        0 => Ago::Now,
        1..60 => Ago::Min(min),
        _ => Ago::Hour((min / 60).min(99)),
    }
}

/// The Google switch of the alarm form: (checked, enabled). `saved`: the alarm's own choice, None for a new alarm.
/// `last`: the last choice. Without a login it is off and disabled; an alarm keeps its own saved state.
pub fn gc_view(state: &str, saved: Option<bool>, last: bool, chosen: Option<bool>) -> (bool, bool) {
    if state == "on" { (chosen.or(saved).unwrap_or(last), true) } else { (saved.unwrap_or(false), false) }
}

/// Google is asked after a Save: the switch is on, or the alarm is linked and must be updated or unlinked.
pub fn needs_sync(enabled: bool, checked: bool, linked: bool) -> bool {
    enabled && (checked || linked)
}

/// A name that leaves the card its room.
pub fn short(text: &str, most: usize) -> String {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() <= most {
        return name;
    }
    format!("{}…", name.chars().take(most - 1).collect::<String>().trim_end())
}

/// A pasted address is taken at once; typed text waits for Enter.
pub fn looks_pasted(before: usize, text: &str) -> bool {
    let t = text.trim_start();
    text.len() > before + 8 && (t.starts_with("https://") || t.starts_with("webcal://"))
}

/// The height of the meetings view; the places are those of meeting-list.slint.
pub fn list_height(rows: usize, connected: bool) -> f32 {
    let body = match rows {
        0 if connected => 48,
        0 => 96,
        n => n.min(MAX_ROWS) as i32 * 40,
    };
    // The row, the body, and the foot line of the messages.
    (56 + body + 36) as f32
}
