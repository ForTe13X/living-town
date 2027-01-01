//! Check the rendered skeleton against the triangles used by play.
use super::*;

#[test]
fn compact_sleep_keeps_the_whole_pose_in_one_cell_with_a_planted_boot() {
    use crate::explorer_figure::footing;

    for height in [0.89, 1., 1.13] {
        for d in 0..8 {
            let yaw = d as f32 * std::f32::consts::FRAC_PI_4;
            let q = Quat::from_rotation_y(yaw);
            for tick in 0..=120 {
                let phase = tick as f32 / 120.;
                let mut pose = PlayerCc0Pose {
                    root_yaw: yaw,
                    chest_breath: (phase * 17.).sin() * 0.025,
                    ..default()
                };
                compact(&mut pose, phase, height);
                assert!(!pose.is_supine);
                let at = |p: Vec3| pose.root_offset + q * p * height;
                let inside = |p: Vec3| {
                    assert!(
                        p.x.abs().max(p.z.abs()) < 0.48 && p.y >= -0.001,
                        "{d} {height} {tick} outside {p:?}"
                    );
                };
                let head = at(head_point(&pose, CROWN));
                inside(head);
                if tick == 120 {
                    assert!(pose.is_seated && head.y < 1.02 * height, "{head:?}");
                }
                let mut planted = false;
                for right in [false, true] {
                    let ([hip, knee, ankle], axes) = leg_chain(&pose, right);
                    inside(at(hip));
                    inside(at(knee));
                    let hand = pose.root_offset + (pad(&pose, right) - pose.root_offset) * height;
                    inside(hand);
                    if tick == 120 {
                        let gap = (hand - at(knee)).dot(Vec3::Y) / height;
                        assert!((0.035..0.15).contains(&gap), "hand above knee {gap}");
                    }
                    for p in footing::sole(at(ankle), q * axes, right, height) {
                        inside(p);
                        planted |= p.y.abs() < 0.001;
                    }
                }
                assert!(planted, "airborne {height} {tick}");
            }
        }
    }
}

#[test]
fn the_pillow_and_moving_quilt_support_every_stature_through_a_rest() {
    for roll in [false, true] {
        check_recline(roll);
    }
}

fn check_recline(roll: bool) {
    use crate::{assembly_view::BedMotion, explorer_figure::footing};
    use worldgen::Point;
    let mut lowest = f32::INFINITY;
    let mut closest = f32::INFINITY;
    let mut miss = None;
    let mut skull = f32::INFINITY;
    let ceiling = BedMotion::cabinet_clearance();
    let mut overhead = f32::INFINITY;
    for (x, y) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        let front = Vec3::new(x as f32, 0., y as f32);
        for height in [0.89, 0.90, 1., 1.13] {
            for tick in 0..=120 {
                let progress = tick as f32 / 120.;
                let bed = BedMotion::sample(Point::new(x, y), progress, roll);
                let mut pose = PlayerCc0Pose {
                    root_yaw: bed.contact.yaw,
                    chest_breath: (progress * 16. + front.z).sin() * 0.025,
                    ..default()
                };
                recline(&mut pose, bed, height);
                let q = Quat::from_rotation_y(pose.root_yaw);
                let center = front + pose.root_offset;
                for right in [false, true] {
                    hand_clearance(&pose, right, bed, height);
                    let ([_, _, ankle], axes) = leg_chain(&pose, right);
                    let ankle = center + q * ankle * height;
                    for p in footing::sole(ankle, q * axes, right, height) {
                        lowest = lowest.min(p.y);
                        if let Some(quilt) = bed.mesh_top(p - front) {
                            let clearance = p.y - quilt;
                            if clearance < closest {
                                closest = clearance;
                                miss = Some((x, y, height, tick, p, quilt));
                            }
                        }
                        assert!(p.is_finite());
                    }
                }
                let mut gap = f32::INFINITY;
                for sample in OCCIPUT {
                    let p = center + q * head_point(&pose, sample) * height;
                    if let Some(y) = bed.mesh_top(p - front) {
                        gap = gap.min(p.y - y);
                    }
                }
                skull = skull.min(gap);
                assert!(gap >= 0., "skull {height} {tick} {gap:.6}");
                let crown = center + q * head_point(&pose, Vec3::Y * 0.14751) * height;
                assert!(
                    crown.dot(front) > 1. + bed.rear_limit(),
                    "headboard {height} {tick} {crown:?}"
                );
                // A bay can face along either transverse wall. Use a
                // conservative full-cell envelope above the headboard.
                for p in [crown, center + q * head_point(&pose, Vec3::ZERO) * height] {
                    if p.dot(front) < 0.60 {
                        overhead = overhead.min(ceiling - p.y);
                    }
                }
                if tick == 120 {
                    assert!((0.0..0.003).contains(&gap), "pillow {height} {gap:.6}");
                    let face = center + q * head_point(&pose, Vec3::ZERO) * height;
                    let head_depth = (face - front).dot(front);
                    assert!(
                        (head_depth - bed.pillow().0.z).abs() < 0.09,
                        "head {face:?}"
                    );
                    let pillow = bed.mesh_top(face - front).expect("head over the pillow");
                    if x == 1 {
                        eprintln!(
                            "stature {height} head {face:?} pillow {pillow:.5} joint above {:.5}",
                            face.y - pillow
                        );
                    }
                    assert!(pose.is_supine);
                }
            }
        }
    }
    eprintln!(
        "roll {roll} rest sole {lowest:.5}, quilt {closest:.5}, pillow {skull:.6}, overhead {overhead:.5} {miss:?}"
    );
    assert!(overhead >= 0.01);
    assert!(lowest > -0.001);
    assert!((-0.001..0.002).contains(&closest));
}

