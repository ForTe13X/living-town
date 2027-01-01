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
    let finishes = kit::Finishes::styled([0.3; 3], [0.6; 3], [0.8; 3], ArchitecturalGenre::ArtDeco);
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
                    let department = (role == ClinicApothecary)
                        .then_some(worldgen::regional::town_interior::TownDepartment::Ward);
                    kit::Fitted::at(frame, model, department, false).emit(&mut batch, &finishes);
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

// Check the actual triangles, including rotated, rebased cores. The rear
// and sides have a lining all the way to the ceiling, the front is open.
fn check_core(
    flight: &Batch,
    frame: Frame,
    core: worldgen::regional::town_interior::StairCore,
    h: f32,
) {
    let mut extent = core.bounds.size();
    if core.quarter_turns % 2 == 1 {
        extent.swap(0, 1);
    }
    let [x, z] = extent.map(|s| s as f32 * MM * 0.5);
    let frame = frame.aligned(core.bounds, core.quarter_turns);
    let mut covered = [false; 4];
    for tri in flight.indices.chunks_exact(3) {
        let local = [tri[0], tri[1], tri[2]].map(|i| {
            frame.rot.inverse() * (Vec3::from_array(flight.positions[i as usize]) - frame.origin)
        });
        if !local.iter().any(|p| p.y >= h - 0.001) || !local.iter().any(|p| p.y <= 0.79) {
            continue;
        }
        for (i, (j, side)) in [(0, -x), (0, x), (2, -z), (2, z)].into_iter().enumerate() {
            // Ignore the 8 mm exposed end caps of the side linings.
            // Test the central half of each face for actual coverage.
            let clear = if j == 0 { z } else { x } * 0.5;
            covered[i] |= local.iter().all(|p| (p[j] - side).abs() < 0.001)
                && local.iter().any(|p| p[2 - j] < clear)
                && local.iter().any(|p| p[2 - j] > -clear);
        }
    }
    assert_eq!(covered, [true, true, true, false], "{core:?}");
}

fn roof_over_core(batch: &Batch, frame: Frame, at: Vec3, expected_y: f32) {
    let at = frame.point(at).xz();
    // A triangle on the underside of the last slab covers a point inside
    // the shaft. With only the immediate ceiling this test sees open sky.
    assert!(
        batch.indices.chunks_exact(3).any(|tri| {
            let v = [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(batch.positions[i as usize]));
            if !v.iter().all(|p| (p.y - expected_y).abs() < 0.003) {
                return false;
            }
            let d = v.map(|p| p.xz() - at);
            let sign = [0, 1, 2].map(|i| d[i].perp_dot(d[(i + 1) % 3]));
            sign.iter().all(|&s| s >= 0.) || sign.iter().all(|&s| s <= 0.)
        }),
        "roof at {at:?} y={expected_y}"
    );
}

