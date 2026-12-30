//! Updates (mimi-1.2: update-flow.ts, settings.ts, whatsnew.ts): the glaze bowl panel, the Settings row, the mark on
//! the gear of Home, the tray entry, two cards and "What's new". The download, the signature check and the start of the
//! installer are `mimi_shell::update`; the states are update_state.rs.
//!
//! Nothing installs without a tap. Between the download and the start everything is written to disk, and a ring, a
//! focus round or typed text holds the checked file until the owner taps again.

use super::{Ctx, Def, PANELS, job};
use crate::backend::{self, Backend};
use crate::events::{self, Ev};
use crate::log::note;
use crate::notice;
use crate::{PanelWindow, UpdateData, host};
use mimi_shell::tray;
use mimi_shell::update::{self, Progress, Updater, schedule};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

#[path = "update_bowl.rs"]
mod bowl;
#[path = "update_state.rs"]
mod state;

use state::{Block, Busy, Fault, Key, Sign, Stage, State, Step, View};

pub const DEF: Def = Def { start, wire, fill, event, closed, card, answer, ..Def::NONE };

const NAME: &str = "update";
/// The cards.
const FREE: &str = "ready";
const FAILED: &str = "failed";
/// "What's new" shows this long after the start, and stays this long (mimi-1.2: whatsnew.ts).
const NEWS_AFTER: Duration = Duration::from_secs(7);
const NEWS_STAYS: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Here {
    state: State,
    updater: Option<Arc<Updater>>,
    /// This Mimi can be updated: an installed release (or a made-up scene of a test).
    on: bool,
    /// The panel shows.
    shown: bool,
    schedule: Option<schedule::Schedule>,
}

thread_local! {
    static HERE: RefCell<Here> = RefCell::default();
    static NEWS: Timer = Timer::default();
    static NEWS_END: Timer = Timer::default();
}

fn with<R>(work: impl FnOnce(&mut Here) -> R) -> R {
    HERE.with_borrow_mut(work)
}

/// The updater of an installed release, or of a test of the whole app; None: this Mimi never asks and never installs.
fn make() -> Option<Arc<Updater>> {
    // Debug builds only: "port|public key|file": a server on this PC, and a start that only writes that file.
    #[cfg(debug_assertions)]
    if let Ok(spec) = std::env::var("MIMI_UPDATE_TEST") {
        let mut part = spec.split('|');
        let (port, key, record) = (part.next()?.parse().ok()?, part.next()?.to_owned(), part.next()?);
        return update::local_test(backend::VERSION, port, key, record.into()).ok().map(Arc::new);
    }
    let version = backend::UPDATES?;
    if cfg!(debug_assertions) || !mimi_core::installdir::running_installed() {
        return None;
    }
    Updater::new(version).inspect_err(|e| note!("updates off: {e}")).ok().map(Arc::new)
}

/// Debug builds only, for pictures: a made-up state. No updater: its keys lead nowhere.
fn made_up() -> Option<State> {
    let name = std::env::var("MIMI_UPDATE_FAKE").ok().filter(|_| cfg!(debug_assertions))?;
    let stage = match name.as_str() {
        "available" => Stage::Idle,
        "checking" => Stage::Checking,
        "latest" => Stage::Latest,
        "saving" => Stage::Saving,
        "fail-check" => Stage::NoAnswer(Fault::Offline),
        "down" => Stage::Downloading(62),
        "unknown" => Stage::Downloading(-1),
        "inst" => Stage::Installing,
        "waiting" => Stage::Waiting(Some(Block::Focus)),
        "free" => Stage::Waiting(None),
        "fail-network" => Stage::Failed(Fault::Network),
        "fail-signature" => Stage::Failed(Fault::Signature),
        "done" => Stage::Done,
        "card" => Stage::Waiting(None),
        "card-fail" => Stage::Failed(Fault::Network),
        _ => return None,
    };
    let offer = (!matches!(stage, Stage::Latest | Stage::Done | Stage::Checking)).then(|| "1.4.0".to_owned());
    Some(State { offer, stage, ready: false })
}

