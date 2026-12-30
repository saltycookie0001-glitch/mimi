//! The phone link of the Shelf (mimi-1.2: beam.ts). The server is mimi-core's; here are its states on the panel.

use super::text::{self, Word, Words};
use super::work::{self, Cmd, Msg};
use super::{TICK, pop, say, with};
use crate::ShelfData;
use serde_json::Value;
use slint::{Image, SharedString, Timer};
use std::time::{Duration, Instant};

/// The phone link, from the choice of the network to its end.
#[derive(Default)]
pub(super) struct Beam {
    /// Counts the sessions: a late answer to a stopped one is dropped.
    turn: u32,
    /// What to send: a shelf item or a dropped file; neither: receive.
    id: Option<String>,
    path: Option<String>,
    /// (address, name) when there is more than one network.
    pub(super) pick: Vec<(String, String)>,
    pub(super) link: Option<Link>,
}

pub(super) struct Link {
    url: String,
    /// The file that is sent; "" when receiving.
    name: String,
    ends: Instant,
    started: Instant,
    qr: Image,
    state: String,
    n: usize,
    seen: bool,
    desk: String,
}

pub(super) fn status(value: &Value) {
    let changed = with(|s| {
        let Some(link) = s.beam.as_mut().and_then(|b| b.link.as_mut()) else { return false };
        let (state, n) = (value["state"].as_str().unwrap_or_default(), value["n"].as_u64().unwrap_or(0) as usize);
        let changed = link.state != state || link.n != n;
        (link.state, link.n) = (state.to_owned(), n);
        link.seen = value["seen"].as_bool().unwrap_or(false);
        link.desk = value["desk"].as_str().unwrap_or_default().to_owned();
        changed
    });
    if changed {
        pop(); // a finished transfer shows itself also when Mimi is closed
    }
}

pub(super) fn begin(id: Option<String>, path: Option<String>) {
    with(|s| {
        s.turn += 1;
        s.beam = Some(Beam { turn: s.turn, id, path, pick: Vec::new(), link: None });
    });
    work::send(Cmd::Adapters);
}

pub(super) fn adapters(list: Vec<(String, String)>) {
    if list.is_empty() {
        with(|s| s.beam = None);
        return say(Msg::NoWifi);
    }
    if list.len() == 1 {
        return go(&list[0].0);
    }
    // Several networks: the owner picks the one that the phone uses.
    with(|s| {
        if let Some(b) = s.beam.as_mut() {
            b.pick = list;
        }
    });
}

fn go(ip: &str) {
    let cmd = with(|s| {
        let b = s.beam.as_mut()?;
        b.pick.clear();
        Some(Cmd::BeamStart { turn: b.turn, ip: ip.to_owned(), id: b.id.clone(), path: b.path.clone() })
    });
    cmd.into_iter().for_each(work::send);
}

pub(super) fn started(turn: u32, result: Result<Value, String>) {
    if with(|s| s.beam.as_ref().is_none_or(|b| b.turn != turn)) {
        // Stopped while it started.
        if result.is_ok() {
            work::send(Cmd::BeamStop);
        }
        return;
    }
    match result {
        Ok(info) => {
            let url = info["url"].as_str().unwrap_or_default().to_owned();
            let now = Instant::now();
            let status = &info["status"];
            let link = Link {
                qr: qr(&url),
                url,
                name: info["name"].as_str().unwrap_or_default().to_owned(),
                ends: now + Duration::from_secs(info["secs"].as_u64().unwrap_or(0)),
                started: now,
                state: status["state"].as_str().unwrap_or("waiting").to_owned(),
                n: status["n"].as_u64().unwrap_or(0) as usize,
                seen: status["seen"].as_bool().unwrap_or(false),
                desk: status["desk"].as_str().unwrap_or("none").to_owned(),
            };
            with(|s| {
                if let Some(b) = s.beam.as_mut() {
                    b.link = Some(link);
                }
            });
        }
        Err(e) => {
            with(|s| s.beam = None);
            say(if e == "no-wifi" { Msg::NoWifi } else { Msg::Error(e) });
        }
    }
}

fn qr(url: &str) -> Image {
    let Some((width, dark)) = mimi_core::shelf::qr_modules(url) else { return Image::default() };
    let (side, pixels) = text::qr_pixels(width, &dark);
    Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(&pixels, side, side))
}

pub(super) fn stop() {
    with(|s| {
        s.turn += 1;
        s.beam = None;
    });
    TICK.with(Timer::stop);
    work::send(Cmd::BeamStop);
}

/// The owner picked one of several networks.
pub(super) fn choose(row: &str) {
    let ip = with(|s| s.beam.as_ref().and_then(|b| b.pick.get(row.parse::<usize>().ok()?)).map(|a| a.0.clone()));
    if let Some(ip) = ip {
        go(&ip);
    }
}

/// The link goes to the clipboard.
pub(super) fn copy() {
    if let Some(url) = with(|s| s.beam.as_ref().and_then(|b| b.link.as_ref()).map(|l| l.url.clone())) {
        work::send(Cmd::Copy(url, Msg::LinkCopied));
    }
}

pub(super) fn fill(data: &ShelfData, beam: Option<&Beam>, words: &Words<SharedString>, lang: i32) {
    data.set_beam(beam.is_some());
    let link = beam.and_then(|b| b.link.as_ref());
    data.set_linked(link.is_some());
    if let Some(l) = link {
        let left = l.ends.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64;
        let over = text::over(&l.state, left);
        data.set_qr(l.qr.clone());
        data.set_over(over);
        data.set_what(if l.name.is_empty() { words.get(Word::Receiving).into() } else { words.get(Word::Sending).replace("{name}", &l.name).into() });
        data.set_state(text::beam_state(words, &l.state, l.n, l.seen, left, lang).into());
        data.set_desk(match l.desk.as_str() {
            _ if !l.name.is_empty() => SharedString::new(),
            "ok" => words.get(Word::DeskSaved).into(),
            "fail" => words.get(Word::DeskFail).into(),
            _ => words.get(Word::DeskNote).into(),
        });
        data.set_time(if over { SharedString::new() } else { words.get(Word::ClosesIn).replace("{time}", &text::mmss(left)).into() });
        data.set_url(if over { SharedString::new() } else { l.url.as_str().into() });
        data.set_firewall(!over && text::firewall(&l.state, l.seen, l.started.elapsed().as_secs()));
    }
}
