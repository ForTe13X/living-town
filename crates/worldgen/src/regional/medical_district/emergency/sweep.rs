//! Conservative on-site maneuver for the 4.8 m by 2.1 m model envelope.
use std::{collections::BTreeSet, f64::consts::FRAC_PI_2};

pub(super) fn cells(road_edge: i32, bay: i32) -> BTreeSet<(i32, i32)> {
    const TURN_RADIUS: f64 = 3.75;
    const INBOUND_X: f64 = -1.4;
    const HALF_LENGTH: f64 = 2.40;
    const HALF_WIDTH: f64 = 1.05;
    // Each 1.406-degree turn interval moves any body point by less than
    // 0.079 m from its nearest sample. Include an independent 0.08 m pad.
    const PAD: f64 = 0.08;
    let mut covered = BTreeSet::new();
    let mut pose = |x: f64, y: f64, sine: f64, cosine: f64| {
        let hx = HALF_LENGTH * sine + HALF_WIDTH * cosine + PAD + 0.5;
        let hy = HALF_LENGTH * cosine + HALF_WIDTH * sine + PAD + 0.5;
        for col in (x - hx).ceil() as i32..=(x + hx).floor() as i32 {
            for row in (y - hy).ceil() as i32..=(y + hy).floor() as i32 {
                covered.insert((col, row));
            }
        }
    };
    let start_y = f64::from(bay) - TURN_RADIUS;
    let end_x = INBOUND_X + TURN_RADIUS;
    for i in 0..=((start_y - f64::from(road_edge)) * 10.).ceil() as i32 {
        pose(
            INBOUND_X,
            (f64::from(road_edge) + f64::from(i) * 0.10).min(start_y),
            0.,
            1.,
        );
    }
    for i in 0..=64 {
        let angle = FRAC_PI_2 * f64::from(i) / 64.;
        let (sine, cosine) = angle.sin_cos();
        pose(
            INBOUND_X + TURN_RADIUS * (1. - cosine),
            start_y + TURN_RADIUS * sine,
            sine,
            cosine,
        );
    }
    for i in 0..=((7. - end_x) * 10.).ceil() as i32 {
        pose(
            (end_x + f64::from(i) * 0.10).min(7.),
            f64::from(bay),
            1.,
            0.,
        );
    }
    covered
}