/// For a worker thread: the answer goes to the UI thread.
fn send(name: &'static str, value: Value) {
    // Fails only when the loop has ended: nothing is left to tell.
    let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core(name.into(), value)));
}

fn fault(r: &Result<(), update::Error>) -> Value {
    r.as_ref().err().map_or(Value::Null, |e| {
        note!("update: {e}");
        e.kind().into()
    })
}

fn result(v: &Value) -> Result<(), Fault> {
    v.as_str().map_or(Ok(()), |kind| Err(Fault::of(kind)))
}

fn start(backend: &Backend) {
    let fake = made_up();
    // The two cards, for their pictures.
    if let Some(name) = std::env::var_os("MIMI_UPDATE_FAKE").filter(|_| fake.is_some()) {
        if name == "card" {
            notice::post(NAME, FREE);
        } else if name == "card-fail" {
            notice::post(NAME, FAILED);
        }
    }
    let updater = make();
    with(|h| {
        h.on = updater.is_some() || fake.is_some();
        h.state = fake.unwrap_or_default();
        h.updater = updater.clone();
    });
    let Some(updater) = updater else { return };
    let schedule = schedule::spawn(updater, |told| {
        send(
            "update-found",
            match told {
                schedule::Notice::Ready(v) => v.into(),
                schedule::Notice::None => Value::Null,
            },
        );
    });
    with(|h| h.schedule = schedule);
    news(backend);
}

/// The first start after an update says so once. A debug build writes no marker (the core refuses).
fn news(backend: &Backend) {
    mimi_core::whatsnew::spawn(&backend.dir);
    let dir = backend.dir.clone();
    NEWS.with(|t| {
        t.start(TimerMode::SingleShot, NEWS_AFTER, move || {
            let dir = dir.clone();
            job(move |_| {
                if !news_due(|| mimi_core::whatsnew::whats_new(&dir, backend::VERSION).is_some()) {
                    return;
                }
                // Over a closed Mimi or Home only; anything else is left alone.
                events::push(Ev::Show(NAME));
                NEWS_END.with(|t| {
                    t.start(TimerMode::SingleShot, NEWS_STAYS, || {
                        if with(|h| h.shown && h.state.stage == Stage::Done) {
                            events::push(Ev::Dismiss);
                        }
                    });
                });
            });
        });
    });
}

/// Puts the news on the panel. Not over a download or a check: its answer would be lost. `take` marks the version as
/// told, so it runs only when the panel is free; else the next start tells.
fn news_due(take: impl FnOnce() -> bool) -> bool {
    with(|h| h.state.stage == Stage::Idle && take() && h.state.news())
}

/// At exit: a checked installer that did not run is removed, and the checks end.
pub fn stop() {
    let (updater, schedule) = with(|h| (h.updater.clone(), h.schedule.take()));
    drop(schedule);
    if let Some(updater) = updater {
        updater.discard_ready();
    }
}

fn wire(ui: &PanelWindow) {
    ui.global::<UpdateData>().on_act(|key| job(move |ctx| act(ctx, &key)));
}

fn name_of(key: Key) -> &'static str {
    match key {
        Key::Install => "install",
        Key::Check => "check",
        Key::Restart => "restart",
        Key::Later => "later",
        Key::Retry => "retry",
        Key::Download => "download",
        Key::Ok => "ok",
    }
}

fn act(ctx: &Ctx, key: &str) {
    match key {
        "install" | "restart" | "retry" => {
            let next = with(|h| h.state.tap());
            step(ctx, next);
        }
        "check" => {
            let next = with(|h| h.state.check());
            step(ctx, next);
        }
        "download" => open_page(),
        "later" | "ok" => {
            with(|h| h.state.seen());
            events::push(Ev::Dismiss);
        }
        _ => {}
    }
}

/// Text that the owner typed and that a restart would lose.
pub(super) fn typed() -> bool {
    // What holds off an outside click would be lost too. Spotify's setup step stays noted after its panel went.
    PANELS.iter().filter(|p| p.name != "spotify").any(|p| (p.def.hold)())
        || super::spotify::in_setup()
        || super::alarm::typed()
        || super::shelf::typed()
        || super::today::unkept()
        || super::meeting::typed()
}

