use super::*;

#[test]
fn carrying_shows_the_direction_of_the_answer_through_the_dip() {
    let start = carry_path(1.06, true);
    let bottom = carry_path(1.44, true);
    let lift = carry_path(1.68, true);
    assert!(lift.0 - start.0 > 0.07 && bottom.1 < -0.01 && lift.1 > 0.01);
    assert!(carry_path(2.06, false).0 < carry_path(1.29, false).0 - 0.04);
    for accepted in [true, false] {
        let mut previous = carry_path(0., accepted);
        for f in 1..=66 {
            let point = carry_path(f as f32 / 24., accepted);
            let distance = (point.0 - previous.0).hypot(point.1 - previous.1);
            // At most a fingertip of movement relative to the actors per frame.
            assert!(distance < 0.015 && (point.2 - previous.2).abs() < 0.024);
            if accepted {
                assert!(point.0 >= previous.0)
            } else {
                assert!(point.0 <= previous.0)
            }
            previous = point;
        }
    }
}

#[test]
fn service_glance_tracks_the_counter_and_ignores_people_space_or_a_different_floor() {
    use worldgen::furnishing::affordance::{FurnAffordanceSDF, FurnKind};
    let at = |k, x, y, z| FurnAffordanceSDF::for_kind(k, [x, y, z], 0);
    let mut fixtures = vec![
        at(FurnKind::Desk, 0., 0., -1.),
        at(FurnKind::Counter, 0., 3., 1.),
        at(FurnKind::Chair, 0., 0., 1.),
    ];
    let eye = Vec3::Y * 1.59;
    assert_eq!(service_glance(eye, Quat::IDENTITY, &fixtures, 2.), None);
    fixtures.push(at(FurnKind::Counter, 1., 0., 0.));
    let facing = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let a = service_glance(eye, facing, &fixtures, 1.).expect("glance at the counter");
    let b = service_glance(eye, facing, &fixtures, 2.).expect("return to the counter");
    assert!(a.x < 0. && b.x > 0. && a.y < -0.25 && a.y == b.y);
    assert_eq!(service_glance(eye, facing, &fixtures, 5.), Some(Vec2::ZERO));
}

#[test]
fn clasp_is_staggered_meets_without_crossing_and_leaves_no_residual_pose() {
    for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        let pair = Pair::from_roots(
            (Entity::PLACEHOLDER, Vec3::ZERO),
            (Entity::PLACEHOLDER, axis),
        )
        .expect("two standing marks within reach");
        for (long, scale) in [(true, 0.95), (false, 0.96), (true, 1.06), (false, 1.02)] {
            let hands = [
                Support::new(false, true, 1.).expect("visitor grip"),
                Support::new(true, long, scale).expect("responder grip"),
            ];
            let pose = |t| {
                clasp_goals(pair, t, [1.7, 1.53], hands, long, scale)
                    .expect("a willing pair has reachable goals")
            };
            let first = pose(0.42);
            assert!(first[0].strength > 0.35 && first[1].strength == 0.);
            let mut last = pose(0.);
            for frame in 0..=70 {
                let t = frame as f32 / 24.;
                let next = pose(t);
                for (a, b) in last.iter().zip(&next) {
                    assert!(b.palm.is_normalized());
                    assert!(a.wrist.distance(b.wrist) < 0.037);
                }
                // Check clearance *before* full IK takes control. The partner
                // has to stay back until the wrist is above the open hand.
                if (0.76..2.41).contains(&t) {
                    let d = next[1].wrist - next[0].wrist;
                    assert!(d.dot(axis) > 0.293 || next[1].strength > 0.88);
                    if d.dot(axis) < 0.24 && next[1].strength < 0.9999 {
                        assert!(d.dot(-(next[0].palm * Vec3::X)) > 0.086);
                    }
                }
                if (1.23..1.94).contains(&t) {
                    let [a, b] = &next;
                    assert_eq!([a.strength, b.strength], [1., 1.]);
                    let toward_b = -(a.palm * Vec3::X);
                    let toward_a = b.palm * Vec3::X;
                    assert!(toward_b.dot(toward_a) < -0.999);
                    let d = b.wrist - a.wrist;
                    assert!((0.042..=0.055).contains(&d.dot(toward_b)));
                    assert!((0.202..0.237).contains(&d.dot(axis)));
                }
                last = next;
            }
            for a in last {
                assert_eq!(a.strength, 0.);
            }
        }
    }
}

