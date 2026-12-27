use super::*;
use crate::PCG_V3_REGION_GENERATOR_VERSION as V3;

fn horizontal() -> Span {
    Span {
        edge: (1, 1),
        tier: RoadTier::Collector,
        has_cycle_lane: true,
        start: [-25., 11.5],
        tangent: [1., 0.],
        length: 95.,
        chainage: 12.25,
        open_start: false,
    }
}

fn patch(
    origin: [f64; 2],
    spans: Vec<Span>,
    crossings: Vec<CrosswalkZone2D>,
    reservations: &[Reservation],
) -> StreetSurface {
    let mut p = StreetSurface {
        origin,
        spans,
        crossings,
        ..Default::default()
    };
    p.sample_profiles(reservations);
    p
}

fn area(face: &[PavingVertex]) -> f64 {
    let start = face[0];
    face[1..]
        .windows(2)
        .map(|p| {
            let (a, b) = (p[0], p[1]);
            f64::from(a.z - start.z) * f64::from(b.x - start.x)
                - f64::from(a.x - start.x) * f64::from(b.z - start.z)
        })
        .sum::<f64>()
        * 0.5
}

#[test]
fn parallel_bands_are_watertight_and_road_wins_at_an_intersection() {
    let h = horizontal();
    let v = Span {
        edge: (1, 2),
        tangent: [0., 1.],
        start: [11.5, -10.],
        ..h
    };
    for (spans, expected) in [
        (vec![h], 12.5 * 24.),
        (vec![h, v], 12.5 * 48. - 12.5 * 12.5),
    ] {
        let surface = patch([0.; 2], spans, vec![], &[]);
        let mut coverage = 0.;
        let mut samples = vec![0u8; 96 * 96];
        surface.visit_paving(|kind, face| {
            if kind == PavingKind::Edge {
                return;
            }
            coverage += area(face);
            let min_x = face.iter().map(|v| v.x).fold(f32::INFINITY, f32::min);
            let min_z = face.iter().map(|v| v.z).fold(f32::INFINITY, f32::min);
            for i in 0..=2 {
                for j in 0..=2 {
                    let ix = ((min_x + 0.5) * 4.).floor() as usize + i;
                    let iz = ((min_z + 0.5) * 4.).floor() as usize + j;
                    if ix >= 96 || iz >= 96 {
                        continue;
                    }
                    let x = ix as f32 * 0.25 - 0.409;
                    let z = iz as f32 * 0.25 - 0.361;
                    if face
                        .iter()
                        .zip(face.iter().cycle().skip(1))
                        .all(|(a, b)| (b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x) <= 0.)
                    {
                        samples[ix + iz * 96] += 1;
                    }
                }
            }
        });
        // Interpolating the inside corner of two capsules rounds four
        // sub-metre corners. Coverage must still be single-valued.
        assert!(
            (coverage - expected).abs() < 0.55,
            "{coverage} vs {expected}"
        );
        for (i, n) in samples.into_iter().enumerate() {
            let x = (i % 96) as f32 * 0.25 - 0.409;
            let z = (i / 96) as f32 * 0.25 - 0.361;
            assert_eq!(
                n,
                u8::from(surface.contact_local(x, z).is_some()),
                "{x},{z}"
            );
        }
        assert_eq!(
            surface.contact_local(11.5, 11.5).unwrap().kind,
            PavingKind::Asphalt
        );
    }
}

#[test]
fn crossing_ramps_and_reserved_facades_follow_the_contact_surface() {
    let cw = CrosswalkZone2D {
        id: 1,
        edge_id: 1,
        center: [11.5, 11.5],
        across_dir: [0., 1.],
        along_dir: [1., 0.],
        half_width_across_m: 4.2,
        half_depth_along_m: 1.25,
        road_tier: RoadTier::Collector,
    };
    let reserved = Reservation::new(OrientedBox {
        center: [2., 16.5],
        half_extents: [1.7, 2.],
        angle_rad: 0.55,
    });
    let s = patch([0.; 2], vec![horizontal()], vec![cw], &[reserved]);
    assert!(s.contact_local(2., 16.5).is_none());
    assert!(s.contact_local(2., 11.5).is_some());
    let mut last = ROAD_Y;
    for i in 0..=30 {
        let now = s
            .contact_local(11.5, 16. + i as f32 * 0.05)
            .unwrap()
            .height_m;
        assert!(
            now >= last - 1e-5 && now <= last + 0.005,
            "{i} {now} vs {last}"
        );
        last = now;
    }
    assert!(last > 0.09);
    assert!(s.contact_local(11.5, 16.15).unwrap().height_m < 0.03);
    assert_eq!(s.contact_local(19., 16.3).unwrap().height_m, WALK_Y);
    let mut cross = 0.;
    s.visit_markings(true, |kind, face| {
        if kind == PavingKind::Crossing {
            cross += area(face);
        }
        for v in face {
            assert!(reserved.clearance(v.x as f64, v.z as f64) > -0.36);
        }
    });
    assert!(
        (cross - 7. * 0.46 * 2.5).abs() < 1e-3,
        "crossing coverage {cross}"
    );
}