/// What a restart would lose now.
fn busy(ctx: &Ctx) -> Busy {
    Busy {
        ring: mimi_core::alarms::RINGING.load(SeqCst) || PANELS.iter().any(|p| (p.def.pinned)()),
        focus: super::focus::round().is_some(),
        typed: typed(),
        convert: super::convert::running(),
        phone: super::shelf::linked(),
        unsaved: ctx.backend.unsaved() || super::focus::length_unsaved(),
    }
}

/// The answer of a worker; after a panic the failed one, so that the panel does not wait for ever.
fn or_failed(work: impl FnOnce() -> Value, failed: Value) -> Value {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or(failed)
}

/// The answer of a download or of the start of the installer; a panic is a failure too.
fn outcome(work: impl FnOnce() -> Result<(), update::Error>) -> Value {
    or_failed(|| fault(&work()), "other".into())
}

/// Does what the state asks for. Slow work runs on its own thread and answers with an "update-..." event.
fn step(ctx: &Ctx, next: Option<Step>) {
    let Some(updater) = with(|h| h.updater.clone()) else { return };
    match next {
        None => {}
        Some(Step::Check) => {
            std::thread::spawn(move || {
                let work = || match updater.check() {
                    Ok(v) => json!({ "version": v }),
                    Err(e) => {
                        note!("update check: {e}");
                        json!({ "fault": e.kind() })
                    }
                };
                send("update-checked", or_failed(work, json!({ "fault": "other" })));
            });
        }
        Some(Step::Download) => {
            std::thread::spawn(move || {
                let got = outcome(|| {
                    updater.prepare(|p| {
                        if let Progress::Percent(n) = p {
                            send("update-percent", n.into());
                        }
                    })
                });
                send("update-got", got);
            });
        }
        Some(Step::Guard) => {
            let busy = busy(ctx);
            let next = with(|h| h.state.guard(busy));
            step(ctx, next);
        }
        Some(Step::Save) => {
            std::thread::spawn(|| send("update-saved", or_failed(|| backend::flush_for_update().into(), false.into())));
        }
        Some(Step::Launch) => {
            std::thread::spawn(move || send("update-started", outcome(|| updater.launch_ready())));
        }
        // The installer runs: it closes Mimi, so Mimi closes first.
        Some(Step::Quit) => events::push(Ev::Quit),
    }
}

fn open_page() {
    let Some(updater) = with(|h| h.updater.clone()) else { return };
    let url = updater.download_page();
    // A test run opens no browser.
    if host::fake() {
        return note!("test: open {url}");
    }
    std::thread::spawn(move || {
        let opened = (mimi_shell::opener::opener())(mimi_core::host::Open::Url(url));
        if opened.is_err() {
            send("update-not-opened", Value::Null);
        }
    });
}

fn event(name: &str, value: &Value) {
    // The next step needs the app's state: it runs as a job.
    let then = |next: Option<Step>| {
        if next.is_some() {
            job(move |ctx| step(ctx, next));
        }
    };
    match name {
        "update-found" => with(|h| h.state.found(value.as_str().map(str::to_owned))),
        "update-checked" => with(|h| {
            let found = value["fault"].as_str().map_or_else(|| Ok(value["version"].as_str().map(str::to_owned)), |k| Err(Fault::of(k)));
            h.state.checked(found);
        }),
        "update-percent" => with(|h| h.state.percent(value.as_i64().unwrap_or(-1))),
        "update-got" => {
            then(with(|h| h.state.downloaded(result(value))));
            failed();
        }
        "update-saved" => {
            let ok = value.as_bool() == Some(true);
            job(move |ctx| {
                let busy = busy(ctx);
                let next = with(|h| h.state.saved(ok, busy));
                failed();
                step(ctx, next);
            });
        }
        "update-started" => {
            then(with(|h| h.state.launched(result(value))));
            failed();
        }
        "update-not-opened" => with(|h| h.state.not_opened()),
        // A ring, a focus round, a conversion or a phone link may have ended.
        _ if ["alarm", "focus", "conv", "beam", "shelf"].iter().any(|p| name.starts_with(p)) && with(|h| matches!(h.state.stage, Stage::Waiting(Some(_)))) => {
            job(|ctx| {
                let busy = busy(ctx);
                if with(|h| h.state.look(busy) && !h.shown) {
                    notice::post(NAME, FREE);
                }
            });
        }
        _ => {}
    }
}

