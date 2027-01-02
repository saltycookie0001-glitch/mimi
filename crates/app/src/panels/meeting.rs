//! Meeting (mimi-1.2: gcal.ts, meetings.ts, callink.ts, callist.ts, join.ts, alarm-gcal.ts): a new event for Google
//! Calendar, the next meetings with Join, the Google setup, "connect a calendar by its link", the calendar rows of
//! Settings and of the alarm panel, and the Join card. The window lives only while it shows: the state is kept here.
//! Everything that leaves the app goes through meeting_io.rs.

use super::alarm::PARKED_MS;
use super::{Ctx, Def};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::log::note;
use crate::notice;
use crate::{CalendarRow, MeetingData, MeetingRow, PanelWindow};
use chrono::NaiveDate;
use mimi_core::alarms::{cmd, now_ms};
use rules::When;
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;
use view::{Words, fill, height};
use words::W;

#[path = "meeting_act.rs"]
mod act;
#[path = "meeting_fake.rs"]
mod fake;
#[path = "meeting_io.rs"]
mod io;
#[path = "meeting_rules.rs"]
mod rules;
#[path = "meeting_view.rs"]
mod view;
#[path = "meeting_words.rs"]
mod words;

pub use act::{alarm_saved, form_opened, zone};
pub use io::{is_fake, stop};
pub use view::{ring, shared};

pub const DEF: Def = Def { start, wire, fill, event, height: || Some(height()), hold, back, closed, card, answer, ..Def::NONE };

const NAME: &str = "meeting";

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum View {
    #[default]
    Form,
    List,
    Setup,
    Pick,
    Steps,
}

/// A line that is said: a word of the panel, or a sentence of the core.
#[derive(Clone, PartialEq, Debug)]
enum Msg {
    Word(W),
    Core(String),
}

#[derive(Default, Clone, PartialEq, Debug)]
enum Link {
    #[default]
    Wait,
    Found,
    Busy,
    Done(Value),
    Failed(Msg),
}

/// The Google switch of the alarm form.
#[derive(Default, Clone, Copy)]
struct Switch {
    /// The alarm's own choice; None: a new alarm.
    saved: Option<bool>,
    chosen: Option<bool>,
}

#[derive(Default)]
struct State {
    dir: PathBuf,
    view: View,
    /// The panel that Back returns to ("settings", "alarm"), when it asked for this one.
    ret: Option<&'static str>,
    /// Google setup was reached from the form: Back goes there.
    from_form: bool,
    when: Option<When>,
    /// The date that `when.day` counts from: the day the form opened, also when Save comes after midnight.
    base: NaiveDate,
    /// When the panel closed on a typed event: the form is kept for PARKED_MS from then.
    parked: Option<i64>,
    /// The id of this form's event until Google confirms it: a second Save changes that event.
    event_id: Option<String>,
    /// The Client ID typed in the setup, kept when the panel closes. Never the secret, and never in a file.
    client_id: String,
    /// The Client ID field of this window has it.
    id_named: bool,
    /// The link was pasted and then refused: nothing watches the clipboard any more.
    pasted: bool,
    no_watch: bool,
    /// The ringing alarm whose Join is opening the browser now.
    ring_opening: Option<String>,
    length: u32,
    meet: bool,
    /// The last choice of the alarm form's Google switch.
    alarm_last: bool,
    /// The title field of this window has the form's text.
    named: bool,
    title: String,
    msg: Option<(Msg, bool)>,
    /// Which form asked: an answer for a closed one is said on a card.
    form: u64,
    saving: bool,
    /// The saved event: (its page, the Meet link).
    result: Option<(String, Option<String>)>,
    copied: Option<Msg>,
    list_msg: Option<Msg>,
    setup_msg: Option<(Msg, bool)>,
    setup_busy: bool,
    provider: usize,
    link: Link,
    masked: String,
    /// The text of the link field at the last change.
    typed: usize,
    since: Option<Instant>,
    paused: bool,
    attempt: u64,
    /// The line under "Calendars" and under "Google account" in Settings.
    cal_msg: Option<Msg>,
    google_msg: Option<Msg>,
    status: Value,
    google: String,
    switch: Switch,
    join_failed: Option<(String, Msg)>,
    /// (the card's id, what it says); "join:<alarm>" has a Join key.
    cards: Vec<(String, Msg, String)>,
    said: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { length: 30, meet: true, ..Default::default() });
    static MEETINGS: Rc<VecModel<MeetingRow>> = Rc::default();
    static CALENDARS: Rc<VecModel<CalendarRow>> = Rc::default();
}

fn start(backend: &Backend) {
    STATE.with_borrow_mut(|s| {
        s.dir = backend.dir.clone();
        s.meet = read_pref(&s.dir, "gcal_meet").unwrap_or(true);
        s.alarm_last = read_pref(&s.dir, "gcal_alarm").unwrap_or(false);
    });
    io::start(backend);
    let (status, google) = (io::status(), io::google_state());
    STATE.with_borrow_mut(|s| (s.status, s.google) = (status, google));
}

fn read_pref(dir: &std::path::Path, name: &str) -> Option<bool> {
    std::fs::read_to_string(dir.join(name)).ok().map(|t| t.trim() == "1")
}

/// false: the choice holds for this run only.
fn write_pref(dir: &std::path::Path, name: &str, on: bool) -> bool {
    let done = std::fs::write(dir.join(name), if on { "1" } else { "0" });
    if let Err(e) = &done {
        note!("{name} not saved: {e}");
    }
    done.is_ok()
}

impl State {
    /// The chosen time and the date it counts from.
    fn when(&mut self) -> (When, NaiveDate) {
        if self.when.is_none() {
            self.base = chrono::Local::now().date_naive();
        }
        (*self.when.get_or_insert_with(|| When::default_at(chrono::Local::now())), self.base)
    }

