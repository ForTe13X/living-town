use super::*;
use crate::{
    CameraMode, Options, begin_stair, build_ordinary_expedition, ground, ground_rel, room_camera,
    town_visit,
};
use std::collections::BTreeSet;

/// Check the interval the view ray actually spends in the floor slab.
/// The cap at the top of the visible section must also close the shaft.
fn traverse(exp: &mut Expedition, ascending: bool) -> (StairFlight, Vec<Vec3>) {
    assert!(begin_stair(exp, ascending));
    let flight = crossing(exp).expect("enclosed flight");
    assert_eq!(level(exp), flight.upper.level);
    let plan = exp
        .world
        .active_storeys()
        .expect("occupied building and live camera");
    let upper = plan.floor(flight.upper.level).expect("upper landing");
    let section: Vec<_> = decks(&exp.world, upper, |_, _| false).collect();
    assert_eq!(section[0].floor.level, flight.lower.level);
    for p in flight.treads {
        assert!(!section[0].ceiling(p));
        assert!(section.last().expect("top deck").ceiling(p));
    }
    assert!(section[0].ceiling(flight.upper.point));
    let below = section[0];
    let lamps = crate::assembly_view::interior_light::landings::through(
        &exp.world,
        below,
        |_, _| false,
        false,
    );
    let connected = below.floor.room_region(flight.lower.point, |_| true);
    assert!(
        lamps
            .iter()
            .any(|(_, p, _)| p.level == flight.lower.level && connected.contains(&p.point)),
        "{flight:?} missing landing light"
    );
    assert!(lamps.iter().all(|(_, p, _)| below.ceiling(p.point)));
    assert_eq!(
        lamps
            .iter()
            .map(|(_, p, _)| *p)
            .collect::<BTreeSet<_>>()
            .len(),
        lamps.len()
    );
    for (_, at, lamp) in &lamps {
        if connected.contains(&at.point)
            && exp.world.active_building_plan().is_some_and(|b| {
                b.domestic_rooms(at.level)
                    .iter()
                    .any(|r| connected.contains(&r.anchor))
            })
        {
            assert_eq!(lamp.radius, 0.30);
        }
    }
    let origin = exp.render_origin;
    let start = exp.stair_motion.as_ref().unwrap().start - ground(origin);
    // The visible actor may still have most of a tile to walk. Pay
    // only the time left after that step into the stair clock.
    for hz in [15, 60, 144] {
        let dt = 1. / hz as f32;
        let speed = 1.45;
        let mut previous = start - Vec3::Z * 0.89;
        let mut elapsed = 0.;
        while elapsed < 0.89 / speed {
            let at = advance(exp, dt, Some((previous, speed))).unwrap();
            elapsed += dt;
            let motion = exp.stair_motion.as_ref().unwrap();
            if elapsed < 0.89 / speed {
                assert_eq!(motion.progress, 0.);
                assert!((at.distance(previous) - speed * dt).abs() < 0.0001);
            } else {
                assert!(
                    (motion.progress * motion.seconds() - (elapsed - 0.89 / speed)).abs() < 0.0001
                );
            }
            previous = at;
        }
        exp.stair_motion.as_mut().unwrap().progress = 0.;
    }
    let m = exp.stair_motion.as_ref().expect("flight started");
    let path = m.flight.as_ref().expect("installed boards");
    path.check_support(ascending);
    assert!(matches!(path.layout, Layout::Straight(stair, _) if stair == flight));
    let slab = m.start.y.max(m.end.y) - crate::assembly_view::FINISHED_FLOOR;
    let in_opening = |p: Vec3| {
        flight.treads.iter().any(|&tile| {
            let delta = p - ground_rel(tile, origin);
            delta.x.abs() < 0.5001 && delta.z.abs() < 0.5001
        })
    };
    let mut eyes = Vec::new();
    for frame in 0..=48 {
        let motion = exp.stair_motion.as_mut().expect("flight in progress");
        motion.progress = frame as f32 / 48.;
        let feet = motion.relative_to(ground(origin));
        let pose =
            room_camera::crossing(exp, flight, feet).expect("occupied building and live camera");
        let eye = pose.translation;
        assert!(eye.is_finite() && pose.rotation.is_finite());
        assert!((feet + Vec3::Y * 1.4 - eye).dot(*pose.forward()) > 0.);
        for target in [feet + Vec3::Y * 1.15, feet + Vec3::Y * 1.78] {
            for y in [slab - 0.14, slab + 0.01] {
                let t = (y - eye.y) / (target.y - eye.y);
                if (0.0..=1.0).contains(&t) {
                    let point = eye.lerp(target, t);
                    assert!(
                        in_opening(point),
                        "{frame} {target:?} {eye:?} {point:?} {flight:?} {origin:?}"
                    );
                }
            }
        }
        eyes.push(eye);
    }
    exp.archviz_yaw_deg = Some(40.);
    assert!(room_camera::crossing(exp, flight, Vec3::ZERO).is_none());
    exp.archviz_yaw_deg = None;
    exp.camera_mode = CameraMode::Orthographic;
    assert_eq!(crossing(exp), None);
    exp.camera_mode = CameraMode::ArchVizPerspective;
    let motion = exp.stair_motion.as_mut().expect("arrival");
    motion.progress = 0.97;
    let duration = motion.seconds();
    let end = motion.end - ground(origin);
    let penultimate = advance(exp, duration * 0.015, None).expect("last tread");
    assert_eq!(crossing(exp), Some(flight));
    assert!(penultimate.distance(end) > 0.);
    let landing = advance(exp, duration * 0.1, None).expect("landing");
    assert!(landing.distance(end) < 0.001);
    assert!(exp.stair_motion.is_none() && crossing(exp).is_none());
    assert_eq!(advance(exp, duration, None), None);
    assert_eq!(level(exp), exp.world.player_level());
    (flight, eyes)
}