#[test]
fn generated_storeys_have_unobstructed_portals_and_continuous_stairs_in_both_cameras() {
    let mut flights = [0; 2];
    let mut vanities = [0; 2];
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
                let path = stairs::plan(b, fx.stair_tile, core, rise, level);
                path.check_support(true);
                path.check_support(false);
                let up = level + 1 < fx.storey_count as i8;
                let lights: Vec<_> = stairs::lights(frame, core, rise, up, true).collect();
                assert_eq!(lights.len(), if up { 3 } else { 1 });
                let mut shades = Vec::new();
                for fit in &lights {
                    let bounds = core.bounds;
                    let mut wall = i32::MAX;
                    assert_eq!(fit.model.lights.len(), 1);
                    for v in &fit.model.vertices {
                        let p = local_mm(frame, fit.frame.point(v.xyz).to_array());
                        assert!(bounds.contains(p), "housing outside shaft at {p:?}");
                        for axis in [0, 1] {
                            wall = wall
                                .min((p[axis] - bounds.min[axis]).min(bounds.max[axis] - p[axis]));
                        }
                    }
                    // The iron back plate meets the inside of the wall lining.
                    assert!((7..=9).contains(&wall), "{core:?} gap {wall} mm");
                    shades.push(fit.frame.point(Vec3::Y * 0.154));
                }
                let mut prev = path.sample(0.);
                assert!(prev.length() < 0.001);
                let landing = frame.point(planar(b.interior_point_mm(fx.stair_tile)));
                for i in 1..=160 {
                    let q = path.sample(i as f32 / 160.);
                    assert!(q.y >= prev.y - 0.0001 && q.distance(prev) < 0.12);
                    if up {
                        let chest = landing + q + Vec3::Y * 1.22;
                        assert!(
                            shades.iter().any(|&p| p.distance(chest) < 4.25),
                            "unlit climb {core:?} {i}"
                        );
                        for fit in &lights {
                            let local = fit.frame.rot.inverse() * (landing + q - fit.frame.origin);
                            // Expand the lamp housing by the actor's shoulder radius
                            // and test the full height through the turn.
                            let [x, z] = fit.model.footprint.map(|mm| f32::from(mm) * MM * 0.5);
                            let dx = (local.x.abs() - x).max(0.);
                            let dz = (local.z.abs() - z).max(0.);
                            assert!(
                                local.y > 0.31 || local.y < -1.97 || dx.hypot(dz) > 0.25,
                                "body hits light {core:?} {i} {local:?}"
                            );
                        }
                    }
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
                    stairs::emit(&mut flight, frame, &finish, core, true);
                    if archviz {
                        check_core(&flight, frame, core, rise);
                    }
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
                    let (batch, mounts) = build(&world, b, &fx, level, anchor, archviz, false);
                    if archviz {
                        let last = (b.storeys - 1) as i8;
                        let roof_y = non_grid_floor_y(&world, b, last) + rise - SLAB;
                        roof_over_core(&batch, frame, planar(core.bounds.center()), roof_y);
                    }
                    assert_eq!(mounts.len(), floor.fixtures.len());
                    if archviz {
                        perimeter::Perimeter::survey(
                            b,
                            section(&world, b),
                            anchor,
                            &envelope(&world, b),
                        )
                        .emit(&mut walls, frame, &finish, level, floor);
                        for (_, mount) in &mounts {
                            let fit = &mount.fit;
                            if fit.model.wall.is_none() {
                                continue;
                            }
                            assert_eq!(fit.jets().count(), 1);
                            let lit = !mount.lights().is_empty();
                            vanities[usize::from(lit)] += 1;
                            if lit {
                                assert_wall_behind_mirror(&walls, fit);
                            }
                        }
                    }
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
    assert!(vanities.iter().all(|&n| n > 0), "{vanities:?}");
    assert!(flights.iter().all(|&n| n > 0), "{flights:?}");
}

/// Project the built walls into the mirror's own frame. Both upper fixings
/// need a face directly behind them, even on a turned or compact installation.
fn assert_wall_behind_mirror(walls: &Batch, fit: &kit::Fitted) {
    let half = Vec2::from_array(fit.model.footprint.map(f32::from)) * fit.scale.xz() * (0.5 * MM);
    let to_local = |i: u32| {
        let p = Vec3::from_array(walls.positions[i as usize]);
        fit.frame.rot.conjugate() * (p - fit.frame.origin)
    };
    for sign in [-1., 1.] {
        let pin = Vec2::new(half.x * 0.76 * sign, 1.62);
        let supported = walls.indices.chunks_exact(3).any(|tri| {
            let v = [tri[0], tri[1], tri[2]].map(to_local);
            if v.iter().any(|p| (p.z + half.y).abs() > 0.05) {
                return false;
            }
            let q = v.map(|p| p.xy() - pin);
            let sides = [0, 1, 2].map(|i| q[i].perp_dot(q[(i + 1) % 3]));
            sides.iter().all(|&s| s >= -1e-5) || sides.iter().all(|&s| s <= 1e-5)
        });
        assert!(
            supported,
            "mirror fixing over a void at {pin:?} in {half:?}"
        );
    }
}

/// A real cardinal walk sweeps an axis-aligned strip through the mesh.
/// Transform no semantic aperture bounds into this check. Intersect the
/// actual projected triangles with the strip at standing body heights.
fn intrudes(v: [Vec3; 3], y: f32, a: Vec2, b: Vec2) -> bool {
    if v.iter().all(|p| p.y <= y + 0.045) || v.iter().all(|p| p.y >= y + 2.03) {
        return false;
    }
    let center = (a + b) * 0.5;
    let half = (a - b).abs() * 0.5 + Vec2::splat(0.215);
    let triangle = v.map(|p| Vec2::new(p.x, p.z) - center);
    let separates = |n: Vec2| {
        let r = n.abs().dot(half);
        triangle.iter().all(|p| n.dot(*p) > r) || triangle.iter().all(|p| n.dot(*p) < -r)
    };
    !separates(Vec2::X)
        && !separates(Vec2::Y)
        && !(0..3).any(|i| separates((triangle[(i + 1) % 3] - triangle[i]).perp()))
}

#[test]
fn outer_walls_clear_the_signed_walk_and_support_all_lower_storeys() {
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
        let (mut count, mut corners, mut wrong_front, mut lower) = (0, 0, 0, 0);
        for b in r
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.storeys > 0)
            .step_by(7)
        {
            let portal = b.entrance();
            let corner = portal.openings.iter().flatten().count() > 1;
            let side = portal.side != b.front_side;
            if count >= 30 && !(corner && corners < 24 || side && wrong_front < 24) {
                continue;
            }
            let Some(fx) = r.shared_town_interior(b.id) else {
                continue;
            };
            let section = section(&world, b);
            let anchor = Point::new(b.approach_world.x + 25, b.approach_world.y - 39);
            let loc = |p: Point| Vec2::new((p.x - anchor.x) as f32, (p.y - anchor.y) as f32);
            let path = [fx.entry, b.door_world, b.approach_world].map(loc);
            let frame = Frame {
                origin: Vec3::new(
                    (b.obb.center[0] - f64::from(anchor.x)) as f32,
                    section.finish(0),
                    (b.obb.center[1] - f64::from(anchor.y)) as f32,
                ),
                rot: Quat::from_rotation_y(-(b.obb.angle_rad as f32)),
            };
            for archviz in [false, true] {
                let finish = Finish::new(b, 0, section.rise, archviz);
                let mut batch = Batch::default();
                perimeter::Perimeter::survey(b, section, anchor, &envelope(&world, b)).emit(
                    &mut batch,
                    frame,
                    &finish,
                    0,
                    fx.floor(0).unwrap(),
                );
                for tri in batch.indices.chunks_exact(3) {
                    let v = [tri[0], tri[1], tri[2]]
                        .map(|i| Vec3::from_array(batch.positions[i as usize]));
                    for pair in path.windows(2) {
                        assert!(
                            !intrudes(v, frame.origin.y, pair[0], pair[1]),
                            "{seed} {} {archviz} {portal:?} {pair:?} {v:?}",
                            b.id
                        );
                    }
                }
            }
            if b.storeys >= 2 && lower < 40 {
                let level = (b.storeys - 1) as i8;
                let (batch, _) = build(&world, b, &fx, level, anchor, false, false);
                assert!(batch.positions.iter().any(|v| v[1] < section.low - 0.4));
                for i in 0..level {
                    let floor = section.finish(i);
                    // Each facade needs an outer pier extending from the
                    // finished floor to the underside of the next slab.
                    let soffit = section.finish(i + 1) - SLAB;
                    let walls = fx.floor(i).unwrap().plate.walls();
                    let mut faces = vec![false; walls.len()];
                    for tri in batch.indices.chunks_exact(3) {
                        let local = [tri[0], tri[1], tri[2]].map(|j| {
                            let v = Vec3::from_array(batch.positions[j as usize]);
                            frame.rot.conjugate() * (v - frame.origin.with_y(0.))
                        });
                        if !local.iter().any(|v| (v.y - floor).abs() < 0.003)
                            || !local.iter().any(|v| (v.y - soffit).abs() < 0.003)
                        {
                            continue;
                        }
                        for (run, seen) in walls.iter().zip(&mut faces) {
                            let face = run.face() as f32 * MM;
                            let t = 1 - run.axis();
                            *seen |= local.iter().all(|v| {
                                (v[run.axis() * 2] - face).abs() < 0.003
                                    && v[t * 2] >= run.bounds.min[t] as f32 * MM - 0.003
                                    && v[t * 2] <= run.bounds.max[t] as f32 * MM + 0.003
                            });
                        }
                    }
                    assert!(
                        faces.iter().all(|&x| x),
                        "{seed} {} enclosure at {i} {faces:?}",
                        b.id
                    );
                    lower += 1;
                }
            }
            count += 1;
            corners += usize::from(corner);
            wrong_front += usize::from(side);
            if count >= 30 && corners >= 24 && wrong_front >= 24 {
                break;
            }
        }
        assert!(corners >= 24 && wrong_front >= 24 && lower >= 8);
        eprintln!(
            "{seed} {count} mesh entrances, {corners} returns, {wrong_front} side entrances, {lower} lower storeys"
        );
    }
}

