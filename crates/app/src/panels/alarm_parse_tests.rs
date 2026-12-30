//! The cases of mimi-1.2 tests/alarm-a.test.ts and i18n-az.test.ts. Now is Thursday 2026-12-17 10:00.

use super::super::alarm_text::tests::now;
use super::*;
use chrono::{Datelike, Timelike};

/// (label, "day hh:mm", days)
fn read(s: &str) -> (String, String, Vec<u8>) {
    let p = parse(s, now()).unwrap_or_else(|e| panic!("{s}: {e:?}"));
    let t = super::super::alarm_text::local(p.at);
    (p.label, format!("{} {:02}:{:02}", t.day(), t.hour(), t.minute()), p.days)
}

fn check(s: &str, label: &str, at: &str, days: &[u8]) {
    assert_eq!(read(s), (label.to_owned(), at.to_owned(), days.to_vec()), "{s}");
}

const ALL: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];
const WD: [u8; 5] = [1, 2, 3, 4, 5];

#[test]
fn english() {
    check("in 25 min Tea", "Tea", "17 10:25", &[]);
    check("in 25min Tea", "Tea", "17 10:25", &[]);
    check("in 1.5 h", "", "17 11:30", &[]);
    check("9:30pm call mom", "call mom", "17 21:30", &[]);
    check("12:00 Meeting", "Meeting", "17 12:00", &[]);
    check("9:00 Early", "Early", "18 09:00", &[]);
    check("tomorrow 8:00 Gym", "Gym", "18 08:00", &[]);
    check("every weekday 9:30 Standup", "Standup", "18 09:30", &WD);
    check("every mon, wed 18:00 Football", "Football", "21 18:00", &[1, 3]);
    check("daily 7:00 Pills", "Pills", "18 07:00", &ALL);
    check("Call 2 clients at 15:00", "Call 2 clients", "17 15:00", &[]);
    check("Lunch at 1pm", "Lunch", "17 13:00", &[]);
    check("12am", "", "18 00:00", &[]);
    check("every mon,wed 18:00", "", "21 18:00", &[1, 3]);
    check("in 25 min: Tea", "Tea", "17 10:25", &[]);
    check("tomorrow: 8:00", "", "18 08:00", &[]);
    check("Buy bread,milk at 18:00", "Buy bread,milk", "17 18:00", &[]);
    check("a,b,c 12:00", "a,b,c", "17 12:00", &[]);
    check("Call Ann, Bob at 17:00", "Call Ann, Bob", "17 17:00", &[]);
    assert_eq!(parse("hello", now()), Err(Refused::NoTime));
    assert_eq!(parse("in 30 h", now()), Err(Refused::Range));
    assert_eq!(parse("25:00", now()), Err(Refused::BadTime));
    assert_eq!(parse("13pm", now()), Err(Refused::BadTime));
}

#[test]
fn russian() {
    check("через 25 мин Чай", "Чай", "17 10:25", &[]);
    check("через 1,5 часа Суп", "Суп", "17 11:30", &[]);
    check("завтра в 8:00 Зарядка", "Зарядка", "18 08:00", &[]);
    check("в 9 вечера Кино", "Кино", "17 21:00", &[]);
    check("каждый день 7:00 Таблетки", "Таблетки", "18 07:00", &ALL);
    check("по будням 9:30 Планёрка", "Планёрка", "18 09:30", &WD);
    check("по пн, ср 18:00 Футбол", "Футбол", "21 18:00", &[1, 3]);
    check("по пн,ср 18:00", "", "21 18:00", &[1, 3]);
    check("по будним дням 9:30", "", "18 09:30", &WD);
    check("в 11 ночи", "", "17 23:00", &[]);
    check("в 3 ночи", "", "18 03:00", &[]);
    assert_eq!(parse("чай", now()), Err(Refused::NoTime));
}

#[test]
fn azerbaijani() {
    check("25 dəq sonra Çay", "Çay", "17 10:25", &[]);
    check("25 dəqiqə sonra Çay", "Çay", "17 10:25", &[]);
    check("2 saat sonra Zəng", "Zəng", "17 12:00", &[]);
    check("1.5 saat sonra", "", "17 11:30", &[]);
    check("sabah 8:00 İdman", "İdman", "18 08:00", &[]);
    check("birisi gün 7:30", "", "19 07:30", &[]);
    check("hər gün 7:00 Həb", "Həb", "18 07:00", &ALL);
    check("iş günləri 9:30 Planlama", "Planlama", "18 09:30", &WD);
    check("hər bazar ertəsi, cümə 18:00 Futbol", "Futbol", "18 18:00", &[1, 5]);
    check("hər çərşənbə axşamı 8:00", "", "22 08:00", &[2]);
    check("hər çərşənbə 8:00", "", "23 08:00", &[3]);
    check("hər b.e., ç.a. 8:00", "", "21 08:00", &[1, 2]);
    check("hər cümə axşamı və şənbə 8:00", "", "19 08:00", &[4, 6]);
    check("hər bazar 10:00", "", "20 10:00", &[0]);
    check("axşam 9 Film", "Film", "17 21:00", &[]);
    check("səhər saat 7:30", "", "18 07:30", &[]);
    check("gecə 12", "", "18 00:00", &[]);
    check("saat 14:30 Zəng et", "Zəng et", "17 14:30", &[]);
    check("İş günləri 9:30 Planlama", "Planlama", "18 09:30", &WD);
    check("HƏR BAZAR ERTƏSİ 9:00", "", "21 09:00", &[1]);
    check("HƏR ÇƏRŞƏNBƏ AXŞAMI 9:00", "", "22 09:00", &[2]);
    check("HƏR CÜMƏ AXŞAMI 9:00", "", "24 09:00", &[4]);
    check("GÜNDƏLİK 7:00 Həb", "Həb", "18 07:00", &ALL);
    check("BİRİSİ GÜN 7:30", "", "19 07:30", &[]);
    check("Axşam 21:00 Film", "Film", "17 21:00", &[]);
    check("gecə 23:30", "", "17 23:30", &[]);
    check("səhər 5 km qaç 7:30", "səhər 5 km qaç", "18 07:30", &[]);
    assert_eq!(parse("Çay", now()), Err(Refused::NoTime));
    assert_eq!(parse("0 dəq sonra Çay", now()), Err(Refused::Range));
    assert_eq!(parse("axşam 13", now()), Err(Refused::BadTime));
}

#[test]
fn a_skipped_or_repeated_dst_hour() {
    use chrono::TimeZone;
    use chrono_tz::Europe::Berlin;
    let at = |mo, d, h, m| Berlin.with_ymd_and_hms(2026, mo, d, h, m, 0).unwrap();
    // 02:30 does not exist on 29 March: an hour later.
    assert_eq!(parse("2:30 Tea", at(3, 29, 1, 0)).unwrap().at, at(3, 29, 3, 30).timestamp_millis());
    assert_eq!(parse("every day 2:30", at(3, 29, 1, 0)).unwrap().at, at(3, 29, 3, 30).timestamp_millis());
    // 02:30 comes twice on 25 October.
    let first = Berlin.with_ymd_and_hms(2026, 10, 25, 2, 30, 0).earliest().unwrap();
    let second = Berlin.with_ymd_and_hms(2026, 10, 25, 2, 30, 0).latest().unwrap();
    assert_eq!(parse("2:30", at(10, 25, 1, 0)).unwrap().at, first.timestamp_millis());
    assert_eq!(parse("2:30", first + chrono::Duration::minutes(10)).unwrap().at, second.timestamp_millis());
}