#[test]
fn ordinary_walks_frame_both_directions_of_the_installed_stair() {
    let mut forms = BTreeSet::new();
    let mut levels = BTreeSet::new();
    let mut orientations = BTreeSet::new();
    for seed in [573114, 42, 99173] {
        let args = format!(
            "--region --visit grid-bed --camera-mode archviz --seed {seed} --hour 18 --weather clear"
        );
        let options =
            Options::parse_args(args.split_whitespace().map(str::to_owned)).expect("visit options");
        let mut exp = build_ordinary_expedition(&options).expect("walkable neighbourhood");
        let ids: Vec<_> = exp
            .world
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(|m| m.agent))
            .collect();
        let mut trips = 0;
        let mut sites = BTreeSet::new();
        for id in ids {
            let w = &mut exp.world;
            if w.set_active_protagonist(id).is_err() {
                continue;
            }
            let Some(plan) = w.active_storeys() else {
                continue;
            };
            if sites.contains(&plan.id) {
                continue;
            }
            let Some((start, ascending)) = plan
                .stairs
                .iter()
                .filter(|s| enclosed(w, plan, s))
                .flat_map(|s| [(s.lower, true), (s.upper, false)])
                .find(|(p, _)| {
                    p.level == w.player_level() && w.local_actor_path(id, p.point).is_some()
                })
            else {
                continue;
            };
            sites.insert(plan.id);
            forms.insert(format!(
                "{:?}",
                w.active_building_kind().expect("occupied building")
            ));
            exp.render_origin = w.player();
            let mut next = Some((start, ascending));
            while let Some((landing, up)) = next {
                town_visit::follow_to(&mut exp.world, landing);
                let (out, there) = traverse(&mut exp, up);
                let (back, home) = traverse(&mut exp, !up);
                assert_eq!(out, back);
                assert!(
                    there
                        .iter()
                        .zip(home.iter().rev())
                        .all(|(a, b)| a.distance(*b) < 0.05)
                );
                assert_eq!(exp.world.agent_position(id), landing);
                trips += 1;
                levels.insert(out.upper.level);
                orientations.insert((
                    out.upper.point.x - out.lower.point.x,
                    out.upper.point.y - out.lower.point.y,
                ));
                // Walk the return landing to each subsequent run. Stop
                // where the same actor's access or the enclosure ends.
                if up {
                    assert!(exp.world.use_stairs(true));
                }
                let w = &exp.world;
                let plan = w.active_storeys().expect("returned to landing");
                next = plan
                    .stairs
                    .iter()
                    .find(|s| {
                        s.lower.level == out.upper.level
                            && s.upper.level > out.upper.level
                            && enclosed(w, plan, s)
                            && w.local_actor_path(id, s.lower.point).is_some()
                    })
                    .map(|s| (s.lower, true));
            }
            if sites.len() == 6 {
                break;
            }
        }
        eprintln!(
            "{seed}: {} sites {trips} round trips {forms:?} {levels:?} {orientations:?}",
            sites.len()
        );
        assert!(!sites.is_empty());
    }
    assert!(forms.len() > 1 && levels.len() > 1 && orientations.len() > 1);
}