#[test]
fn phase_and_height_continue_across_a_chunk_line() {
    let a = patch([0.; 2], vec![horizontal()], vec![], &[]);
    let b = patch([24., 0.], vec![horizontal()], vec![], &[]);
    let seam = |s: &StreetSurface, x: f32| {
        let mut samples = std::collections::BTreeSet::new();
        s.visit_markings(true, |kind, face| {
            for v in face {
                if (v.x - x).abs() < 1e-5 {
                    samples.insert((
                        kind as u8,
                        (v.z * 10000.).round() as i64,
                        (v.height_m * 10000.).round() as i64,
                    ));
                }
            }
        });
        samples
    };
    let left = seam(&a, HIGH);
    assert!(!left.is_empty());
    assert_eq!(left, seam(&b, -HALF));
}

#[test]
fn generated_street_contacts_and_paint_agree_at_signed_chunk_seams() {
    for seed in [42, 573114, 99173] {
        let world = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let focus = world.non_grid_start_point().chunk();
        let (mut faces, mut seams, mut painted, mut curb) = (0, 0, 0, 0);
        let started = std::time::Instant::now();
        for dz in -3..=3 {
            for dx in -3..=3 {
                let cc = ChunkCoord::new(focus.x + dx, focus.y + dz);
                let surface = world.street_surface(cc, None);
                assert!(Arc::ptr_eq(&surface, &world.street_surface(cc, None)));
                let mut paved = 0.;
                let mut inspect = |kind: PavingKind, face: &[PavingVertex]| {
                    assert!(face.len() >= 3);
                    for v in face {
                        assert!((-HALF..=HIGH).contains(&v.x) && (-HALF..=HIGH).contains(&v.z));
                        assert!(v.height_m.is_finite());
                    }
                    if kind == PavingKind::Edge {
                        return;
                    }
                    let size = area(face);
                    assert!(size > 0. && size < 0.12501, "bad area {size} in {cc:?}");
                    if size < 1e-5 {
                        return;
                    }
                    let mean = |f: fn(&PavingVertex) -> f32| {
                        face.iter().map(f).sum::<f32>() / face.len() as f32
                    };
                    let (x, z) = (mean(|v| v.x), mean(|v| v.z));
                    let contact = surface
                        .contact_local(x, z)
                        .unwrap_or_else(|| panic!("{seed} hole under {kind:?} in {cc:?} {x},{z}"));
                    let height = mean(|v| v.height_m);
                    match kind {
                        PavingKind::BikeLane
                        | PavingKind::CenterLine
                        | PavingKind::Crossing
                        | PavingKind::SlabJoint => {
                            assert!((height - contact.height_m).abs() < 0.0061);
                            if kind != PavingKind::SlabJoint {
                                assert!(matches!(
                                    contact.kind,
                                    PavingKind::Asphalt | PavingKind::Gutter
                                ));
                            }
                            painted += 1;
                        }
                        _ => {
                            assert_eq!(kind, contact.kind, "{seed} {cc:?} {x} {z}");
                            assert!((height - contact.height_m).abs() < 0.0001);
                            paved += size;
                            faces += 1;
                            curb += usize::from(kind == PavingKind::Curb);
                        }
                    }
                };
                surface.visit_paving(&mut inspect);
                surface.visit_markings(true, &mut inspect);
                assert!(paved <= f64::from(CHUNK_SIZE * CHUNK_SIZE) + 0.01);
                for (i, j) in [(1, 0), (0, 1)] {
                    let other = world.street_surface(ChunkCoord::new(cc.x + i, cc.y + j), None);
                    for n in 0..=192 {
                        let t = n as f32 / 8. - HALF;
                        let (a, b) = if i == 1 {
                            (
                                surface.contact_local(HIGH, t),
                                other.contact_local(-HALF, t),
                            )
                        } else {
                            (
                                surface.contact_local(t, HIGH),
                                other.contact_local(t, -HALF),
                            )
                        };
                        assert_eq!(
                            a.map(|p| p.kind),
                            b.map(|p| p.kind),
                            "{seed} {cc:?} {i},{j} t={t}"
                        );
                        if let (Some(a), Some(b)) = (a, b) {
                            assert!(
                                (a.height_m - b.height_m).abs() < 1e-4,
                                "{seed} {cc:?} {i},{j} t={t} {a:?} {b:?}"
                            );
                            seams += 1;
                        }
                    }
                }
            }
        }
        eprintln!(
            "seed {seed}, 49 street chunks, {faces} faces, {curb} curb, {painted} painted, {seams} paved seam samples, {:?}",
            started.elapsed()
        );
        assert!(seams > 100 && faces > 100 && curb > 0 && painted > 0);
    }
}
