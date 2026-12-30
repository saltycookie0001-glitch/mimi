//! The due notice (mimi-1.2: today.ts announce) on the shared card of notice.rs. The core counts a notice as told only
//! when every card has appeared, so one that nobody could see is said again at the next start.

use super::{State, Word, act, on_screen, view, with};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::notice;
use crate::panels::{Ctx, job};
use crate::{PanelWindow, TodayData};
use mimi_core::todo::{self, list};
use slint::{ComponentHandle, Model, SharedString};

const NAME: &str = "today";
/// The card of a count: no task id can look like this.
const SUM: &str = "!sum";

#[derive(Clone, Debug)]
pub(super) struct Due {
    /// The task id, or SUM.
    pub card: String,
    /// Tasks that came due while the owner was away (else: together, just now).
    pub away: bool,
    pub count: usize,
    /// Date, time and title of a single task: when they change, its card goes.
    pub when: String,
    pub shown: bool,
}

fn when_of(s: &State, id: &str) -> Option<String> {
    let task = list::find(&s.doc, id).filter(|t| t.done.is_none())?;
    Some(format!("{} {} {}", task.date, task.time.as_deref().unwrap_or_default(), task.text))
}

/// Keeps the notice of "today-due"; returns the id of its card.
pub(super) fn add(s: &mut State, kind: &str, id: Option<&str>, count: usize) -> Option<String> {
    let (card, when) = match (kind, id) {
        ("one", Some(id)) => (id.to_owned(), when_of(s, id)?),
        _ => (SUM.to_owned(), String::new()),
    };
    // A count that is still waiting or on screen grows; it is not replaced.
    let (before, was_away) = s.due.iter().find(|d| d.card == SUM && card == SUM).map_or((0, false), |d| (d.count, d.away));
    s.due.retain(|d| d.card != card);
    s.due.push(Due { card: card.clone(), away: was_away || kind == "many", count: before + count, when, shown: false });
    Some(card)
}

/// Drops the notices of tasks that were finished, moved, edited or removed; returns their cards.
pub(super) fn drop_stale(s: &mut State) -> Vec<String> {
    let gone: Vec<String> = s.due.iter().filter(|d| d.card != SUM && when_of(s, &d.card).as_ref() != Some(&d.when)).map(|d| d.card.clone()).collect();
    s.due.retain(|d| !gone.contains(&d.card));
    gone
}

fn tell_core(s: &State) {
    if s.due.iter().all(|d| d.shown) {
        todo::today_due_shown();
    }
}

/// After a change of the list: its stale cards go. The call to notice.rs waits for the next turn, outside our borrow.
pub(super) fn sweep(s: &mut State) {
    let gone = drop_stale(s);
    if !gone.is_empty() {
        tell_core(s);
        job(move |_| gone.iter().for_each(|id| notice::retract(NAME, id)));
    }
}

/// "today-due". With Today on the screen the panel itself shows it (as 1.2), else a card.
pub(super) fn arrived(kind: String, id: Option<String>, count: usize) {
    job(move |_| {
        let card = if on_screen() { None } else { with(|s| add(s, &kind, id.as_deref(), count)) };
        match card {
            Some(card) => notice::post(NAME, &card),
            // The panel shows it, or the task is gone: nothing of this one waits.
            None => with(|s| tell_core(s)),
        }
    });
}

/// 0 one, 1 few, 2 many (RU); EN and AZ have one and many.
pub(super) fn plural(lang: i32, n: usize) -> usize {
    match (lang, n % 10, n % 100) {
        (1, 1, h) if h != 11 => 0,
        (1, 2..=4, h) if !(12..=14).contains(&h) => 1,
        (1, ..) => 2,
        _ => usize::from(n != 1) * 2,
    }
}

pub(super) fn card(ui: &PanelWindow, ctx: &Ctx, id: &str) -> Option<notice::Card> {
    view::LANG.set(Backend::words(ctx.lang).clamp(0, 2) as usize);
    let words: Vec<SharedString> = ui.global::<TodayData>().get_words().iter().collect();
    let word = |w: Word| words.get(w as usize).map_or_else(String::new, |w| w.as_str().to_owned());
    with(|s| {
        sweep(s);
        let at = s.due.iter().position(|d| d.card == id)?;
        s.due[at].shown = true;
        let due = &s.due[at];
        let card = if id == SUM {
            let form = plural(view::LANG.get() as i32, due.count);
            let line = if due.away { [Word::AwayOne, Word::AwayFew, Word::AwayMany] } else { [Word::DueOne, Word::DueFew, Word::DueMany] };
            notice::Card { text: word(line[form]).replace("{n}", &due.count.to_string()), keys: vec![word(Word::OpenKey)], secs: Some(12) }
        } else {
            let task = list::find(&s.doc, id)?;
            let text = task.time.as_ref().map_or_else(|| task.text.clone(), |t| format!("{t} · {}", task.text));
            notice::Card { text, keys: vec![word(Word::DoneKey), word(Word::LaterKey)], secs: Some(14) }
        };
        tell_core(s);
        Some(card)
    })
}

pub(super) fn answer(id: &str, key: Option<usize>) {
    // Ev::Open, not Ev::Show: the owner pressed the key, so it opens over any panel.
    if key == Some(0) && id == SUM {
        events::push(Ev::Open(NAME.into()));
    }
    let id = id.to_owned();
    job(move |_| {
        with(|s| {
            s.due.retain(|d| d.card != id);
            tell_core(s);
        });
        match key {
            _ if id == SUM => {}
            Some(0) => act("done", &id),
            Some(1) => act("snooze", &id),
            _ => {}
        }
    });
}
