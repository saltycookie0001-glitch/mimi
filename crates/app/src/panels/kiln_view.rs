//! What the Kiln shows: the state turned into the data of `KilnData`.

use super::rules::{self, Eyes, Frame, Phase};
use super::{KILN, MIRROR, State, art};
use crate::backend::Backend;
use crate::panels::focus;
use crate::pet::maths;
use crate::theme::THEMES;
use crate::{KilnData, KilnFrame, KilnPiece, PanelWindow};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

/// The places in `KilnData.words` (the order of kiln.txt); a plural word takes four: one, few, many, other.
mod word {
    pub const START: usize = 3;
    pub const STOP: usize = 4;
    pub const TRYON: usize = 5;
    pub const NEWPIECE: usize = 6;
    pub const NEW: usize = 7;
    pub const SESSION: usize = 8;
    pub const FIRED: usize = 9;
    pub const HINT: usize = 10;
    pub const QUIET: usize = 11;
    pub const ALL: usize = 12;
    pub const WARM: usize = 13;
    pub const COUNT: usize = 14;
    pub const COUNT_ARIA: usize = 15;
    pub const PIPS_ARIA: usize = 16;
    pub const OWNED: usize = 17;
    pub const WORN: usize = 18;
    pub const BREAK: usize = 22;
    pub const KINDS: usize = 23;
    pub const NAMES: usize = 27;
    pub const FIRES: usize = 35;
    pub const QUIET_SUB: usize = 39;
    pub const WELCOME: usize = 43;
    pub const STARS: usize = 47;
    pub const DAYS: usize = 51;
    pub const STREAK: usize = 55;
}

const KINDS: [&str; 4] = ["hat", "glaze", "tint", "mood"];
const NAMES: [&str; 8] = ["beret", "wink", "celadon", "blush", "teapot", "honey", "sprout", "starry"];

/// The pieces and the pips.
type Models = (Rc<VecModel<KilnPiece>>, Rc<VecModel<bool>>);

thread_local! {
    /// The models of the window: only rows that differ change, so a key keeps the keyboard focus.
    static MODELS: RefCell<Models> = RefCell::default();
}

pub(super) fn wire(ui: &PanelWindow) {
    let (pieces, pips) = (Rc::new(VecModel::default()), Rc::new(VecModel::default()));
    let data = ui.global::<KilnData>();
    data.set_pieces(ModelRc::from(pieces.clone()));
    data.set_pips(ModelRc::from(pips.clone()));
    MODELS.set((pieces, pips));
}

fn put<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        return model.set_vec(rows);
    }
    for (i, row) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&row) {
            model.set_row_data(i, row);
        }
    }
}

/// The words as the app uses them.
struct Words {
    list: Vec<String>,
    lang: i32,
}

impl Words {
    fn get(&self, at: usize) -> &str {
        self.list.get(at).map_or("", String::as_str)
    }

    fn count(&self, from: usize, n: u32) -> String {
        focus::rules::plural(self.list.get(from..from + 4).unwrap_or_default(), self.lang, n)
    }

    /// The word with its placeholders filled.
    fn filled(&self, at: usize, values: &[(&str, u32)]) -> String {
        values.iter().fold(self.get(at).to_owned(), |line, (key, n)| line.replace(&format!("{{{key}}}"), &n.to_string()))
    }
}

/// "2 of 8", with the words of the window.
pub(super) fn count_line(ui: &PanelWindow, n: usize, m: usize) -> String {
    let words = ui.global::<KilnData>().get_words();
    words.row_data(word::COUNT).map_or_else(String::new, |w| w.replace("{n}", &n.to_string()).replace("{m}", &m.to_string()))
}

