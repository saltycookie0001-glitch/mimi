//! The Kiln: the pure rules of mimi-1.2 (grow-util.ts, kiln.ts) and the frames of the reward scene
//! (kiln-reward.css). No window and no core call here.

use serde_json::Value;

/// The one piece table: the core reads the same file (grow.rs).
const TABLE: &str = include_str!("../../../core/assets/grow-pieces.json");

/// How long the reward scene and the short glow of a session without a piece run.
pub const SCENE_MS: f32 = 3000.0;
pub const GLOW_MS: f32 = 1200.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub id: String,
    pub kind: String,
    pub at: u32,
}

pub fn table() -> Vec<Piece> {
    let rows: Value = serde_json::from_str(TABLE).unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    rows.as_array().map_or(&[][..], Vec::as_slice).iter().map(|r| Piece { id: text(&r["id"]), kind: text(&r["kind"]), at: r["at"].as_u64().unwrap_or(0) as u32 }).collect()
}

/// What the core says about the Kiln (grow.rs Status).
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Grow {
    pub sessions: u32,
    pub welcome: bool,
    pub hat: Option<String>,
    pub glaze: Option<String>,
    pub tint: Option<String>,
    pub mood: Option<String>,
    pub seen: Vec<String>,
}

impl Grow {
    pub fn read(v: &Value) -> Option<Self> {
        let sessions = v["sessions"].as_u64()?;
        let worn = |kind: &str| v["worn"][kind].as_str().map(str::to_owned);
        let seen = v["seen"].as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(|s| s.as_str().map(str::to_owned)).collect();
        Some(Self { sessions: sessions as u32, welcome: v["welcome"] == true, hat: worn("hat"), glaze: worn("glaze"), tint: worn("tint"), mood: worn("mood"), seen })
    }

    pub fn wears(&self, p: &Piece) -> bool {
        let slot = match p.kind.as_str() {
            "hat" => &self.hat,
            "glaze" => &self.glaze,
            "tint" => &self.tint,
            _ => &self.mood,
        };
        slot.as_deref() == Some(p.id.as_str())
    }
}

pub fn earned(table: &[Piece], sessions: u32) -> usize {
    table.iter().filter(|p| p.at <= sessions).count()
}

pub fn next(table: &[Piece], sessions: u32) -> Option<&Piece> {
    table.iter().find(|p| p.at > sessions)
}

/// The pips between two pieces: (done, total); None when everything is earned.
pub fn pips(table: &[Piece], sessions: u32) -> Option<(u32, u32)> {
    let nx = next(table, sessions)?;
    let previous = table.iter().filter(|p| p.at <= sessions).map(|p| p.at).max().unwrap_or(0);
    Some((sessions - previous, nx.at - previous))
}

/// Earned pieces whose reward scene was not shown yet, oldest first. The scene plays for the last one.
pub fn unseen<'a>(table: &'a [Piece], g: &Grow) -> Vec<&'a Piece> {
    table.iter().filter(|p| p.at <= g.sessions && !g.seen.contains(&p.id)).collect()
}

/// What the first view shows when no reward scene does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Idle = 0,
    Fire = 1,
    Reward = 2,
    Quiet = 3,
    All = 4,
}

pub fn phase(table: &[Piece], sessions: u32, reward: bool, running: bool, streak: u32) -> Phase {
    if reward {
        Phase::Reward
    } else if running {
        Phase::Fire
    } else if next(table, sessions).is_none() {
        Phase::All
    } else if streak == 0 && sessions > 0 {
        Phase::Quiet
    } else {
        Phase::Idle
    }
}

/// The value at t of a line through (time, value) points, each part eased in and out.
fn keys(t: f32, points: &[(f32, f32)]) -> f32 {
    let mut before = points[0];
    for &(at, value) in points {
        if t <= at {
            let k = if at > before.0 { ((t - before.0) / (at - before.0)).clamp(0.0, 1.0) } else { 1.0 };
            return before.1 + (value - before.1) * k * k * (3.0 - 2.0 * k);
        }
        before = (at, value);
    }
    before.1
}

/// Everything that moves in the Kiln scene. Lengths are logical px, the rest 0 to 1 or a factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Width of the door: 1 shut, 0.12 open.
    pub door: f32,
    /// Strength of the fire in the window.
    pub fire: f32,
    pub spill: f32,
    pub spill_w: f32,
    /// The piece that comes out: its way from the hearth and its size.
    pub px: f32,
    pub py: f32,
    pub sx: f32,
    pub sy: f32,
    /// The glaze over the raw clay.
    pub glaze: f32,
    pub spark: f32,
    /// The words above and the key below.
    pub top: f32,
    pub bottom: f32,
    /// How high the face hops, px.
    pub hop: f32,
    /// The new piece in its slot, and the ring around it.
    pub slot: f32,
    pub ring: f32,
}

