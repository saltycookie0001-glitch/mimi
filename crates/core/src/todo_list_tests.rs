//! The ported tests of mimi-1.2 tests/task-parse.test.ts and tests/today-store.test.ts.
use super::super::parse::{Parsed, hhmm, norm_text, parse_task};
use super::*;

const EN: usize = 0;
const RU: usize = 1;
const AZ: usize = 2;

fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, m, 0).unwrap()
}
/// Friday 25 December 2026, 10:00.
fn now() -> NaiveDateTime {
    at(25, 10, 0)
}
fn run(s: &str) -> Parsed {
    parse_task(s, now(), EN)
}
/// "title|date|time", time "-" for none.
fn say(p: &Parsed) -> String {
    format!("{}|{}|{}", p.text, p.date.format("%m-%d"), p.time.map_or_else(|| "-".into(), hhmm))
}
#[track_caller]
fn check(lang: usize, now: NaiveDateTime, input: &str, want: &str) {
    assert_eq!(say(&parse_task(input, now, lang)), want, "{input}");
}

#[test]
fn english_day_and_time_words_leave_the_title() {
    let n = now();
    check(EN, n, "call Aysel tomorrow 3pm", "Call Aysel|12-26|15:00");
    check(EN, n, "Call Aysel at 15:00", "Call Aysel|12-25|15:00");
    check(EN, n, "pay rent on mon at 9:30", "Pay rent|12-28|09:30");
    check(EN, n, "water the plants", "Water the plants|12-25|-");
    check(EN, n, "pay rent friday 5pm", "Pay rent|12-25|17:00");
    check(EN, n, "tea in 25 min", "Tea|12-25|10:25");
    check(EN, at(25, 23, 0), "tea in 2 hours", "Tea|12-26|01:00");
    check(EN, n, "call next monday", "Call|12-28|-");
    assert_eq!(run("call next friday").date, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
}

#[test]
fn a_bare_hour_after_at_is_the_evening_when_the_morning_has_passed() {
    let p = parse_task("Call mom at 5", at(25, 14, 0), EN);
    assert_eq!((say(&p).as_str(), p.rolled), ("Call mom|12-25|17:00", false));
    check(EN, at(25, 3, 0), "Call mom at 5", "Call mom|12-25|05:00");
    let q = parse_task("Call mom at 5:30", at(25, 14, 0), EN);
    assert_eq!((say(&q).as_str(), q.rolled), ("Call mom|12-26|05:30", true));
    check(EN, at(25, 14, 0), "Call mom tomorrow at 5", "Call mom|12-26|05:00");
}

#[test]
fn a_number_alone_is_not_a_time() {
    for s in ["Buy apples in 2", "позвонить в 112", "Call at 930", "Buy 3 apples", "read one book", "milk 3.50", "the cat sat down"] {
        let p = run(s);
        assert_eq!((p.time, p.has_day), (None, false), "{s}");
    }
    assert_eq!(parse_task("в 2026 году выпуск", now(), RU).time, None);
    check(EN, now(), "Call 3 clients at 15:00", "Call 3 clients|12-25|15:00");
    check(EN, now(), "version 2:30 release", "Version 2:30 release|12-25|-");
    assert_eq!(run("Ship release 2:30").time, Some(150));
    assert_eq!(run("Ship release at 2:30 today").time, Some(150));
    check(EN, now(), "gym 17:30 tomorrow", "Gym|12-26|17:30");
}

#[test]
fn a_passed_time_goes_to_tomorrow_and_a_named_today_is_marked() {
    let p = run("gym 8:00");
    assert_eq!((say(&p).as_str(), p.rolled, p.has_day), ("Gym|12-26|08:00", true, false));
    let q = run("gym today 8:00");
    assert_eq!((q.date, q.past, q.rolled), (now().date(), true, false));
    let r = run("gym 10:00");
    assert_eq!((r.date, r.rolled, r.past), (now().date(), false, false), "this very minute is still today");
    assert_eq!((run("tomorrow 3pm").text, run("   ").text), (String::new(), String::new()));
    check(EN, now(), "tomorrow", "|12-26|-");
}

#[test]
fn the_marks_are_the_words_that_were_read() {
    for (s, want) in [("call Aysel tomorrow 3pm", "tomorrow 3pm"), ("pay rent on friday at 5pm", "on friday at 5pm")] {
        let p = run(s);
        assert_eq!(p.marks.iter().map(|(a, b)| &p.norm[*a..*b]).collect::<Vec<_>>(), [want]);
    }
    let p = parse_task("cu\u{308}mə gu\u{308}nu\u{308} həkim", at(23, 10, 0), EN);
    assert_eq!((p.norm.as_str(), &p.norm[p.marks[0].0..p.marks[0].1]), ("cümə günü həkim", "cümə günü"));
}

#[test]
fn russian() {
    let n = now();
    check(RU, n, "позвонить Айсель завтра в 15:00", "Позвонить Айсель|12-26|15:00");
    check(RU, n, "чай через 25 мин", "Чай|12-25|10:25");
    check(RU, n, "оплатить аренду в пятницу в 17:00", "Оплатить аренду|12-25|17:00");
    check(RU, n, "встреча в 7 вечера", "Встреча|12-25|19:00");
    assert_eq!(parse_task("купить 3 яблока", n, RU).time, None);
    let at14 = at(25, 14, 0);
    check(RU, at14, "в следующий понедельник позвонить", "Позвонить|12-28|-");
    assert_eq!(parse_task("в следующую пятницу звонок", at14, RU).date, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    check(RU, at14, "по вторникам йога", "По вторникам йога|12-25|-");
    check(EN, at14, "call every monday", "Call every monday|12-25|-");
    check(EN, at14, "call at 9.30", "Call|12-26|09:30");
    check(EN, at14, "pay 9.30", "Pay 9.30|12-25|-");
    check(EN, at14, "call at 5 min", "Call at 5 min|12-25|-");
    assert_eq!(parse_task("встреча в 5 минут", at14, RU).time, None);
    assert_eq!(parse_task("в 5 часов позвонить", at14, RU).time, Some(17 * 60));
    check(EN, n, "call Aysel tomorrow 3pm", "Call Aysel|12-26|15:00");
    check(RU, n, "call Aysel tomorrow 3pm", "Call Aysel|12-26|15:00");
}

#[test]
fn russian_words_that_only_look_like_a_weekday_stay() {
    let wed = at(23, 10, 0);
    for s in [
        "Купить средство от моли",
        "Пятнадцать минут",
        "Пятно на ковре",
        "Четвертый квартал",
        "Вторая смена",
        "Вторжение в сад",
        "Воскресная школа",
        "Субботник",
        "Среднее образование",
        "в среде разработчиков",
        "Понедельный план",
        "Четверка по алгебре",
    ] {
        let p = parse_task(s, wed, RU);
        assert!(!p.has_day && p.text.to_lowercase() == s.to_lowercase(), "{s}: {}", say(&p));
    }
    for (s, date, text) in [
        ("в среду врач", 23, "Врач"),
        ("к пятнице отчёт", 25, "Отчёт"),
        ("во вторник", 29, ""),
        ("до воскресенья", 27, ""),
        ("в субботу", 26, ""),
        ("пятница: отчёт", 25, "Отчёт"),
        ("В ПЯТНИЦУ Отчёт", 25, "Отчёт"),
        ("Понедельник: планёрка", 28, "Планёрка"),
        ("к среде отчёт", 23, "Отчёт"),
        ("в пн планёрка", 28, "Планёрка"),
        ("в четверг йога", 24, "Йога"),
    ] {
        let p = parse_task(s, wed, RU);
        assert_eq!((p.date, p.text.as_str()), (at(date, 0, 0).date(), text), "{s}");
    }
}

#[test]
fn azerbaijani() {
    let n = now();
    check(AZ, n, "Aysələ sabah saat 15:00 zəng et", "Aysələ zəng et|12-26|15:00");
    check(AZ, n, "25 dəq sonra çay", "Çay|12-25|10:25");
    check(AZ, n, "cümə saat 17:00 kirayəni ödə", "Kirayəni ödə|12-25|17:00");
    assert_eq!(parse_task("ismarıc yaz", n, AZ).text, "İsmarıc yaz");
    check(AZ, at(25, 14, 0), "cümə günü saat 5 kirayəni ödə", "Kirayəni ödə|12-25|17:00");
    check(AZ, at(25, 14, 0), "bazar ertəsi günü saat 9 zəng et", "Zəng et|12-28|09:00");
    check(AZ, at(25, 14, 0), "növbəti cümə zəng et", "Zəng et|01-01|-");
    let wed = at(23, 10, 0);
    for s in ["cümə günü zəng et", "zəng et cümə günü", "bu cümə günü zəng et"] {
        check(AZ, wed, s, "Zəng et|12-25|-");
        check(EN, wed, s, "Zəng et|12-25|-");
    }
    check(AZ, wed, "cümə axşamı günü zəng", "Zəng|12-24|-");
    check(AZ, wed, "sabah saat 3 görüş", "Görüş|12-24|15:00");
    assert_eq!(parse_task("saat 3 görüş", at(25, 16, 0), AZ).time, Some(15 * 60));
    for (s, time) in [("sabah saat 03:00 görüş", 3), ("sabah səhər saat 3 görüş", 3), ("sabah saat 3 gecə görüş", 3), ("sabah saat 7 görüş", 7)] {
        assert_eq!(parse_task(s, wed, AZ).time, Some(time * 60), "{s}");
    }
}

#[test]
fn azerbaijani_spellings_of_a_weekday() {
    let wed = at(23, 10, 0);
    check(AZ, wed, "BAZAR ERTƏSİ iclas", "İclas|12-28|-");
    check(AZ, wed, "iclas BAZAR ERTƏSİ GÜNÜ", "İclas|12-28|-");
    check(AZ, wed, "CÜMƏ AXŞAMI görüş", "Görüş|12-24|-");
    for s in [
        "cu\u{308}mə gu\u{308}nu\u{308} həkim",
        "cümǝ günü həkim",
        "c\u{ad}ümə\u{200b} günü həkim",
        "cümə\u{a0}günü həkim",
        "həkim cümə günü.",
        "cümə günü: həkim",
        "cümə gün həkim",
        "cume gunu həkim",
        "(cümə günü) həkim",
        "həkim, cümə günü!",
        "cümə günü ,həkim",
    ] {
        check(AZ, wed, s, "Həkim|12-25|-");
    }
    for s in [
        "hər gün yoga",
        "gün işığı",
        "cume nə deməkdir",
        "gunu bitir",
        "günü yaxşı keçir",
        "senbe qiymət",
        "Bazarlıq et",
        "Cümələ bax",
        "Şənbələr üçün plan",
        "Çərşənbəlik",
        "Bazar alış-verişi",
        "bazar alışveriş siyahısı",
    ] {
        let p = parse_task(s, wed, AZ);
        assert!(!p.has_day, "{s}: {}", say(&p));
    }
    check(AZ, wed, "Bazar günü alış-veriş", "Alış-veriş|12-27|-");
    check(AZ, wed, "bazar həkim", "Həkim|12-27|-");
    let fam = "👨\u{200d}👩\u{200d}👧";
    assert_eq!(norm_text(&format!("{fam} a\u{200b}b\u{200c}c\u{200e}d\u{200f}e\u{2060}f\u{feff}g\u{ad}h")), format!("{fam} abcdefgh"));
}

#[test]
fn english_day_words_do_not_eat_longer_words() {
    let wed = at(23, 10, 0);
    for s in ["Buy sunscreen", "Fried rice", "Wedding gift", "Buy satin", "Moneybox", "Tuesdays are busy", "Mondays"] {
        assert!(!parse_task(s, wed, EN).has_day, "{s}");
    }
    check(EN, wed, "sunscreen on friday", "Sunscreen|12-25|-");
    check(EN, wed, "Monday", "|12-28|-");
}

// ---- the list ----

fn mk(texts: &[&str]) -> Doc {
    let mut d = Doc { v: 1, day: "2026-12-25".into(), ..Doc::default() };
    for t in texts {
        add(&mut d, &run(t)).unwrap();
    }
    d
}
fn ids(d: &Doc) -> Vec<&str> {
    queue(d, now()).iter().map(|t| t.text.as_str()).collect()
}

#[test]
fn the_order_of_the_day() {
    let d = mk(&["plain", "call 9:30", "walk at 14:00", "pay 11:00"]);
    assert_eq!(ids(&d), ["Pay", "Walk", "Plain"]);
    assert_eq!(later_list(&d, now()).iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Call"]);
    let pay = find(&d, "t4").unwrap();
    assert!(is_due(pay, at(25, 11, 5)) && !is_due(pay, at(25, 11, 40)), "after 20 minutes a plain task again");
    assert_eq!(queue(&d, at(25, 11, 5))[0].text, "Pay");
}

#[test]
fn done_and_undo_in_order_and_the_stack_keeps_40() {
    let mut d = mk(&["a", "b", "c"]);
    let mut undo = Vec::new();
    push(&mut undo, snapshot(&d));
    assert!(finish(&mut d, "t1", now()));
    assert!(!finish(&mut d, "t1", now()));
    push(&mut undo, snapshot(&d));
    remove(&mut d, "t2");
    push(&mut undo, snapshot(&d));
    later(&mut d, "t3", now());
    pop(&mut undo, &mut d);
    pop(&mut undo, &mut d);
    assert_eq!(d.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2", "t3"]);
    pop(&mut undo, &mut d);
    assert_eq!(open_count(&d), 3);
    assert!(!pop(&mut undo, &mut d));
    for _ in 0..60 {
        push(&mut undo, snapshot(&d));
    }
    assert_eq!(undo.len(), UNDO_MAX);
}

#[test]
fn later_tomorrow_and_snooze() {
    let mut d = mk(&["a", "b at 15:00", "c"]);
    assert_eq!(later(&mut d, "t2", now()), Some(Later::End));
    assert_eq!(find(&d, "t2").unwrap().time, None);
    assert_eq!(ids(&d), ["A", "C", "B"]);
    let mut s = mk(&["only"]);
    assert_eq!(later(&mut s, "t1", now()), Some(Later::Tomorrow));
    assert_eq!(find(&s, "t1").unwrap().date, "2026-12-26");
    assert!(to_tomorrow(&mut d, "t1", now()));
    assert_eq!(ids(&d), ["C", "B"]);
    assert_eq!(snooze(&mut mk(&["tea at 10:00"]), "t1", at(25, 10, 1)).as_deref(), Some("10:11"));
    let mut n = mk(&["x 23:55"]);
    assert_eq!(snooze(&mut n, "t1", at(25, 23, 56)).as_deref(), Some("00:06"));
    assert_eq!(find(&n, "t1").unwrap().date, "2026-12-26");
    assert_eq!(snooze(&mut mk(&["no time"]), "t1", now()), None);
}

#[test]
fn the_one_thing_and_the_limits() {
    assert_eq!(hero(&mk(&["a", "b", "c at 10:00"]), now()).unwrap().text, "C");
    let mut d = mk(&["a", "b", "c"]);
    assert_eq!(hero(&d, now()).unwrap().text, "A");
    assert!(pin(&mut d, "t2", now()) && !pin(&mut d, "t2", now()));
    assert_eq!(hero(&d, now()).unwrap().text, "B");
    d.bind = Some(super::super::Bind { id: "t3".into(), state: "run".into() });
    assert_eq!(hero(&d, now()).unwrap().text, "C");
    assert!(finish(&mut d, "t3", now()) && d.bind.is_none());
    assert!(unfinish(&mut d, "t3", at(26, 0, 5)));
    assert!(find(&d, "t3").unwrap().carried);
    let mut full = mk(&[]);
    let p = run("x");
    for _ in 0..MAX_OPEN {
        add(&mut full, &p).unwrap();
    }
    assert_eq!(add(&mut full, &p), None);
}

#[test]
fn an_edit_may_change_the_time_and_a_passed_one_rolls() {
    let mut d = mk(&["Call Aysel"]);
    assert!(edit(&mut d, "t1", &run("Call Aysel at 8:00")));
    assert_eq!((d.tasks[0].time.as_deref(), d.tasks[0].date.as_str()), (Some("08:00"), "2026-12-26"));
    let mut e = mk(&["Call Aysel"]);
    edit(&mut e, "t1", &run("Call Aysel at 15:00"));
    assert_eq!((e.tasks[0].time.as_deref(), e.tasks[0].date.as_str()), (Some("15:00"), "2026-12-25"));
    assert!(!edit(&mut e, "t1", &run("Call Aysel")), "no change");
    assert!(!edit(&mut e, "t1", &run("  ")));
}

#[test]
fn a_repaired_id_above_the_counter_is_not_reused() {
    let mut d = mk(&["a"]);
    d.tasks[0].id = "t2".into();
    assert_eq!(add(&mut d, &run("b")).as_deref(), Some("t3"));
}

/// A spring forward: the wall clock jumps from 02:00 to 03:00 (UTC+4 becomes UTC+5) on 25 December.
#[test]
fn relative_times_across_a_clock_step_use_real_time() {
    let utc = |w: NaiveDateTime| Some(w - Duration::hours(if w >= at(25, 3, 0) { 5 } else { 4 }));
    let wall = |u: NaiveDateTime| u + Duration::hours(if u >= at(24, 22, 0) { 5 } else { 4 });
    assert_eq!(after_with(at(25, 1, 30), 3600, utc, wall), at(25, 3, 30), "one real hour later");
    assert_eq!(seconds_with(at(25, 1, 30), at(25, 3, 30), utc), 3600);
    assert_eq!(after_with(at(25, 10, 0), 600, utc, wall), at(25, 10, 10));
    // Autumn: 01:55 is in the hour that comes twice and 10 minutes later the clock reads 01:05.
    let back = |u: NaiveDateTime| u + Duration::hours(3);
    let first = |w: NaiveDateTime| Some(w - Duration::hours(4));
    assert_eq!(after_with(at(25, 1, 55), 600, first, back), at(25, 2, 5), "never at or before now");
}