/// The mirror's face and hat, with the motion of a piece that was just put on.
fn mirror(data: &KilnData, s: &State, scale: f32) {
    let t = s.put_on.map(|(at, hat)| (at.elapsed().as_secs_f64(), hat));
    let (sx, sy) = t.filter(|(_, hat)| !hat).and_then(|(t, _)| maths::squash(t)).unwrap_or((1.0, 1.0));
    let (dy, alpha) = t.filter(|(_, hat)| *hat).and_then(|(t, _)| maths::hat_drop(t)).unwrap_or((0.0, 1.0));
    data.set_mirror_sx(sx);
    data.set_mirror_sy(sy);
    data.set_mirror_hat_dy(dy);
    data.set_mirror_hat_alpha(alpha);
    data.set_mirror_face(face(s, Eyes::Open, 148.0, 70.0, scale));
}

fn frame_of(f: Frame) -> KilnFrame {
    KilnFrame {
        door: f.door,
        fire: f.fire,
        spill: f.spill,
        spill_w: f.spill_w,
        px: f.px,
        py: f.py,
        sx: f.sx,
        sy: f.sy,
        glaze: f.glaze,
        spark: f.spark,
        top: f.top,
        bottom: f.bottom,
        hop: f.hop,
        slot: f.slot,
        ring: f.ring,
    }
}

fn phase(s: &State, snap: &focus::Snap) -> Phase {
    rules::phase(&s.table, s.grow.sessions, s.reward.piece.is_some(), snap.end_at.is_some(), snap.streak)
}

/// The moving picture: the frame of the scene, or the rest of the phase with its fire.
fn frame_now(s: &State, snap: &focus::Snap) -> Frame {
    let phase = phase(s, snap);
    if s.reward.going {
        return rules::scene(s.t());
    }
    // The fire grows with the round: a calm glow and no flicker that never stops.
    let heat = match phase {
        Phase::Fire => 0.75 + 0.25 * snap.end_at.map_or(0.0, |end| focus::rules::progress(end, snap.len_min, focus::now_ms())),
        Phase::Idle => 0.7,
        _ => 0.5,
    };
    let mut f = rules::rest(!matches!(phase, Phase::Fire), heat);
    if s.glowing {
        f.fire = rules::glow(s.t(), heat);
    }
    // After a scene the piece has left the kiln.
    if phase == Phase::Reward {
        (f.px, f.py) = (151.0, 106.0);
    }
    f
}

/// Her face with what she wears.
fn face(s: &State, eyes: Eyes, w: f32, h: f32, scale: f32) -> Image {
    let g = &s.grow;
    let look = art::Face {
        blush: g.tint.as_deref() == Some("blush"),
        glaze: match g.glaze.as_deref() {
            Some("celadon") => 1,
            Some("honey") => 2,
            _ => 0,
        },
        wink: g.mood.as_deref() == Some("wink"),
        starry: g.mood.as_deref() == Some("starry"),
        eyes,
    };
    art::face(look, w, h, scale, &THEMES[s.theme.min(THEMES.len() - 1)])
}

fn eyes(s: &State, snap: &focus::Snap) -> Eyes {
    if s.reward.going {
        return rules::scene_eyes(s.t());
    }
    match phase(s, snap) {
        Phase::Reward => Eyes::Happy,
        Phase::Fire => Eyes::Focused,
        Phase::Quiet => Eyes::Sleepy,
        Phase::Idle | Phase::All => Eyes::Open,
    }
}

/// One frame of a running scene: only what moves.
pub(super) fn frame(ui: &PanelWindow, s: &State) {
    let snap = focus::snapshot();
    let data = ui.global::<KilnData>();
    data.set_frame(frame_of(frame_now(s, &snap)));
    data.set_face(face(s, eyes(s, &snap), 151.0, 72.0, ui.window().scale_factor()));
    if s.view == MIRROR {
        mirror(&data, s, ui.window().scale_factor());
    }
}

