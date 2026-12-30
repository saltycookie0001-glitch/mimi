use super::*;

#[test]
fn eyes_move_up_to_4_by_3() {
    assert_eq!(look(0.0, 0.0), (0.0, 0.0));
    assert_eq!(look(1000.0, 0.0), (4.0, 0.0));
    assert_eq!(look(0.0, 1000.0), (0.0, 3.0));
    assert_eq!(look(-110.0, 0.0), (-2.0, 0.0));
}

#[test]
fn the_gaze_eases_to_the_target_and_keeps_its_speed_on_a_turn() {
    let mut f = Follow::default();
    f.aim((4.0, 2.0), 1.0);
    let early = f.at(1.02).0;
    assert!(early > 0.0 && early < 1.0, "eases in: {early}");
    assert!(f.at(1.2).0 > 3.8 && f.moving(1.2));
    let (place, speed) = (f.at(1.05), f.velocity(1.05));
    f.aim((0.0, 0.0), 1.05);
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
    assert!(near(f.at(1.05), place) && near(f.velocity(1.05), speed));
    assert_eq!(f.at(1.5), (0.0, 0.0));
    assert!(!f.moving(1.5));
}

#[test]
fn a_blink_comes_every_2500_to_5500_ms_and_shuts_and_opens_the_lid() {
    let mut b = Blink::new(0.0, 7);
    for _ in 0..200 {
        let at = b.next;
        assert_eq!(b.tick(at, false), 0.0);
        assert!((b.tick(at + BLINK.0 / 2.0, false) - 0.5).abs() < 1e-6);
        assert_eq!(b.tick(at + BLINK.0 + 0.01, false), 1.0);
        assert!(b.running(at + 0.17) && !b.running(at + BLINK_SECS + 0.001));
        assert_eq!(b.tick(at + BLINK_SECS + 0.001, false), 0.0);
        assert!((2.5..5.5).contains(&(b.next - at)));
    }
}

#[test]
fn a_blink_that_fell_due_during_sleep_is_dropped() {
    let mut b = Blink::new(0.0, 7);
    assert_eq!(b.tick(100.0, false), 0.0);
    assert!(b.next > 102.0 && !b.running(100.0));
}

#[test]
fn no_blink_while_asleep() {
    let mut b = Blink::new(0.0, 7);
    let at = b.next;
    assert_eq!(b.tick(at + 0.04, true), 0.0);
    assert!(b.next > at);
}

#[test]
fn squish_goes_through_its_keyframes() {
    assert_eq!(squish(-0.1), (1.0, 1.0));
    assert_eq!(squish(SQUISH_SECS), (1.0, 1.0));
    assert!((ease_out(0.0)).abs() < 1e-6 && (ease_out(1.0) - 1.0).abs() < 1e-6);
    assert!(ease_out(0.5) > 0.6, "ease-out is ahead of linear");
    // Time at which the eased progress reaches the first keyframe (1/3).
    let t = (0..5200).map(|i| f64::from(i) * 1e-4).find(|t| ease_out(t / SQUISH_SECS) >= 1.0 / 3.0).unwrap();
    let (sx, sy) = squish(t);
    assert!((sx - 1.08).abs() < 0.002 && (sy - 0.86).abs() < 0.002);
}

#[test]
fn only_the_bottom_corners_are_round() {
    let span = |y| row_span(y, 132, 40, 20);
    assert_eq!(span(0), Some((0, 132)));
    assert_eq!(span(19), Some((0, 132)));
    let (l, r) = span(39).unwrap();
    assert!(l > 10 && r == 132 - l);
    assert_eq!(span(40), None);
    assert_eq!(span(-1), None);
}

#[test]
fn shadow_rings_fade_outwards_from_the_full_alpha() {
    let rings = shadow_rings(0.28, 6.0);
    assert_eq!(rings.len(), 12);
    assert!(rings.windows(2).all(|p| p[0].0 + 1.0 == p[1].0 && p[0].1 > p[1].1));
    assert!(rings[0].1 > 0.27 && rings[11].1 < 0.01);
}

#[test]
fn moves_below_an_eighth_px_need_no_frame() {
    assert_eq!(quantise((1.1, -1.1)), (1.0, -1.0));
    assert_eq!(quantise((1.13, 0.12)), (1.25, 0.0));
}

#[test]
fn the_piece_motions_start_and_end_in_place() {
    assert_eq!(squash(0.0), Some((1.0, 1.0)));
    assert!(squash(0.15).is_some_and(|(w, h)| w > 1.0 && h < 1.0));
    assert_eq!(squash(0.5), None);
    assert_eq!(hat_drop(0.0), Some((-1.7, 0.0)));
    assert!(hat_drop(0.68 * PUT_ON_SECS).is_some_and(|(dy, a)| (dy - 0.14).abs() < 1e-3 && a == 1.0));
    assert!(hat_drop(PUT_ON_SECS - 1e-4).is_some_and(|(dy, a)| dy.abs() < 0.01 && a == 1.0));
    assert_eq!(hat_drop(PUT_ON_SECS), None);
    assert_eq!(hat_off(0.0), Some((0.0, 1.0)));
    assert!(hat_off(HAT_OFF_SECS * 0.99).is_some_and(|(dy, a)| dy < -0.3 && a < 0.05));
}