    /// A title is typed, no event is made of it, and it has not been left for too long.
    fn unsaved(&self, now: i64) -> bool {
        self.result.is_none() && !self.title.trim().is_empty() && self.parked.is_none_or(|at| now - at <= PARKED_MS)
    }

    fn drop_draft(&mut self) {
        (self.title, self.named, self.when, self.length, self.event_id, self.parked) = (String::new(), false, None, 30, None, None);
    }

    /// The panel shows again: a form that was left for too long is gone.
    fn revive(&mut self, now: i64) {
        if self.parked.is_some() && !self.unsaved(now) {
            self.drop_draft();
        }
        self.parked = None;
    }
}

fn hold() -> bool {
    STATE.with_borrow(|s| s.saving || matches!(s.view, View::Setup | View::Steps))
}

/// A title is typed in the form and no event is made of it yet, or a Client ID that is not used yet. The panel stays
/// free to close; an update waits.
pub fn typed() -> bool {
    STATE.with_borrow(|s| s.unsaved(now_ms()) || !s.client_id.trim().is_empty())
}

fn open(name: &str) {
    events::push(Ev::Open(name.into()));
}

fn stop_link(s: &mut State) {
    io::link_stop();
    (s.link, s.masked, s.since, s.paused, s.typed) = (Link::Wait, String::new(), None, false, 0);
    (s.pasted, s.no_watch) = (false, false);
    s.attempt += 1;
}

/// Back and Esc inside the panel.
fn back() -> bool {
    STATE.with_borrow_mut(|s| match s.view {
        View::Form => false,
        View::List => {
            s.view = View::Form;
            true
        }
        View::Setup if s.from_form => {
            s.view = View::Form;
            true
        }
        View::Steps => {
            stop_link(s);
            s.view = View::Pick;
            true
        }
        View::Setup | View::Pick => leave(s),
    })
}

/// Back to the one who asked for this view. false: nobody did.
fn leave(s: &mut State) -> bool {
    match s.ret {
        Some("list") => (s.view, s.ret) = (View::List, None),
        Some(name) => open(name),
        None => return false,
    }
    true
}

fn closed() {
    closed_at(now_ms());
}

fn closed_at(now: i64) {
    STATE.with_borrow_mut(|s| {
        if s.view == View::Steps {
            stop_link(s);
        }
        (s.view, s.ret, s.from_form, s.named) = (View::Form, None, false, false);
        // A typed event that was not made stays for a while; its id too, so that a second Save changes the same one.
        if s.unsaved(now) {
            s.parked = Some(now);
        } else {
            s.drop_draft();
        }
        (s.result, s.copied, s.msg, s.list_msg, s.setup_msg) = (None, None, None, None, None);
        s.form += 1;
    });
}

/// Keeps what the card of this id says and puts it in the queue. A Join card goes to the front: it is about now.
fn post(s: &mut State, id: String, msg: Msg, label: String) {
    s.cards.retain(|c| c.0 != id);
    if id.starts_with("join:") {
        notice::post_first(NAME, &id);
    } else {
        notice::post(NAME, &id);
    }
    s.cards.push((id, msg, label));
}

/// A short line on a card of its own.
fn say(s: &mut State, msg: Msg, label: String) {
    s.said += 1;
    let id = format!("said:{}", s.said);
    post(s, id, msg, label);
}

fn card(ui: &PanelWindow, ctx: &Ctx, id: &str) -> Option<notice::Card> {
    let (msg, label) = STATE.with_borrow(|s| s.cards.iter().find(|c| c.0 == id).map(|c| (c.1.clone(), c.2.clone())))?;
    let w = Words::of(ui, ctx.lang);
    if let Some(alarm) = id.strip_prefix("join:") {
        // The meeting may be gone, switched off, ringing or snoozed since: "in 1 min" is then no longer true.
        cmd::alarms_list().iter().find(|a| a.id == alarm && !a.off && a.stage != 3 && a.planned.is_none())?;
        let name = if label.is_empty() { w.get(W::JoinMeeting) } else { rules::short(&label, 30) };
        return Some(notice::Card { text: w.get(W::JoinSoon).replace("{label}", &name), keys: vec![w.get(W::GcJoin)], secs: Some(25) });
    }
    // A line with {why} keeps the reason in its label.
    let why = if label.is_empty() { String::new() } else { w.say(&Msg::Core(label)) };
    Some(notice::Card { text: w.say(&msg).replace("{why}", &why), keys: Vec::new(), secs: Some(if msg == Msg::Word(W::JoinOpening) { 3 } else { 6 }) })
}

fn answer(id: &str, key: Option<usize>) {
    STATE.with_borrow_mut(|s| s.cards.retain(|c| c.0 != id));
    if let (Some(alarm), Some(0)) = (id.strip_prefix("join:"), key) {
        let result = io::join(io::From::Card, alarm.to_owned());
        STATE.with_borrow_mut(|s| match result {
            Ok(()) => say(s, Msg::Word(W::JoinOpening), String::new()),
            Err(e) => say(s, Msg::Core(e), String::new()),
        });
    }
}

fn event(name: &str, value: &Value) {
    act::event(name, value);
}

fn wire(ui: &PanelWindow) {
    STATE.with_borrow_mut(|s| (s.named, s.id_named) = (false, false));
    let d = ui.global::<MeetingData>();
    d.set_view(-1);
    MEETINGS.with(|model| d.set_rows(ModelRc::from(model.clone())));
    CALENDARS.with(|model| d.set_calendars(ModelRc::from(model.clone())));
    act::wire(ui);
}

#[cfg(test)]
#[path = "meeting_tests.rs"]
mod tests;
