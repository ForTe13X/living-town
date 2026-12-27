use super::*;
use crate::PCG_V3_REGION_GENERATOR_VERSION as V3;
use std::collections::BTreeSet;

fn world(seed: u64) -> RegionalWorld {
    RegionalWorld::load_or_build_cached(seed, V3).unwrap()
}

#[test]
fn split_crossing_or_reversed_survey_cannot_introduce_a_vertical_joint() {
    let region = world(42);
    let atlas = region.atlas();
    let mut compared = 0;
    for c in [
        ChunkCoord::new(-4, -5),
        ChunkCoord::new(-1, 0),
        ChunkCoord::new(4, 3),
    ] {
        let o = c.origin();
        let start = at(o);
        let end = [start[0] + 24., start[1] + 24.];
        let cut = [start[0] + 9., start[1] + 9.];
        let whole = Axis::new(start, end, 4.);
        let narrow = Axis::new([cut[0] - 1., cut[1] + 1.], [cut[0] + 1., cut[1] - 1.], 1.);
        let group = Arc::new(Group::default());
        let plan = |v: Vec<_>| Formation {
            axes: v.into(),
            group: Arc::clone(&group),
        };
        let a = plan(vec![whole]);
        let b = plan(vec![
            narrow,
            Axis::new(end, cut, 4.),
            Axis::new(cut, start, 4.),
            narrow,
        ]);
        for i in 0..24 {
            let p = Point::new(o.x + i, o.y + i);
            let h = atlas.base_height_cm(p);
            let first = a.sample(atlas, p, h);
            let split = b.sample(atlas, p, h);
            assert_eq!(first.height_cm, split.height_cm);
            assert_eq!(first.place(h + 500, Some(h + 500)), (first.height_cm, None));
            assert_eq!(split.place(h - 800, Some(h - 800)), (first.height_cm, None));
            if !atlas.is_open_water(p) {
                compared += 1;
                assert_eq!(split.height_cm, group.sample(atlas, p));
            }
        }
        let distant = plan(Vec::new());
        assert_eq!(
            distant.sample(atlas, o, 118).place(301, Some(301)),
            (301, Some(301))
        );
    }
    assert!(compared > 24);
}

#[test]
fn signed_groups_reproduce_border_controls_and_preserve_navigation_water() {
    let mut features = crate::regional::WorldFeatures::for_version(V3);
    features.megaprojects = true;
    let region = RegionalWorld::load_or_build_cached_features(573114, V3, features).unwrap();
    let atlas = region.atlas();
    let mut wet = 0;
    for i in -2..=2 {
        let at = ChunkCoord::new(i * SIDE, -i * SIDE);
        let centre = Group::build(at, atlas);
        let left = Group::build(ChunkCoord::new(at.x - 1, at.y), atlas);
        let up = Group::build(ChunkCoord::new(at.x, at.y - 1), atlas);
        for k in 0..N {
            for j in 0..3 {
                assert_eq!(centre[k][j], left[k][SIDE as usize + j]);
                assert_eq!(centre[j][k], up[SIDE as usize + j][k]);
            }
        }
    }
    for x in -3 * CHUNK_SIZE..=3 * CHUNK_SIZE {
        let basis = basis(x);
        assert!(basis.into_iter().all(|v| v >= 0));
        assert_eq!(
            basis.into_iter().sum::<i64>(),
            6 * i64::from(CHUNK_SIZE).pow(3)
        );
    }
    for bridge in region
        .megaprojects()
        .iter()
        .filter(|p| p.cable_deck().is_some())
    {
        let anchor = bridge.anchor;
        let axis = Axis::new(at(bridge.portals[0].point), at(bridge.portals[1].point), 6.);
        let bed = Formation {
            axes: vec![axis].into(),
            group: Arc::new(Group::default()),
        };
        for dz in -5..=5 {
            for dx in -5..=5 {
                let p = Point::new(anchor.x + dx, anchor.y + dz);
                if !atlas.is_open_water(p) {
                    continue;
                }
                let natural = atlas.base_height_cm(p);
                let sample = bed.sample(atlas, p, natural);
                assert_eq!(
                    sample.place(natural + 700, Some(natural + 700)),
                    (natural, None)
                );
                assert_eq!(region.height_cm(p), natural);
                wet += 1;
            }
        }
    }
    assert!(wet > 10, "missing water under bridges");
}