/// A failure that nobody watches gets a card.
fn failed() {
    if with(|h| matches!(h.state.stage, Stage::Failed(_)) && !h.shown) {
        notice::post(NAME, FAILED);
    }
}

fn closed() {
    NEWS_END.with(Timer::stop);
    with(|h| {
        h.shown = false;
        h.state.seen();
    });
}

fn card(ui: &PanelWindow, _: &Ctx, id: &str) -> Option<notice::Card> {
    let d = ui.global::<UpdateData>();
    let (stage, version) = with(|h| (h.state.stage.clone(), h.state.offer.clone().unwrap_or_default()));
    match (id, stage) {
        (FREE, Stage::Waiting(None)) => Some(notice::Card { text: put(&d.get_w_card_ready(), "v", version), keys: vec![d.get_w_restart().into(), d.get_w_later().into()], secs: None }),
        (FAILED, Stage::Failed(_)) => Some(notice::Card { text: d.get_w_card_fail().into(), keys: vec![d.get_w_retry().into(), d.get_w_download().into()], secs: Some(60) }),
        _ => None,
    }
}

fn answer(id: &str, key: Option<usize>) {
    let key = match (id, key) {
        (FREE, Some(0)) => "restart",
        (FAILED, Some(0)) => "retry",
        (FAILED, Some(1)) => "download",
        _ => return,
    };
    job(move |ctx| act(ctx, key));
    if key != "download" {
        // The owner sees how it goes.
        events::push(Ev::Open(NAME.into()));
    }
}

fn why(d: &UpdateData<'_>, fault: Fault) -> SharedString {
    match fault {
        Fault::Network => d.get_w_f_network(),
        Fault::Unavailable => d.get_w_f_unavailable(),
        Fault::Signature => d.get_w_f_signature(),
        Fault::Installer => d.get_w_f_installer(),
        Fault::Open => d.get_w_f_open(),
        Fault::Save => d.get_w_f_save(),
        Fault::Offline => d.get_w_f_offline(),
        // Never on the panel: State::downloaded takes it as "up to date".
        Fault::Gone => d.get_w_f_other(),
        Fault::Other => d.get_w_f_other(),
    }
}

fn blocked(d: &UpdateData<'_>, block: Option<Block>) -> SharedString {
    match block {
        None => d.get_w_free(),
        Some(Block::Ring) => d.get_w_block_ring(),
        Some(Block::Focus) => d.get_w_block_focus(),
        Some(Block::Typed) => d.get_w_block_typed(),
        Some(Block::Convert) => d.get_w_block_convert(),
        Some(Block::Phone) => d.get_w_block_phone(),
        Some(Block::Unsaved) => d.get_w_block_unsaved(),
    }
}

/// The word with its `{name}` filled in.
fn put(template: &str, name: &str, value: impl std::fmt::Display) -> String {
    template.replace(&format!("{{{name}}}"), &value.to_string())
}

/// The title, the line under it and whether that line is a fault.
fn words(d: &UpdateData<'_>, state: &State) -> (String, String, bool) {
    let v = state.offer.as_deref().unwrap_or(backend::VERSION);
    let ready = || put(&d.get_w_up_ready(), "v", v);
    match &state.stage {
        Stage::Idle if state.offer.is_some() => (ready(), d.get_w_sub_inst().into(), false),
        Stage::Idle => (d.get_w_updates().into(), d.get_w_up_auto().into(), false),
        Stage::Checking => (d.get_w_checking().into(), d.get_w_up_auto().into(), false),
        Stage::Latest => (put(&d.get_w_up_to_date(), "v", backend::VERSION), d.get_w_up_auto().into(), false),
        Stage::NoAnswer(f) => (d.get_w_updates().into(), why(d, *f).into(), true),
        Stage::Downloading(0) => (d.get_w_title_down().into(), d.get_w_sub_start().into(), false),
        Stage::Downloading(_) => (d.get_w_title_down().into(), put(&d.get_w_sub_down(), "v", v), false),
        Stage::Saving | Stage::Installing => (d.get_w_title_inst().into(), d.get_w_sub_inst().into(), false),
        Stage::Waiting(block) => (ready(), blocked(d, *block).into(), false),
        Stage::Failed(f) => (d.get_w_title_fail().into(), why(d, *f).into(), true),
        Stage::Done => {
            let note = put(&d.get_w_note_updated(), "v", backend::VERSION).replace("{line}", &d.get_w_note());
            (d.get_w_title_done().into(), note, false)
        }
    }
}