// Inspect the propagated elbow, wrist and index in the same coordinates
// as the frame. A target at knee height need not mean a clear forearm.
fn hand_clearance(
    pose: &PlayerCc0Pose,
    right: bool,
    bed: crate::assembly_view::BedMotion,
    height: f32,
) {
    let i = usize::from(right);
    let sign = if right { -1. } else { 1. };
    let q = Quat::from_rotation_y(pose.root_yaw);
    let (base, axes) = chest(pose);
    let upper = pose.upper_arm_dir[i];
    let (_, _, fore) = skin::aim_arm(right, pose.clavicle_lift[i], upper, pose.forearm_dir[i]);
    let elbow = base + axes * (raised_shoulder(sign, pose.clavicle_lift[i]) + upper * UPPER);
    let wrist = elbow + axes * fore * Vec3::Y * FORE;
    let finger = q.inverse() * (pad(pose, right) - pose.root_offset);
    let ([hip, knee, ankle], _) = leg_chain(pose, right);
    for (p, radius) in [
        (elbow, 0.09),
        (elbow.midpoint(wrist), 0.09),
        (wrist, 0.09),
        (finger, 0.03),
    ] {
        let world = pose.root_offset + q * p * height;
        assert!(
            world.y - bed.mesh_top(world).unwrap_or(0.) > 0.03,
            "hand in frame at {} {world:?}",
            bed.phase
        );
        for (a, b) in [(hip, knee), (knee, ankle)] {
            let axis = b - a;
            let t = ((p - a).dot(axis) / axis.length_squared()).clamp(0., 1.);
            assert!(
                p.distance(a + axis * t) > radius,
                "forearm through leg at {} {p:?}",
                bed.phase
            );
        }
    }
}

#[test]
fn fixed_beds_clear_turning_shoes_and_support_head_and_heels() {
    use crate::{assembly_view::BedMotion, explorer_figure::footing};
    let mut count = 0;
    for (case, sample) in BedMotion::installed_samples().enumerate() {
        count += 1;
        for (height, angle) in [
            (0.89, 1.55),
            (1., -1.55),
            (1.13, std::f32::consts::PI),
            (1.13, -0.7),
        ] {
            const N: usize = 120;
            let mut previous: Option<[Vec3; 2]> = None;
            let mut steps = 0;
            for tick in 0..=N {
                let phase = tick as f32 / N as f32;
                let mut bed = sample;
                bed.phase = phase;
                let mut pose = PlayerCc0Pose {
                    root_yaw: bed.contact.yaw + angle,
                    chest_breath: (phase * 16.).sin() * 0.025,
                    ..default()
                };
                recline(&mut pose, bed, height);
                let q = Quat::from_rotation_y(pose.root_yaw);
                let at = |p: Vec3| pose.root_offset + q * p * height;
                let gap = |p: Vec3| bed.mesh_top(p).map_or(f32::INFINITY, |y| p.y - y);
                let mut feet = [Vec3::ZERO; 2];
                for right in [false, true] {
                    let ([_, knee, ankle], axes) = leg_chain(&pose, right);
                    feet[usize::from(right)] = at(ankle);
                    hand_clearance(&pose, right, bed, height);
                    assert!(gap(at(knee)) > 0.06, "knee {case} {height} {tick}");
                    let mut heel = f32::INFINITY;
                    for p in footing::sole(at(ankle), q * axes, right, height) {
                        assert!(
                            p.is_finite() && p.y >= -0.001,
                            "floor {case} {height} {tick} {p:?}"
                        );
                        heel = heel.min(gap(p));
                    }
                    assert!(heel >= -0.001, "foot {case} {height} {tick} {heel}");
                    if tick == N {
                        assert!(heel < 0.003, "unsupported foot {case} {height} {heel}");
                    }
                }
                if let Some(last) = previous {
                    let distance = [0, 1].map(|i| feet[i].distance(last[i]));
                    assert!(
                        distance[0].max(distance[1]) < 0.18,
                        "foot jump {case} {height} {tick} {distance:?}"
                    );
                    if pose.lock_feet {
                        steps += 1;
                        assert!(
                            distance[0].min(distance[1]) < 0.002,
                            "skating {case} {height} {tick} {distance:?}"
                        );
                    }
                }
                previous = Some(feet);
                let skull = OCCIPUT
                    .into_iter()
                    .map(|sample| gap(at(head_point(&pose, sample))))
                    .fold(f32::INFINITY, f32::min);
                assert!(skull >= 0., "head {case} {height} {tick} {skull}");
                if tick == N {
                    assert!(skull < 0.003, "unsupported head {case} {height} {skull}");
                }
            }
            assert!(steps > 5, "no walking approach");
        }
    }
    assert!(count >= 3 * 8);
}