/// The frame of the reward scene at t = 0..1 (kiln-reward.css); t = 1 is the resting picture.
pub fn scene(t: f32) -> Frame {
    Frame {
        door: keys(t, &[(0.08, 1.0), (0.20, 0.12)]),
        fire: keys(t, &[(0.0, 0.5), (0.14, 1.0), (0.62, 1.0), (0.86, 0.5)]),
        spill: keys(t, &[(0.10, 0.0), (0.22, 1.0), (0.52, 0.8), (0.70, 0.0)]),
        spill_w: keys(t, &[(0.10, 0.5), (0.22, 1.0), (0.52, 1.0), (0.70, 1.1)]),
        px: keys(t, &[(0.46, 0.0), (0.62, 133.0), (0.74, 133.0), (0.90, 151.0)]),
        py: keys(t, &[(0.14, 0.0), (0.30, -30.0), (0.46, -30.0), (0.62, -44.0), (0.68, -50.0), (0.74, -44.0), (0.90, 106.0), (0.93, 101.0), (0.96, 106.0)]),
        sx: keys(t, &[(0.14, 1.0), (0.30, 1.4), (0.74, 1.4), (0.90, 0.9), (0.92, 1.0), (0.96, 0.9)]),
        sy: keys(t, &[(0.14, 1.0), (0.30, 1.4), (0.74, 1.4), (0.90, 0.9), (0.92, 0.78), (0.96, 0.9)]),
        glaze: keys(t, &[(0.32, 0.0), (0.42, 1.0)]),
        spark: keys(t, &[(0.34, 0.0), (0.40, 1.0), (0.50, 0.0)]),
        top: keys(t, &[(0.06, 0.0), (0.16, 1.0)]),
        bottom: keys(t, &[(0.84, 0.0), (0.96, 1.0)]),
        hop: keys(t, &[(0.62, 0.0), (0.71, 7.0), (0.77, 0.0)]),
        slot: if t > 0.90 { 1.0 } else { 0.0 },
        ring: keys(t, &[(0.90, 0.0), (0.93, 1.0), (1.0, 0.0)]),
    }
}

/// The frame without a scene: the door open or shut, the fire as hot as `heat`.
pub fn rest(open: bool, heat: f32) -> Frame {
    Frame {
        door: if open { 0.12 } else { 1.0 },
        fire: heat,
        spill: 0.0,
        spill_w: 1.0,
        px: 0.0,
        py: 0.0,
        sx: 1.0,
        sy: 1.0,
        glaze: 0.0,
        spark: 0.0,
        top: 1.0,
        bottom: 1.0,
        hop: 0.0,
        slot: 1.0,
        ring: 0.0,
    }
}

/// One swell of the fire: a session that fired no piece.
pub fn glow(t: f32, heat: f32) -> f32 {
    heat + (1.0 - heat) * keys(t, &[(0.0, 0.0), (0.4, 1.0), (1.0, 0.0)])
}

