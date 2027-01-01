//! Compose a person and the fitting they operate in local millimetres.
//! Each floor supplies the geometry of the room, partitions and clear paths.
use bevy::prelude::Vec2;
use worldgen::regional::town_interior::FloorRect;

mod grid;
#[cfg(test)]
pub(crate) use grid::check_contact_view;
pub(crate) use grid::stairs::crossing;
pub(crate) use grid::{RoomAim, finish_aim, follows_town_user, occupied};

type Local = [i32; 2];

/// Valid endpoints do not imply a valid camera move. Sweep the
/// interpolated eye, check the actual actor and keep both shoulders
/// in view when rounding a corner. Cut directly on a blocked blend.
pub(crate) fn blend(
    old: Local,
    eye: Local,
    subject: Local,
    amount: f32,
    clear: impl Fn(Local, Local) -> bool,
) -> Local {
    let between = |a: i32, b: i32| a + ((b - a) as f32 * amount).round() as i32;
    let mid = [between(old[0], eye[0]), between(old[1], eye[1])];
    let arm = |p: Local| Vec2::new((p[0] - subject[0]) as f32, (p[1] - subject[1]) as f32);
    if arm(mid).length() < arm(eye).length().min(1650.)
        || arm(old)
            .normalize_or_zero()
            .dot(arm(eye).normalize_or_zero())
            < 0.18
        || !clear(old, mid)
        || !clear(mid, subject)
    {
        return eye;
    }
    let side = arm(mid).normalize_or_zero().perp() * 225.;
    for sign in [-1., 1.] {
        let edge = [
            subject[0] + (side.x * sign) as i32,
            subject[1] + (side.y * sign) as i32,
        ];
        if !clear(mid, edge) && clear(eye, edge) {
            return eye;
        }
    }
    mid
}

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
pub(crate) enum ContactView {
    Hidden,
    Clear,
    HandSide,
}

pub(crate) fn select(
    subject: Local,
    service: Option<(FloorRect, Local)>,
    previous: Option<Local>,
    pull_in: impl Fn(Local) -> Local,
    clear: impl Fn(Local, Local, Option<FloorRect>) -> bool,
    same_room: impl Fn(Local) -> bool,
    sees_contact: impl Fn(Local) -> ContactView,
) -> (Local, Local) {
    let [x, z] = subject;
    let delta = |q: [i32; 2]| Vec2::new((q[0] - x) as f32, (q[1] - z) as f32);
    let mut best = (
        (0, ContactView::Hidden, f32::NEG_INFINITY),
        subject,
        subject,
    );
    for i in 0..24 {
        let (s, c) = (std::f32::consts::TAU * i as f32 / 24.).sin_cos();
        let eye = pull_in([x + (s * 3700.) as i32, z + (c * 3700.) as i32]);
        let v = delta(eye);
        let distance = v.length();
        if distance < 1. || !clear(eye, subject, None) {
            continue;
        }
        let unit = v / distance;
        let mut score = distance;
        // Two equally good views on opposite sides of the same aisle
        // should not produce a half-turn when the player takes a step.
        if let Some(old) = previous {
            score -= 0.60 * v.distance(delta(old)).min(3600.);
        }
        let mut look_at = subject;
        if let Some((f, approach)) = service {
            let face = f.center();
            // The seat may be behind the centre of the fitting.
            // The open side still faces the approach.
            let front = (delta(approach) - delta(face)).normalize_or_zero();
            let facing = unit.dot(front);
            if facing > 0.0 && clear(eye, face, Some(f)) {
                // Slightly off the line between the operator and the
                // fitting so their shoulders do not cover the action.
                score += 1100. - 1800. * (facing - 0.55).abs();
                let t = (distance * 0.15 / delta(face).length().max(1.)).min(0.42);
                look_at = [
                    x + (t * delta(face).x) as i32,
                    z + (t * delta(face).y) as i32,
                ];
            }
        }
        if same_room(eye) {
            score += 350.;
        }
        // Prefer a clear pair of shoulders over a keyhole view.
        let dx = (unit.y * 240.) as i32;
        let dz = (unit.x * 240.) as i32;
        for edge in [[x + dx, z - dz], [x - dx, z + dz]] {
            if clear(eye, edge, None) {
                score += 260.;
            }
        }
        // A previous viewpoint is attractive until the person walks
        // straight at it. First make space for the body. In a narrow
        // room keep the longest arm, with 10 cm for angle stability.
        // A clear view of the hands needs room for the upper body.
        // Give up a little distance to see past a cabinet end, while
        // still rejecting close-ups in the gap between person and wall.
        let framed = sees_contact(eye);
        let clearance = if framed != ContactView::Hidden && distance >= 1200. {
            15
        } else {
            (distance.min(1500.) / 100.).floor() as i32
        };
        let rank = (clearance, framed, score);
        if rank > best.0 {
            best = (rank, eye, look_at);
        }
    }
    (best.1, best.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_a_fitting_allows_a_turn_before_the_eye_reaches_the_actor() {
        for rotation in 0..4 {
            let turn = |[mut x, mut z]: Local| {
                for _ in 0..rotation {
                    (x, z) = (-z, x);
                }
                [x, z]
            };
            for gap in [220, 580, 900] {
                let near = turn([0, gap]);
                let far = turn([0, -1700]);
                let (eye, _) = select(
                    [0, 0],
                    None,
                    Some(near),
                    |point| if point == turn([0, -3700]) { far } else { near },
                    |_, _, _| true,
                    |p| p == near,
                    |_| ContactView::Hidden,
                );
                assert_eq!(eye, far);
                let (eye, _) = select(
                    [0, 0],
                    None,
                    Some(near),
                    |point| {
                        if point == turn([0, -3700]) {
                            turn([0, -1150])
                        } else {
                            near
                        }
                    },
                    |_, _, _| true,
                    |p| p == near,
                    |_| ContactView::Hidden,
                );
                assert_eq!(eye, turn([0, -1150]));
            }
        }
    }
}