fn caption(d: &UpdateData<'_>, key: Key) -> SharedString {
    match key {
        Key::Install => d.get_w_install(),
        Key::Check => d.get_w_check(),
        Key::Restart => d.get_w_restart(),
        Key::Later => d.get_w_later(),
        Key::Retry => d.get_w_retry(),
        Key::Download => d.get_w_download(),
        Key::Ok => d.get_w_ok(),
    }
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let d = ui.global::<UpdateData>();
    let shown = super::index(NAME).is_some_and(|i| i as i32 == ui.get_page());
    let waits = with(|h| {
        h.shown = shown;
        matches!(h.state.stage, Stage::Waiting(_))
    });
    if waits && shown {
        let busy = busy(ctx);
        with(|h| h.state.look(busy));
    }
    if !with(|h| h.state.stage == Stage::Waiting(None)) || shown {
        notice::retract(NAME, FREE);
    }
    if !shown {
        return;
    }
    let (state, on) = with(|h| (h.state.clone(), h.on));
    let (view, (title, sub, bad), chip) = if on {
        let chip = state.offer.as_deref().unwrap_or(backend::VERSION);
        (View::of(&state), words(&d, &state), format!("Mimi {chip}"))
    } else {
        let view = View { level: 24, red: false, sign: Sign::Arrow, keys: &[] };
        (view, (d.get_w_updates().into(), d.get_w_only_installed().into(), false), format!("Mimi {}", backend::VERSION))
    };
    d.set_chip(chip.into());
    d.set_fresh(on && state.offer.is_some() && state.stage != Stage::Done);
    d.set_title(title.into());
    d.set_sub(sub.into());
    d.set_bad(bad);
    let (sign, percent) = match view.sign {
        Sign::Percent(p) => (0, p),
        Sign::Arrow => (1, 0),
        Sign::Box => (2, 0),
        Sign::Check => (3, 0),
        Sign::Bang => (4, 0),
        Sign::Dots => (5, 0),
    };
    d.set_sign(sign);
    d.set_percent(percent.to_string().into());
    d.set_pct_aria(put(&d.get_w_pct_aria(), "n", percent).into());
    d.set_bowl(bowl::image(ctx.theme, view.level, view.red, ui.window().scale_factor()));
    d.set_surface(bowl::surface(view.level));
    d.set_keys(ModelRc::new(VecModel::from(view.keys.iter().map(|k| name_of(*k).into()).collect::<Vec<SharedString>>())));
    d.set_captions(ModelRc::new(VecModel::from(view.keys.iter().map(|k| caption(&d, *k)).collect::<Vec<SharedString>>())));
}

/// The update row of Settings.
pub struct Line {
    pub sub: String,
    pub chip: SharedString,
    /// The amber key: there is something to take.
    pub main: bool,
    pub enabled: bool,
    /// The row also shows at the top of the list.
    pub top: bool,
}

pub fn line(ui: &PanelWindow) -> Line {
    let d = ui.global::<UpdateData>();
    let (state, on) = with(|h| (h.state.clone(), h.on));
    let v = state.offer.clone().unwrap_or_default();
    let check = |sub: String, enabled| Line { sub, chip: d.get_w_check(), main: false, enabled, top: false };
    let show = |sub: String, main| Line { sub, chip: d.get_w_show(), main, enabled: true, top: true };
    if !on {
        return check(d.get_w_only_installed().into(), false);
    }
    match &state.stage {
        Stage::Idle if state.offer.is_some() => Line { sub: put(&d.get_w_up_ready(), "v", v), chip: d.get_w_install(), main: true, enabled: true, top: true },
        Stage::Idle | Stage::Done => check(d.get_w_up_auto().into(), true),
        Stage::Checking => check(d.get_w_checking().into(), false),
        Stage::Latest => check(put(&d.get_w_up_to_date(), "v", backend::VERSION), true),
        Stage::NoAnswer(f) => check(why(&d, *f).into(), true),
        Stage::Downloading(_) => show(d.get_w_title_down().into(), false),
        Stage::Saving | Stage::Installing => show(d.get_w_sub_inst().into(), false),
        Stage::Waiting(block) => show(blocked(&d, *block).into(), true),
        Stage::Failed(f) => show(why(&d, *f).into(), true),
    }
}

