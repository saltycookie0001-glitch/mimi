//! What the panel shows: the words, the views of the panel and the calendar parts of Settings and the alarm panel.

use super::rules;
use super::words::W;
use super::{CALENDARS, Link, MEETINGS, Msg, STATE, State, View};
use crate::backend::Backend;
use crate::panels::Ctx;
use crate::{CalendarRow, MeetingData, MeetingRow, Nav, PanelWindow};
use chrono::Local;
use mimi_core::alarms::{self, Alarm};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

/// The words of the window's language.
pub(super) struct Words {
    words: ModelRc<SharedString>,
    errors: ModelRc<SharedString>,
    lang: i32,
}

impl Words {
    pub(super) fn of(ui: &PanelWindow, lang: i32) -> Self {
        let d = ui.global::<MeetingData>();
        Self { words: d.get_words(), errors: d.get_errors(), lang: Backend::words(lang) }
    }

    pub(super) fn get(&self, w: W) -> String {
        self.words.row_data(w as usize).map(String::from).unwrap_or_default()
    }

    /// The form of `one` for `n`; the forms stand one, few, many, other.
    fn count(&self, one: W, n: usize) -> String {
        self.words.row_data(one as usize + rules::plural(self.lang, n)).map(String::from).unwrap_or_default().replace("{n}", &n.to_string())
    }

    pub(super) fn say(&self, msg: &Msg) -> String {
        match msg {
            Msg::Word(w) => self.get(*w),
            Msg::Core(text) => match rules::find_error(text) {
                Some((i, x)) => self.errors.row_data(i).map(String::from).unwrap_or_default().replace("{x}", x),
                None => self.get(W::OtherError),
            },
        }
    }

    fn opt(&self, msg: Option<&Msg>) -> String {
        msg.map(|m| self.say(m)).unwrap_or_default()
    }

    fn day(&self, at: i64) -> String {
        let week: [String; 7] = std::array::from_fn(|i| self.words.row_data(W::Wd0 as usize + i).map(String::from).unwrap_or_default());
        let week: [&str; 7] = std::array::from_fn(|i| week[i].as_str());
        let (today, tomorrow) = (self.get(W::AlarmToday), self.get(W::AlarmTomorrow));
        rules::day_text(crate::panels::alarm::alarm_text::local(at).date_naive(), Local::now().date_naive(), (&today, &tomorrow, &week))
    }
}

/// Changes only what differs: a rebuilt row would lose the focus.
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        return model.set_vec(rows);
    }
    for (i, r) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&r) {
            model.set_row_data(i, r);
        }
    }
}

fn connected(status: &Value) -> bool {
    status["connected"] == true
}

/// Why the meetings may be old or missing.
fn trouble(s: &State) -> Option<Msg> {
    if s.google == "expired" {
        return Some(Msg::Core("Google login expired. Log in again.".into()));
    }
    s.status["error"].as_str().filter(|e| !e.is_empty()).map(|e| Msg::Core(e.into()))
}

fn height_of(s: &State, rows: usize) -> f32 {
    match s.view {
        View::Form if s.result.is_some() => 290.0,
        View::Form => 268.0,
        View::List => rules::list_height(rows, connected(&s.status), trouble(s).is_some()),
        View::Setup => 272.0,
        View::Pick => 224.0,
        View::Steps => 320.0,
    }
}

pub(super) fn height() -> f32 {
    let rows = mimi_core::meeting::meetings_list().len();
    STATE.with_borrow(|s| height_of(s, rows))
}

pub(super) fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let d = ui.global::<MeetingData>();
    let w = Words::of(ui, ctx.lang);
    let meetings = mimi_core::meeting::meetings_list();
    STATE.with_borrow_mut(|s| {
        s.revive(mimi_core::alarms::now_ms());
        if d.get_view() != s.view as i32 {
            d.set_view(s.view as i32);
            // The focused control of the old view is gone: the keys go to the window again.
            ui.global::<Nav>().set_in_field(false);
            ui.invoke_blur();
        }
        d.set_h(height_of(s, meetings.len()) as i32);
        d.set_connected(connected(&s.status));
        match s.view {
            View::Form => fill_form(&d, s, &w),
            View::List => {
                let rows = meetings
                    .iter()
                    .map(|m| MeetingRow {
                        id: m.id.as_str().into(),
                        time: crate::panels::alarm::whole_clock(m.at, ctx.lang).into(),
                        title: m.title.as_str().into(),
                        day: w.day(m.at).into(),
                        join: m.join,
                    })
                    .collect();
                MEETINGS.with(|model| sync(model, rows));
                d.set_list_msg(w.opt(s.list_msg.as_ref()).into());
                d.set_list_state(w.opt(trouble(s).as_ref()).into());
            }
            View::Setup => {
                if !std::mem::replace(&mut s.id_named, true) {
                    d.set_client_id(s.client_id.as_str().into());
                }
                d.set_expired(s.google == "expired");
                d.set_setup_busy(s.setup_busy);
                let msg = s.setup_msg.clone().unwrap_or((Msg::Word(W::GcNoteTesting), false));
                d.set_setup_msg(w.say(&msg.0).into());
                d.set_setup_bad(msg.1);
            }
            View::Pick => {}
            View::Steps => fill_steps(&d, s, &w),
        }
    });
}