/// The eyes of the Mimi that watches the scene, as in kiln.ts: surprised from 450 ms, happy from 1950 ms.
pub fn scene_eyes(t: f32) -> Eyes {
    match t * SCENE_MS {
        ms if ms < 450.0 => Eyes::Open,
        ms if ms < 1950.0 => Eyes::Surprised,
        _ => Eyes::Happy,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Eyes {
    Open,
    Happy,
    Sleepy,
    Surprised,
    Focused,
}

/// A reward scene from its start to the moment its pieces count as seen (kiln.ts: pend, go, cov).
#[derive(Default, Debug, PartialEq)]
pub struct Reward {
    /// The piece on show; None: no scene.
    pub piece: Option<String>,
    /// The pieces that become "seen" at the end of this scene.
    pending: Vec<String>,
    /// It moves now.
    pub going: bool,
}

impl Reward {
    /// `calm` (reduced motion): the last frame at once. Returns what is seen already.
    pub fn start(&mut self, pieces: Vec<String>, calm: bool) -> Vec<String> {
        self.piece = pieces.last().cloned();
        self.pending = pieces;
        self.going = self.piece.is_some() && !calm;
        if self.going { Vec::new() } else { self.end() }
    }

    /// The end of the scene, or Skip: the last frame stays. Returns the pieces to mark as seen, once.
    pub fn end(&mut self) -> Vec<String> {
        self.going = false;
        std::mem::take(&mut self.pending)
    }

    /// Again: the scene once more. Nothing new is seen.
    pub fn again(&mut self, calm: bool) {
        self.going = self.piece.is_some() && !calm;
    }

    /// The panel goes away. A scene that was running counts as seen, as in 1.2.
    pub fn leave(&mut self) -> Vec<String> {
        let ids = self.end();
        self.piece = None;
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(sessions: u32, seen: &[&str]) -> Grow {
        Grow { sessions, seen: seen.iter().map(|s| (*s).to_owned()).collect(), ..Grow::default() }
    }

    #[test]
    fn eight_pieces_with_rising_thresholds() {
        let t = table();
        assert_eq!(t.iter().map(|p| p.at).collect::<Vec<_>>(), [1, 3, 5, 7, 9, 13, 18, 25]);
        assert_eq!((t[0].id.as_str(), t[0].kind.as_str()), ("beret", "hat"));
    }

    #[test]
    fn what_a_counter_earns_the_next_piece_and_the_pips() {
        let t = table();
        assert_eq!([0, 1, 7, 25, 90].map(|n| earned(&t, n)), [0, 1, 4, 8, 8]);
        assert_eq!(next(&t, 3).map(|p| p.id.as_str()), Some("celadon"));
        assert_eq!([0, 4, 8, 25].map(|n| pips(&t, n)), [Some((0, 1)), Some((1, 2)), Some((1, 2)), None]);
    }

    #[test]
    fn the_newest_unseen_piece_plays() {
        let t = table();
        let ids: Vec<&str> = unseen(&t, &at(9, &["beret"])).iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["wink", "celadon", "blush", "teapot"]);
        assert!(unseen(&t, &at(0, &[])).is_empty());
    }

    #[test]
    fn the_phase_of_the_first_view() {
        let t = table();
        assert_eq!(phase(&t, 3, true, true, 1), Phase::Reward);
        assert_eq!(phase(&t, 3, false, true, 1), Phase::Fire);
        assert_eq!(phase(&t, 30, false, false, 1), Phase::All);
        assert_eq!(phase(&t, 3, false, false, 0), Phase::Quiet);
        assert_eq!(phase(&t, 3, false, false, 2), Phase::Idle);
        assert_eq!(phase(&t, 0, false, false, 0), Phase::Idle);
    }

    #[test]
    fn a_status_of_the_core_is_read() {
        let v = serde_json::json!({ "sessions": 9, "welcome": true, "worn": { "hat": "beret", "glaze": null }, "seen": ["beret"] });
        let g = Grow::read(&v).unwrap();
        assert_eq!((g.sessions, g.welcome, g.hat.as_deref(), g.glaze.as_deref()), (9, true, Some("beret"), None));
        assert!(g.wears(&table()[0]));
        assert!(Grow::read(&Value::Null).is_none());
    }

    #[test]
    fn the_scene_starts_shut_and_ends_on_the_resting_picture() {
        let (first, last) = (scene(0.0), scene(1.0));
        assert_eq!((first.door, first.px, first.py, first.glaze, first.bottom, first.slot), (1.0, 0.0, 0.0, 0.0, 0.0, 0.0));
        assert_eq!((last.door, last.px, last.py, last.glaze, last.top, last.bottom, last.slot, last.spill, last.ring), (0.12, 151.0, 106.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0));
        assert_eq!([0.0, 0.3, 0.9].map(scene_eyes), [Eyes::Open, Eyes::Surprised, Eyes::Happy]);
        assert_eq!((glow(0.0, 0.7), glow(0.4, 0.7), glow(1.0, 0.7)), (0.7, 1.0, 0.7));
    }

    #[test]
    fn pieces_are_seen_once_at_the_end_or_at_skip_or_when_the_panel_goes() {
        let ids = || vec!["wink".to_owned(), "celadon".to_owned()];
        let mut r = Reward::default();
        assert!(r.start(ids(), false).is_empty() && r.going);
        assert_eq!(r.piece.as_deref(), Some("celadon"));
        assert_eq!(r.end(), ids());
        r.again(false);
        assert!(r.going && r.end().is_empty(), "Again marks nothing");
        assert_eq!(r.start(ids(), true), ids(), "reduced motion: the last frame at once");
        r.start(ids(), false);
        assert_eq!((r.leave(), r.piece.clone()), (ids(), None));
        assert!(r.start(Vec::new(), false).is_empty() && !r.going);
    }
}