pub(super) fn all(ui: &PanelWindow, s: &State) {
    let data = ui.global::<KilnData>();
    let w = Words { list: data.get_words().iter().map(|t: SharedString| t.into()).collect(), lang: Backend::words(s.lang) };
    if w.list.is_empty() {
        return;
    }
    let scale = ui.window().scale_factor();
    let pic = |name: &str, width: f32, height: f32| art::picture(name, width, height, scale);
    let snap = focus::snapshot();
    let phase = phase(s, &snap);
    let n = s.grow.sessions;
    let (earned, total) = (rules::earned(&s.table, n), s.table.len());
    let name_of = |id: &str| NAMES.iter().position(|x| *x == id).map_or_else(|| id.to_owned(), |i| w.get(word::NAMES + i).to_owned());
    let kind_of = |kind: &str| KINDS.iter().position(|x| *x == kind).map_or("", |i| w.get(word::KINDS + i));
    let fires = |at: u32| w.count(word::FIRES, at.saturating_sub(n));

    data.set_view(s.view);
    data.set_phase(phase as i32);
    data.set_going(s.reward.going);
    data.set_unsaved(s.unsaved);
    data.set_frame(frame_of(frame_now(s, &snap)));

    let pieces: Vec<KilnPiece> = s
        .table
        .iter()
        .map(|p| {
            let owned = p.at <= n;
            let worn = owned && s.grow.wears(p);
            let fresh = owned && s.fresh.contains(&p.id);
            let name = name_of(&p.id);
            let state = w.get(if worn { word::WORN } else { word::OWNED });
            let label = if owned { format!("{name}, {}, {state}", kind_of(&p.kind)) } else { format!("{name}, {}. {}", kind_of(&p.kind), fires(p.at)) };
            let sub = match (owned, fresh) {
                (false, _) => w.filled(word::SESSION, &[("n", p.at)]),
                (true, true) => w.get(word::NEW).to_owned(),
                (true, false) => state.to_owned(),
            };
            let art_name = if owned { format!("p_{}", p.id) } else { format!("p_{}_raw", p.id) };
            KilnPiece {
                name: name.into(),
                label: label.into(),
                sub: sub.into(),
                at: p.at.to_string().into(),
                owned,
                worn,
                fresh,
                art: pic(&art_name, 60.0, 60.0),
                rack: pic(&art_name, 50.0, 50.0),
                mini: pic(&art_name, 32.0, 32.0),
            }
        })
        .collect();
    let pips = rules::pips(&s.table, n);
    MODELS.with_borrow(|(piece_model, pip_model)| {
        put(piece_model, pieces);
        put(pip_model, pips.map_or_else(Vec::new, |(done, of)| (0..of).map(|i| i < done).collect()));
    });
    data.set_pips_label(pips.map_or_else(String::new, |(done, of)| w.filled(word::PIPS_ARIA, &[("f", done), ("n", of)])).into());

    let count = [("n", earned as u32), ("m", total as u32)];
    data.set_chip_text(w.filled(word::COUNT, &count).into());
    data.set_chip_label(w.filled(word::COUNT_ARIA, &count).into());
    data.set_streak_text(if snap.streak > 0 { w.count(word::DAYS, snap.streak) } else { String::new() }.into());
    data.set_streak_label(w.count(word::STREAK, snap.streak).into());

    let reward = s.reward.piece.as_deref().and_then(|id| s.table.iter().position(|p| p.id == id));
    let next = rules::next(&s.table, n);
    let (head, line) = match phase {
        Phase::Reward => (w.get(word::BREAK).to_owned(), w.count(word::STARS, snap.stars)),
        Phase::All => (w.filled(word::ALL, &[("n", total as u32)]), w.get(word::WARM).to_owned()),
        Phase::Quiet => (w.get(word::QUIET).to_owned(), w.count(word::QUIET_SUB, earned as u32)),
        Phase::Idle | Phase::Fire => (String::new(), String::new()),
    };
    data.set_head(head.into());
    data.set_line(line.into());
    data.set_key_text(
        match phase {
            Phase::Fire => w.get(word::STOP).to_owned(),
            Phase::Reward => w.get(word::TRYON).to_owned(),
            _ => w.get(word::START).replace("{n}", &focus::length(snap.len_min).to_string()),
        }
        .into(),
    );
    let now = focus::now_ms();
    data.set_led(snap.end_at.map_or_else(String::new, |end| focus::rules::clock(end - now)).into());
    data.set_progress(snap.end_at.map_or(0.0, |end| focus::rules::progress(end, snap.len_min, now)));
    data.set_new_slot(reward.map_or(-1, |i| i as i32));

    let hearth = |raw: bool, id: Option<&str>| id.map_or_else(Image::default, |id| pic(&if raw { format!("p_{id}_raw") } else { format!("p_{id}") }, 78.0, 78.0));
    let shown = s.reward.piece.as_deref().or_else(|| next.map(|p| p.id.as_str()));
    data.set_hearth_raw(hearth(true, shown));
    data.set_hearth_glazed(hearth(false, s.reward.piece.as_deref()));
    data.set_new_raw(s.reward.piece.as_deref().map_or_else(Image::default, |id| pic(&format!("p_{id}_raw"), 50.0, 50.0)));
    data.set_next_art(next.map_or_else(Image::default, |p| pic(&format!("p_{}_raw", p.id), 32.0, 32.0)));

    // The bar of Pieces, or under a reward the new piece.
    let selected = usize::try_from(s.sel).ok().and_then(|i| s.table.get(i));
    let (mut bar_title, mut bar_text) = match selected {
        Some(p) => (name_of(&p.id), format!("{}. {}", kind_of(&p.kind), if p.at <= n { w.filled(word::FIRED, &[("n", p.at)]) } else { fires(p.at) })),
        None => (w.count(word::WELCOME, earned as u32), String::new()),
    };
    if s.view == KILN
        && let Some(p) = reward.map(|i| &s.table[i])
    {
        (bar_title, bar_text) = (format!("{}: {}", w.get(word::NEWPIECE), name_of(&p.id)), String::new());
    }
    data.set_bar_title(bar_title.into());
    data.set_bar_text(bar_text.into());
    data.set_sel(s.sel);
    data.set_can_try(selected.is_some_and(|p| p.at <= n));

    let picked = s.pick.and_then(|i| s.table.get(i)).filter(|p| p.at > n);
    data.set_pick(picked.and(s.pick).map_or(-1, |i| i as i32));
    data.set_hint_title(picked.map_or_else(String::new, |p| name_of(&p.id)).into());
    data.set_hint_text(picked.map_or_else(|| w.get(word::HINT).to_owned(), |p| fires(p.at)).into());

    let hat = |width: f32, height: f32| s.grow.hat.as_deref().map_or_else(Image::default, |id| pic(&format!("hat_{id}"), width, height));
    data.set_face(face(s, eyes(s, &snap), 151.0, 72.0, scale));
    data.set_hat(hat(47.0, 36.6));
    if s.view == MIRROR {
        mirror(&data, s, scale);
        data.set_mirror_hat(hat(46.0, 36.0));
        data.set_mirror_art(pic("mirror", 188.0, 214.0));
    }
    data.set_body_art(pic("kiln_body", 190.0, 168.0));
    data.set_fire_art(pic("kiln_fire", 190.0, 168.0));
    data.set_front_art(pic("kiln_front", 190.0, 168.0));
    data.set_door_art(pic("kiln_door", 98.0, 117.0));
    data.set_spill_art(pic("spill", 306.0, 190.0));
    data.set_shadow_art(pic("shadow", 160.0, 18.0));
    data.set_spark_art(pic("spark", 10.0, 10.0));
    data.set_plank_art(pic(if next.is_none() { "plank_gold" } else { "plank" }, 438.0, 22.0));
    data.set_ledge_art(pic("ledge", 98.0, 11.0));
}