fn fill_form(d: &MeetingData, s: &mut State, w: &Words) {
    let (when, base) = s.when();
    if !std::mem::replace(&mut s.named, true) {
        d.set_title(s.title.as_str().into());
    }
    d.set_day(w.day(when.start_ms(base)).into());
    d.set_hour(format!("{:02}", when.mins / 60).into());
    d.set_minute(format!("{:02}", when.mins % 60).into());
    d.set_length(s.length as i32);
    d.set_meet(s.meet);
    d.set_saving(s.saving);
    d.set_done(s.result.is_some());
    let no_account = (s.google != "on").then(|| if s.google == "expired" { (Msg::Core("Google login expired. Log in again.".into()), true) } else { (Msg::Word(W::GcNeedLogin), false) });
    let msg = if s.saving { Some((Msg::Word(W::GcSaving), false)) } else { s.msg.clone().or(no_account) };
    d.set_msg(msg.as_ref().map(|m| w.say(&m.0)).unwrap_or_default().into());
    d.set_msg_bad(msg.is_some_and(|m| m.1));
    let meet = s.result.as_ref().and_then(|r| r.1.as_ref());
    d.set_has_meet_link(meet.is_some());
    let saved = if s.meet && meet.is_none() { W::GcSavedNoMeet } else { W::GcSaved };
    d.set_done_text(w.say(s.copied.as_ref().unwrap_or(&Msg::Word(saved))).into());
}

fn brand(w: &Words, key: &str) -> String {
    match rules::PROVIDERS.iter().find(|p| p.0 == key) {
        Some((_, name)) if !name.is_empty() => (*name).to_owned(),
        Some(("outlook_work", _)) => w.get(W::ClPOutlookWork),
        _ => w.get(W::ClPOther),
    }
}

fn fill_steps(d: &MeetingData, s: &mut State, w: &Words) {
    let (key, _) = rules::PROVIDERS[s.provider];
    d.set_provider(brand(w, key).into());
    let first = match key {
        "google" => W::ClGoogle1,
        "outlook" | "outlook_work" => W::ClOutlook1,
        "icloud" => W::ClIcloud1,
        "fastmail" => W::ClFastmail1,
        "proton" => W::ClProton1,
        _ => W::ClOther1,
    };
    let steps: Vec<SharedString> = (0..3).map(|i| w.words.row_data(first as usize + i).unwrap_or_default()).collect();
    d.set_steps(ModelRc::new(VecModel::from(steps)));
    let note = match key {
        "outlook" => Some(W::ClNoteOutlook),
        "outlook_work" => Some(W::ClNoteWork),
        "icloud" => Some(W::ClNoteIcloud),
        "proton" => Some(W::ClNoteProton),
        _ => None,
    };
    d.set_note(note.map(|n| w.get(n)).unwrap_or_default().into());
    d.set_can_open(key != "other");
    let idle = s.no_watch || s.since.is_some_and(|t| t.elapsed().as_secs() >= 180);
    let (text, bad) = match &s.link {
        Link::Found => (w.get(W::ClFound).replace("{masked}", &s.masked), false),
        Link::Busy => (w.get(W::ClChecking), false),
        Link::Done(done) => (done_text(w, done), false),
        Link::Failed(why) => (w.say(why), true),
        Link::Wait if s.paused => (w.get(W::ClPaused), false),
        Link::Wait if idle => (w.get(W::ClIdle), false),
        Link::Wait if key == "other" => (String::new(), false),
        Link::Wait => (w.get(W::ClWaiting), false),
    };
    d.set_link_msg(text.into());
    d.set_link_bad(bad);
    d.set_paused(s.paused && s.link == Link::Wait);
    // A failed Connect can be tried again.
    let retry = matches!(s.link, Link::Failed(_)) && !s.masked.is_empty();
    let done = matches!(s.link, Link::Done(_));
    d.set_show_yes(s.link == Link::Found || done || retry);
    d.set_show_no(s.link == Link::Found || retry);
    d.set_yes_text(w.get(if done { W::ClDoneBtn } else { W::AlarmConnect }).into());
    d.set_show_paste(!done);
}