#[test]
fn shorter_partner_moves_the_meeting_point_without_stretching_either_arm() {
    let arm = |x, y| ArmSpan {
        base: Quat::IDENTITY,
        shoulder: Vec3::new(x, y, 0.),
        upper: 0.31,
        lower: 0.27,
    };
    let arms = [arm(0., 1.56), arm(1., 1.36)];
    let seats = [Vec3::new(0.36, 1.04, 0.), Vec3::new(0.69, 1.04, 0.)];
    let shift = common_shift(arms, seats);
    assert!(shift.y > 0.04);
    for (arm, wrist) in arms.into_iter().zip(seats) {
        assert!(arm.shoulder.distance(wrist + shift) < arm.upper + arm.lower - 0.016);
    }
    assert_eq!(
        common_shift(arms, seats.map(|p| p + 0.17 * Vec3::Y)),
        Vec3::ZERO
    );
}

#[test]
fn bounce_is_stable_in_axial_and_side_light() {
    for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        let side = axis.cross(Vec3::Y);
        for dir in [axis, -axis, side, -side] {
            let w = window_key(side, Some(dir));
            assert!(w.is_normalized() && w.dot(side).abs() > 0.65 && w.dot(dir) > 0.);
        }
        assert_eq!(window_key(side, None), -side);
    }
}

#[test]
fn sleeve_roll_is_shared_and_the_hand_still_hits_its_goal() {
    for sign in [-1., 1.] {
        let y = Vec3::new(-0.28, -0.84, sign * 0.46).normalize();
        let fore = Vec3::new(0.34, -0.27, sign * 0.9).normalize();
        let palm = palm_basis(-Vec3::Y * sign, Vec3::new(-0.12, 0.12, sign))
            .expect("palm faces the contact plane");
        let (u, l) = arm_frames(y, fore, palm).expect("unambiguous forearm roll");
        assert!((u * Vec3::Y).distance(y) < 0.0001);
        assert!((l * Vec3::Y).distance(fore) < 0.0001);
        let moved = Quat::from_rotation_arc(y, fore) * (u * Vec3::X);
        assert!(moved.dot(l * Vec3::X) > 0.4);
        let wrist = l.inverse() * palm;
        assert!((l * wrist).angle_between(palm) < 0.002);
    }
    assert!(arm_frames(Vec3::X, Vec3::X, Quat::IDENTITY).is_none());
}

#[test]
fn giver_leads_the_offer_and_the_reply_changes_the_weight_shift() {
    for accepts in [false, true] {
        for receiving in [false, true] {
            assert_eq!(torso_cue(0., receiving, accepts), Vec3::ZERO);
            assert_eq!(torso_cue(3.45, receiving, accepts), Vec3::ZERO);
            let mut last = Vec3::ZERO;
            for n in 0..86 {
                let next = torso_cue(n as f32 / 24., receiving, accepts);
                assert!(next.length() < 0.16 && next.distance(last) < 0.022);
                last = next;
            }
        }
    }
    assert!(torso_cue(0.53, false, true).x > 0.02);
    assert_eq!(torso_cue(0.53, true, true), Vec3::ZERO);
    assert!(torso_cue(1.36, true, true).x > 0.07);
    assert!(torso_cue(1.36, true, false).x < -0.06);
}

#[test]
fn handoff_ik_preserves_both_lengths_inside_and_outside_reach() {
    let start = Vec3::new(-0.21, 1.45, -0.08);
    for turn in 0..4 {
        let rotation = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
        for dist in [0.015, 0.23, 0.42, 0.55, 1.30] {
            let end = start + rotation * Vec3::new(0.03, -0.135, dist);
            let (elbow, wrist) = elbow_pose(
                start,
                end,
                rotation * Vec3::new(-0.70, -1.0, 0.0),
                0.252,
                0.264,
            )
            .expect("both arm lengths are valid");
            assert!((start.distance(elbow) - 0.252).abs() < 0.0001);
            assert!((wrist.distance(elbow) - 0.264).abs() < 0.0001);
            if end.distance(start) < 0.51 {
                assert!(end.distance(wrist) < 0.0001);
            }
        }
    }
    assert!(elbow_pose(start, start, Vec3::X, 0.25, 0.25).is_none());
    assert!(elbow_pose(start, Vec3::NAN, Vec3::X, 0.25, 0.25).is_none());
}

#[test]
fn left_and_right_hands_meet_palm_up_without_mirroring_the_skeleton() {
    for dir in [Vec3::X, Vec3::Z, Vec3::NEG_Z, Vec3::NEG_X] {
        for sign in [-1.0, 1.0] {
            let rot = palm_basis(Vec3::Y * sign, dir).expect("independent palm axes");
            assert!(rot.is_normalized());
            assert!((rot * Vec3::Y).dot(dir) > 0.999);
            assert!((rot * Vec3::X * sign).y > 0.999);
        }
    }
}