/// The key of that row. Install starts at once and shows its panel.
pub fn line_tap(ctx: &Ctx) {
    let (stage, offer) = with(|h| (h.state.stage.clone(), h.state.offer.is_some()));
    match stage {
        Stage::Idle if offer => {
            act(ctx, "install");
            events::push(Ev::Open(NAME.into()));
        }
        Stage::Idle | Stage::Done | Stage::Latest | Stage::NoAnswer(_) => act(ctx, "check"),
        _ => events::push(Ev::Open(NAME.into())),
    }
}

/// The mark on the gear of Home and the gear's name then.
pub fn mark(ui: &PanelWindow) -> (i32, SharedString) {
    let d = ui.global::<UpdateData>();
    let mark = with(|h| if h.on { h.state.mark() } else { 0 });
    let name = match mark {
        1 => d.get_w_gear_avail(),
        2 => d.get_w_gear_down(),
        3 => d.get_w_gear_fail(),
        _ => SharedString::new(),
    };
    (mark, name)
}

/// The tray entry: greyed, and what it says.
pub fn tray() -> (bool, tray::Update) {
    with(|h| {
        let version = || h.state.offer.clone().unwrap_or_else(|| backend::VERSION.into());
        let said = match h.state.stage {
            Stage::Checking => tray::Update::Checking,
            Stage::Latest => tray::Update::Latest(version()),
            Stage::NoAnswer(_) => tray::Update::Failed,
            _ if h.state.offer.is_some() => tray::Update::Ready(version()),
            _ => tray::Update::Idle,
        };
        (!h.on, said)
    })
}

/// A tap on it: a waiting or running update shows its panel (true); else it asks again and the entry says what came.
pub fn tray_tap(ctx: &Ctx) -> bool {
    let open = with(|h| h.state.offer.is_some() || !matches!(h.state.stage, Stage::Idle | Stage::Checking | Stage::Latest | Stage::NoAnswer(_) | Stage::Done));
    if !open {
        act(ctx, "check");
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release must be newer than the last Tauri Mimi, or that one is offered as an update.
    #[test]
    fn the_product_version_of_a_release_is_above_the_tauri_app() {
        if let Some(v) = backend::UPDATES {
            let n: Vec<u32> = v.split('.').map(|p| p.parse().unwrap()).collect();
            assert!(update::valid_version(v) && n > vec![1, 2, 0], "{v}");
        }
    }

    #[test]
    fn a_worker_that_panics_still_answers() {
        assert_eq!(or_failed(|| panic!("test"), false.into()), Value::Bool(false));
    }

    /// Without the guard the worker dies and the panel stays on "Downloading" or "Installing".
    #[test]
    fn a_download_or_a_start_that_panics_is_a_failure() {
        let got = outcome(|| panic!("test"));
        assert_eq!(result(&got), Err(Fault::Other));
        assert_eq!(outcome(|| Ok(())), Value::Null);
    }

    #[test]
    fn the_news_is_not_marked_as_told_while_a_download_runs() {
        let mut taken = false;
        with(|h| h.state.stage = Stage::Downloading(5));
        assert!(!news_due(|| {
            taken = true;
            true
        }));
        assert!(!taken);
        with(|h| h.state.stage = Stage::Idle);
        assert!(news_due(|| true));
        with(|h| h.state = State::default());
    }

    #[test]
    fn a_dev_build_has_no_updater() {
        assert!(std::env::var_os("MIMI_UPDATE_TEST").is_some() || make().is_none());
    }
}