/// "Connected · 3 events · next: ..." from the answer of a connect.
fn done_text(w: &Words, done: &Value) -> String {
    let count = done["count"].as_u64().unwrap_or(0) as usize;
    let text = match (count, done["next_at"].as_i64()) {
        (1.., Some(at)) => {
            let next = format!("{}, {} {}", rules::short(done["next_title"].as_str().unwrap_or_default(), 30), w.day(at), crate::panels::alarm::whole_clock(at, w.lang + 1));
            w.count(W::ClDoneOne, count).replace("{next}", &next)
        }
        _ => w.get(W::ClDoneNone),
    };
    if done["cleared"] == true { format!("{text} {} {}", w.get(W::ClCleared), w.get(W::ClHistory)) } else { text }
}

/// The calendar rows of Settings and of the alarm panel, and the Google switch of the alarm form: their fills call this.
pub fn shared(ui: &PanelWindow, ctx: &Ctx) {
    let d = ui.global::<MeetingData>();
    let w = Words::of(ui, ctx.lang);
    let now = alarms::now_ms();
    STATE.with_borrow(|s| {
        let status = &s.status;
        let list = status["list"].as_array().cloned().unwrap_or_default();
        let (n, events, ok) = (list.len(), status["events"].as_u64().unwrap_or(0) as usize, status["ok"] == true);
        let trouble = trouble(s);
        let state = match (&s.cal_msg, n) {
            (Some(m), _) => w.say(m),
            (None, 1..) => w.count(W::SetCalNOne, n),
            (None, _) if !connected(status) => w.get(W::SetNotConnected),
            (None, _) if !ok && trouble.is_some() => w.opt(trouble.as_ref()),
            (None, _) => w.count(if status["via"] == "api" { W::SetCalApiOne } else { W::SetCalSoonOne }, events),
        };
        d.set_cal_state(state.into());
        d.set_cal_button(w.get(if n > 0 { W::SetAdd } else { W::AlarmConnect }).into());
        let rows = list
            .iter()
            .map(|c| {
                let read = match (c["ok"] == true, rules::ago(c["last_sync"].as_i64().unwrap_or(0), now)) {
                    (false, _) => w.get(W::ClFailed),
                    (_, rules::Ago::Never) => w.get(W::ClNever),
                    (_, rules::Ago::Now) => w.get(W::ClNow),
                    (_, rules::Ago::Min(m)) => w.count(W::ClMinOne, m),
                    (_, rules::Ago::Hour(h)) => w.count(W::ClHourOne, h),
                };
                let text = |k: &str| c[k].as_str().unwrap_or_default().to_owned();
                let masked = text("masked");
                let parts = [brand(&w, &text("provider")), masked, read];
                CalendarRow { id: text("id").into(), name: text("name").into(), sub: parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ").into() }
            })
            .collect();
        CALENDARS.with(|model| sync(model, rows));
        let google = match (&s.google_msg, s.google.as_str()) {
            (Some(m), _) => w.say(m),
            (None, "on") => w.get(W::SetConnected),
            (None, "expired") => w.get(W::GcLogInAgain),
            _ => w.get(W::SetNotConnected),
        };
        d.set_google_state(google.into());
        d.set_google_expired(s.google == "expired");
        d.set_google_button(w.get(if s.google == "on" { W::SetDisconnect } else { W::AlarmConnect }).into());
        let alarm_row = if !connected(status) {
            w.get(W::AlarmCalLink)
        } else if !ok {
            w.get(W::AlarmCalOffline)
        } else if n > 0 {
            format!("{}: {}", w.get(W::AlarmCalLink), w.count(W::SetCalNOne, n))
        } else {
            w.count(W::AlarmCalOkOne, events)
        };
        d.set_alarm_cal_state(alarm_row.into());
        d.set_alarm_cal_button(w.get(if n > 0 || status["ical"] == true { W::SetAdd } else { W::ClTitle }).into());
        let (on, enabled) = rules::gc_view(&s.google, s.switch.saved, s.alarm_last, s.switch.chosen);
        d.set_gc_on(on);
        d.set_gc_enabled(enabled);
        d.set_gc_hint(if enabled { String::new() } else { w.get(if s.google == "expired" { W::AlarmGcalExpired } else { W::AlarmGcalNeed }) }.into());
    });
}

/// For the ring view of the alarm panel: shows the Join key when the meeting's link passes the core's rule. Returns
/// why the last Join of this ring did not work.
pub fn ring(ui: &PanelWindow, ctx: &Ctx, alarm: &Alarm) -> Option<String> {
    ui.global::<MeetingData>().set_ring_join(mimi_core::meeting::allowed(&alarm.link));
    let failed = STATE.with_borrow(|s| s.join_failed.clone());
    failed.filter(|f| f.0 == alarm.id).map(|(_, m)| Words::of(ui, ctx.lang).say(&m))
}
