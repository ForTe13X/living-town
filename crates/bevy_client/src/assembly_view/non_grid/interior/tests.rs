use super::*;
use worldgen::regional::{NonGridFixtureKind::*, town_interior::FixturePlacement};

fn local_mm(frame: Frame, vertex: [f32; 3]) -> [i32; 2] {
    let v = frame.rot.inverse() * (Vec3::from_array(vertex) - frame.origin);
    [(v.x / MM).round() as i32, (v.z / MM).round() as i32]
}

#[test]
fn all_models_fit_their_clearance_envelopes_after_rotation_and_rebase() {
    use NonGridBuildingRole::*;
    let frame = Frame {
        origin: Vec3::new(-53.4, 3.5, 111.2),
        rot: Quat::from_rotation_y(0.853),
    };
    let mut count = 0;
    for kind in [
        Bed,
        Toilet,
        Shower,
        Vanity,
        Stove,
        Fridge,
        DiningSeat,
        Workstation,
        RetailShelf,
        EntertainmentSeat,
        ArcadeCabinet,
        BookshopShelf,
        StageSeat,
    ] {
        for role in [ApartmentBlock, ClinicApothecary] {
            for compact in [false, true] {
                for quarter_turns in 0..4 {
                    let mut size = FixturePlacement::size_mm(kind, role, compact);
                    if quarter_turns % 2 == 1 {
                        size.swap(0, 1);
                    }
                    let min = [-1247, 219];
                    let bounds = FloorRect {
                        min,
                        max: [min[0] + size[0], min[1] + size[1]],
                    };
                    let model = FixturePlacement {
                        kind,
                        point: Point::new(49, -116),
                        bounds,
                        room: 0,
                        quarter_turns,
                        compact,
                    };
                    let mut batch = Batch::default();
                    fixtures::emit(&mut batch, frame, model, role, 42);
                    assert!(batch.has_geometry());
                    for vertex in batch.positions {
                        let p = local_mm(frame, vertex);
                        assert!(
                            bounds.expanded(1).contains(p),
                            "{role:?} {model:?} exceeded its bounds at {p:?}"
                        );
                    }
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 208);
}

#[test]
fn shaft_and_reentrant_room_cuts_do_not_leave_caps_or_double_skins() {
    let shell = FloorRect {
        min: [-5400, -7100],
        max: [5400, 7100],
    };
    let corner = FloorRect {
        min: [-5400, 2700],
        max: [-2300, 7100],
    };
    let core = FloorRect {
        min: [400, 800],
        max: [2300, 3670],
    };
    let parts = plates(shell, [corner, core]);
    let area = |r: FloorRect| r.size()[0] * r.size()[1];
    assert_eq!(
        parts.iter().copied().map(area).sum::<i32>(),
        area(shell) - area(corner) - area(core)
    );
    for (i, p) in parts.iter().enumerate() {
        assert!(shell.encloses(*p) && !p.intersects(core) && !p.intersects(corner));
        assert!(parts[..i].iter().all(|q| !p.intersects(*q)));
    }
}

#[test]
fn generated_storeys_have_unobstructed_portals_and_continuous_stairs_in_both_cameras() {
    let mut flights = [0; 2];
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(
            seed,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let origin = region
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .next()
            .unwrap()
            .approach_world;
        let world = Sandbox::from_region_near_outdoor(region, origin, 32).unwrap();
        let sandbox_world::WorldSource::Region(r) = world.worldgen() else {
            unreachable!()
        };
        let mut types = std::collections::BTreeSet::new();
        let mut apertures = 0;
        for b in r
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.storeys >= 2)
        {
            if types.contains(&b.role()) {
                continue;
            }
            let fx = r.shared_town_interior(b.id).unwrap();
            let Some(core) = fx.floor(0).unwrap().core else {
                continue;
            };
            for level in [0, 1, (b.storeys - 1) as i8] {
                let floor = fx.floor(level).unwrap();
                assert_eq!(floor.core, Some(core));
                let rise = non_grid_storey_height(b);
                let anchor = Point::new(b.door_world.x - 43, b.door_world.y + 31);
                let top = non_grid_floor_y(&world, b, level);
                let frame = Frame {
                    origin: Vec3::new(
                        (b.obb.center[0] - f64::from(anchor.x)) as f32,
                        top,
                        (b.obb.center[1] - f64::from(anchor.y)) as f32,
                    ),
                    rot: Quat::from_rotation_y(-(b.obb.angle_rad as f32)),
                };
                let path = TownFlight::plan(b, fx.stair_tile, core, rise, level);
                let mut prev = path.sample(0.);
                assert!(prev.length() < 0.001);
                let landing = frame.point(planar(b.interior_point_mm(fx.stair_tile)));
                for i in 1..=160 {
                    let q = path.sample(i as f32 / 160.);
                    assert!(q.y >= prev.y - 0.0001 && q.distance(prev) < 0.12);
                    let mm = local_mm(frame, (landing + q).to_array());
                    if (24..136).contains(&i) {
                        assert!(core.bounds.contains(mm), "flight {core:?} point {mm:?}");
                    }
                    assert!(floor.partitions.iter().all(|p| !p.contains(mm)));
                    assert!(floor.fixtures.iter().all(|f| !f.bounds.contains(mm)));
                    prev = q;
                }
                assert!(prev.distance(Vec3::Y * rise) < 0.001);
                for lamp in ceiling_mounts(floor) {
                    let p = local_mm(frame, frame.point(lamp.local).to_array());
                    assert!(floor.room_at(p).is_some() && !core.bounds.contains(p));
                }
                for archviz in [false, true] {
                    let finish = Finish::new(b, level, rise, archviz);
                    let mut walls = Batch::default();
                    partitions(&mut walls, frame, &finish, floor);
                    for opening in &floor.openings {
                        let gap = opening.gap.expanded(-2);
                        for &v in &walls.positions {
                            if v[1] > top + 0.035 && v[1] < top + 2.10 {
                                assert!(!gap.contains(local_mm(frame, v)));
                            }
                        }
                        apertures += 1;
                    }
                    let mut flight = Batch::default();
                    stairs::emit(&mut flight, frame, &finish, core, false, true);
                    for &vertex in &flight.positions {
                        let p = local_mm(frame, vertex);
                        assert!(core.bounds.expanded(1).contains(p), "{core:?} at {p:?}");
                    }
                    if archviz {
                        assert!(
                            flight
                                .positions
                                .iter()
                                .any(|v| (v[1] - (top + rise)).abs() < 0.001)
                        );
                    } else {
                        assert!(flight.positions.iter().all(|v| v[1] <= top + 1.16));
                    }
                    let (batch, n) = build(&world, b, &fx, level, anchor, archviz, false);
                    assert_eq!(n, floor.fixtures.len());
                    assert!(batch.positions.iter().flatten().all(|p| p.is_finite()));
                    assert!(
                        batch
                            .normals
                            .iter()
                            .all(|&v| Vec3::from(v).length_squared() > 0.98)
                    );
                    assert!(
                        batch
                            .indices
                            .iter()
                            .all(|&i| (i as usize) < batch.positions.len())
                    );
                }
            }
            types.insert(b.role());
            flights[usize::from(core.spiral)] += 1;
            if types.len() == 11 {
                break;
            }
        }
        assert!(types.len() >= 8 && apertures >= 18);
        eprintln!(
            "seed {seed}: {} building roles, {apertures} portal checks in the native mesh",
            types.len()
        );
    }
    assert!(flights.iter().all(|&n| n > 0), "{flights:?}");
}