#[test]
fn the_rest_surface_and_seat_follow_every_fitted_turn_instead_of_the_service_tile() {
    use NonGridBuildingRole::*;
    use worldgen::regional::town_interior::TownDepartment as D;
    let frame = Frame {
        origin: Vec3::new(-87.1, 0., 39.5),
        rot: Quat::from_rotation_y(-1.294),
    };
    let mut count = 0;
    for (role, dept, kind, y, back) in [
        (CivicHall, D::Washroom, Toilet, 450, false),
        (HotelLodging, D::GuestRoom, Bed, 608, false),
        (CinemaEntertainment, D::Auditorium, StageSeat, 512, false),
        (
            ApartmentBlock,
            D::GuestLounge,
            EntertainmentSeat,
            515,
            false,
        ),
        (ClinicApothecary, D::Ward, EntertainmentSeat, 512, false),
        (DinerCafe, D::Dining, DiningSeat, 498, true),
    ] {
        for compact in [false, true] {
            for quarter_turns in 0..4 {
                let mut size = FixturePlacement::size_mm(kind, role, compact);
                if quarter_turns % 2 == 1 {
                    size.swap(0, 1);
                }
                let bounds = FloorRect {
                    min: [-986, 775],
                    max: [size[0] - 986, size[1] + 775],
                };
                let fitting = FixturePlacement {
                    kind,
                    point: Point::new(11, -6),
                    bounds,
                    room: 0,
                    quarter_turns,
                    compact,
                };
                let fit = kit::Fitted::at(frame, fitting, Some(dept), false);
                use crate::assembly_view::fittings::contact::Site;
                let contact = fit.contact(Site::Town(37), 1).unwrap();
                let expected = fit.frame.rot * if back { Vec3::NEG_Z } else { Vec3::Z };
                let facing = Quat::from_rotation_y(contact.yaw) * Vec3::Z;
                assert!(expected.distance(facing) < 0.00001);
                assert_eq!(contact.sleep, kind == Bed);
                assert!(bounds.contains(local_mm(frame, contact.offset.to_array())));
                assert!((contact.offset.y - y as f32 * MM).abs() < 0.0001);
                assert_eq!((contact.address, contact.level), (Site::Town(37), 1));
                count += 1;
            }
        }
    }
    assert_eq!(count, 48);
}