#[test]
fn a_carriage_turn_plants_a_heel_before_sitting_and_lets_the_hand_follow_the_knee() {
    use crate::{assembly_view::BedMotion, explorer_figure::footing};
    let mut bed = BedMotion::sample(worldgen::Point::new(0, 1), 0., false);
    let heel = footing::Rocker::contact_marks()[0];
    let hz = 120.;
    for height in [0.89, 0.90, 1., 1.13] {
        for angle in [-3.1, -1.5, 0., 2.6] {
            let mut soles = [Vec3::ZERO; 2];
            let mut fingertips = [Vec3::ZERO; 2];
            let mut speed = [Vec3::ZERO; 2];
            for frame in 0..=(bed.seconds() * hz) as usize {
                bed.phase = frame as f32 / (bed.seconds() * hz);
                let mut pose = PlayerCc0Pose {
                    root_yaw: bed.contact.yaw + angle,
                    ..default()
                };
                recline(&mut pose, bed, height);
                let q = Quat::from_rotation_y(pose.root_yaw);
                let mut slide = f32::INFINITY;
                for i in 0..2 {
                    let right = i == 1;
                    let ([_, _, ankle], axes) = leg_chain(&pose, right);
                    let at = pose.root_offset + q * (ankle + axes * heel) * height;
                    if at.y.abs() < 0.025 && soles[i].y.abs() < 0.025 {
                        slide = slide.min((soles[i] - at).xz().length() * hz);
                    }
                    soles[i] = at;
                    let hand = pose.root_offset + (pad(&pose, right) - pose.root_offset) * height;
                    let v = (hand - fingertips[i]) * hz;
                    if frame > 1 {
                        let accel = v.distance(speed[i]) * hz;
                        assert!(accel < 70., "{height} {angle} {frame} hand {i} {accel}");
                    }
                    fingertips[i] = hand;
                    speed[i] = v;
                }
                if frame > 0 && bed.transfer().sit < 0.10 {
                    assert!(slide < 0.09, "{height} {angle} {frame} heel {slide}");
                    assert_eq!(bed.runner().unwrap().0, 0.);
                }
            }
        }
    }
}

#[test]
fn turning_on_a_spread_clears_the_border_and_fasteners() {
    use crate::{assembly_view::BedMotion, explorer_figure::footing};
    for i in -9..=9 {
        let angle = std::f32::consts::PI * i as f32 / 9.;
        for height in [0.89, 1., 1.08, 1.13] {
            for tick in 0..=36 {
                let bed = BedMotion::sample(worldgen::Point::new(0, 1), tick as f32 / 120., true);
                let mut pose = PlayerCc0Pose {
                    root_yaw: bed.contact.yaw + angle,
                    ..default()
                };
                recline(&mut pose, bed, height);
                let q = Quat::from_rotation_y(pose.root_yaw);
                for right in [false, true] {
                    let ([_, _, ankle], axes) = leg_chain(&pose, right);
                    let p = pose.root_offset + q * ankle * height;
                    let mut closest = f32::INFINITY;
                    for v in footing::sole(p, q * axes, right, height) {
                        if let Some(top) = bed.mesh_top(v) {
                            closest = closest.min(v.y - top);
                        }
                    }
                    assert!(closest >= -0.001, "{angle} {height} {tick} gap {closest}");
                    if tick <= 20 {
                        assert!(
                            closest < 0.001,
                            "{angle} {height} {tick} off the quilt {closest}"
                        );
                    }
                }
            }
        }
    }
}