#[test]
fn actual_streets_and_bank_links_follow_the_grade_on_both_sides_of_chunk_seams() {
    for seed in [42, 573114, 99173] {
        let w = world(seed);
        let mut seen = BTreeSet::new();
        let mut seams = BTreeSet::new();
        let mut peak = 0;
        let mut natural = 0;
        let driving_height = |p: Point| {
            if !w.atlas().is_open_water(p) {
                return w.height_cm(p);
            }
            let x = f64::from(p.x);
            let z = f64::from(p.y);
            let patch = w.ground_patch(p.chunk(), None);
            let contact = patch
                .bridge(x, z)
                .unwrap_or_else(|| panic!("{seed} survey runs into water at {p:?}"));
            let y = patch.surface_y(x, z, 0.);
            assert!(
                (y - contact.height_m).abs() < 0.001,
                "{seed} bed pierces deck at {p:?}"
            );
            (y * 100.).round() as i32
        };
        let mut visit = |points: &[Xz]| {
            for pair in points.windows(2).step_by(2) {
                let [x, z] = pair[0];
                let [ex, ez] = pair[1];
                for t in [0., 0.5, 1.] {
                    let p = Point::new(
                        (x + (ex - x) * t).round() as i32,
                        (z + (ez - z) * t).round() as i32,
                    );
                    if !seen.insert(p) {
                        continue;
                    }
                    let h = driving_height(p);
                    let raw = w.atlas().base_height_cm(p);
                    for (dx, dz) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                        let q = Point::new(p.x + dx, p.y + dz);
                        let step = (driving_height(q) - h).abs();
                        let wet = w.atlas().is_open_water(p) || w.atlas().is_open_water(q);
                        if wet {
                            let grade =
                                |r: Point| w.road_survey_y(f64::from(r.x), f64::from(r.y)).unwrap();
                            assert!((grade(p) - grade(q)).abs() <= 0.101);
                        }
                        peak = peak.max(step);
                        natural = natural.max((w.atlas().base_height_cm(q) - raw).abs());
                        assert!(
                            step <= if wet { 15 } else { 10 },
                            "{seed} {p:?} to {q:?} is a {step} cm step"
                        );
                        if p.chunk() != q.chunk()
                            && seams.len() < 10
                            && seams.insert((p.chunk(), q.chunk()))
                        {
                            let a = w.terrain_surface(p.chunk()).unwrap();
                            let b = w.terrain_surface(q.chunk()).unwrap();
                            let left = p.chunk().origin();
                            let right = q.chunk().origin();
                            for k in 0..=2 * CHUNK_SIZE {
                                let u = k as f32 * 0.5;
                                let v = CHUNK_SIZE as f32;
                                let (ax, az, bx, bz) = match (dx, dz) {
                                    (1, 0) => (v, u, 0., u),
                                    (-1, 0) => (0., u, v, u),
                                    (0, 1) => (u, v, u, 0.),
                                    _ => (u, 0., u, v),
                                };
                                let diff = (a.elevation_m(ax, az) - b.elevation_m(bx, bz)).abs();
                                assert!(
                                    diff < 0.0001,
                                    "{left:?} {right:?} seam {k} differs by {diff} m"
                                );
                            }
                        }
                    }
                }
            }
        };
        for town in w.non_grid_towns().iter().take(6) {
            for edge in town.edges.iter().step_by((town.edges.len() / 16).max(1)) {
                visit(&edge.points);
            }
        }
        for g in w.town_gateways().iter().step_by(23) {
            visit(&g.points);
        }
        eprintln!(
            "{seed} {} survey points, {} signed seams, worst raw {natural} cm, fitted {peak} cm",
            seen.len(),
            seams.len()
        );
        assert!(seen.len() > 250 && seams.len() >= 6 && natural > 18);
    }
}