#[test]
fn ordinary_sitting_and_an_upstairs_stay_use_the_claimed_fitting() {
    use sandbox_world::PlayerFixtureActionKind as A;
    for (seed, site, action) in [
        (42, "town-hotel", A::HotelReception),
        (573114, "town-cinema", A::EntertainmentSeat),
        (99173, "town-diner", A::DinerSeat),
    ] {
        let mut w = crate::StartSite::parse(site).unwrap().start(seed).unwrap();
        let player = w.ensure_player_agent();
        w.economy_mut().ensure_player_account(50_000);
        assert!(town_contact(&w).is_none());
        let offer = w.player_usable_fixture_at(w.player()).unwrap();
        assert_eq!(offer.kind, action);
        let result = w.start_player_fixture_action(offer);
        assert!(result.accepted, "{result:?}");
        let walk = |w: &mut Sandbox, goal| {
            for to in w.local_actor_path(player, goal).unwrap() {
                let p = w.player();
                assert!(w.step(to.x - p.x, to.y - p.y));
            }
        };
        if action == A::HotelReception {
            assert!(town_contact(&w).is_none());
            let room = w.booked_town_suite(offer.building).unwrap();
            for _ in 0..room.level {
                let stairs = w.active_non_grid_fixtures().unwrap().stair_tile;
                walk(&mut w, stairs);
                assert!(w.use_stairs(true));
            }
            walk(&mut w, room.bedside);
            let bed = w.player_usable_fixture_at(w.player()).unwrap();
            assert!(w.start_player_fixture_action(bed).accepted);
        }
        let contact = town_contact(&w).expect("live contact");
        assert!(contact.current_floor(&w));
        assert_eq!(contact.sleep, action == A::HotelReception);
        assert!(contact.horizontal().length() > 0.25);
        let restored = w.restore_matching_binary(&w.to_binary().unwrap()).unwrap();
        let reloaded = town_contact(&restored).expect("same contact on reload");
        assert_eq!(
            (contact.yaw, contact.offset),
            (reloaded.yaw, reloaded.offset)
        );
        if contact.sleep {
            assert!(w.leave_bed());
        } else {
            assert!(w.abort_agent_atomic(player, true));
        }
        assert!(town_contact(&w).is_none());
    }
}
