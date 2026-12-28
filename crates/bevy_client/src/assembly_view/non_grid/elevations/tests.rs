use super::*;
use std::collections::BTreeMap;
use worldgen::PCG_V3_REGION_GENERATOR_VERSION as V3;

#[test]
fn rebased_exterior_planes_enclose_the_supported_footprint_on_every_storey() {
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let mut used = BTreeMap::new();
        let mut floors = 0;
        let mut faces = 0;
        let mut courts = 0;
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            let key = (b.typology, b.front_side, b.structure().bands().len());
            let seen = used.entry(key).or_insert(0usize);
            if *seen >= 5 {
                continue;
            }
            *seen += 1;
            let origin = [
                f64::from(b.door_world.x) - 31.0,
                f64::from(b.door_world.y) + 73.0,
            ];
            let mass = Mass::survey(b, r.town_section(b), origin);
            let walls = mass.elevations().collect::<Vec<_>>();
            for level in 0..b.storeys {
                let plate = mass.structure.level(level).unwrap();
                let floor = plate.slabs().map(FloorRect::area_mm2).sum::<i64>() as f64 * 1e-6;
                let mut twice_area = 0.;
                let mut front = 0;
                let here = walls.iter().filter(|p| p.start <= level && level < p.end);
                assert_eq!(here.clone().count(), plate.walls().len());
                for panel in here {
                    assert!(panel.span > 0.);
                    let n = panel.rot * Vec3::Z;
                    let u = panel.rot * Vec3::X;
                    let local = |p: Vec3| {
                        let v = mass.rot.conjugate() * (p - mass.center);
                        [(v.x * 1000.).round() as i32, (v.z * 1000.).round() as i32]
                    };
                    let a = local(panel.mid - u * panel.span * 0.5);
                    let c = local(panel.mid + u * panel.span * 0.5);
                    twice_area +=
                        f64::from((panel.mid - mass.center).dot(n)) * f64::from(panel.span);
                    assert!(plate.covers(local(panel.mid - 0.09 * n), 0));
                    assert!(!plate.covers(local(panel.mid + 0.09 * n), 0));
                    assert!(plate.covers(a, 1) && plate.covers(c, 1));
                    if panel.front {
                        assert!((mass.street * Vec3::NEG_Z).dot(n) > 0.9999);
                        front += 1;
                    }
                    faces += 1;
                }
                assert_eq!(front, 1);
                assert!(
                    (twice_area * 0.5 - floor).abs() < 0.005,
                    "{} {level}: {} vs {floor}",
                    b.id,
                    twice_area * 0.5
                );
                if plate.court().is_some() {
                    courts += 1;
                }
                floors += 1;
            }
        }
        eprintln!("{seed} {floors} occupied storeys, {courts} courts, {faces} exterior planes");
        assert!(floors > 200 && courts > 25 && faces >= 4 * floors);
    }
}

#[test]
fn rooftop_services_fit_the_finished_roof_in_both_orientations() {
    let mut count = 0;
    for (hw, hd) in [(3.75, 3.75), (3.75, 11.), (12., 4.), (2.7, 4.2), (1.2, 2.9)] {
        let slab = Slab {
            center: Vec3::new(-7., 0., 42.),
            hw,
            hd,
        };
        let rot = Quat::from_rotation_y(0.71);
        for seed in [42, 573114, 99173] {
            let mut batch = Batch::default();
            let mut imports = vec![];
            roofscape::plant(
                roofscape::Equipment {
                    batch: &mut batch,
                    imports: &mut imports,
                    use_glb_hvac: true,
                },
                slab,
                rot,
                52.,
                seed,
                3,
                color([0.5; 3], 1.),
            );
            let mut occupied = vec![];
            for model in imports {
                let [w, d] = if model.path == worldgen::HIGHRISE_ROOFTOP_PENTHOUSE_ASSET {
                    [2.31, 1.52]
                } else {
                    [0.455, 0.235]
                };
                let pose = model.pose;
                let p = rot.conjugate() * (pose.translation - slab.center);
                let ext = (rot.conjugate() * pose.rotation * Vec3::new(w, 0., d)).abs();
                assert!(p.x.abs() + ext.x <= hw - 0.28 && p.z.abs() + ext.z <= hd - 0.28);
                let r = FloorRect {
                    min: [p.x - ext.x, p.z - ext.z].map(|a| (a * 1000.).floor() as i32),
                    max: [p.x + ext.x, p.z + ext.z].map(|a| (a * 1000.).ceil() as i32),
                };
                assert!(occupied.iter().all(|&q| !r.intersects(q)));
                occupied.push(r);
                count += 1;
            }
        }
    }
    assert!(count >= 36);
}

#[test]
fn glazing_and_trim_clear_both_sides_of_real_entry_routes_across_bands() {
    let mut counts = [0usize; 5];
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let mut sample = BTreeMap::new();
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            let portal = b.entrance();
            let wrap = portal.openings.iter().flatten().count() > 1;
            let key = (b.typology, b.role(), wrap, portal.side == b.front_side);
            let n = sample.entry(key).or_insert(0);
            if *n >= 2 {
                continue;
            }
            *n += 1;
            let origin = Point::new(b.door_world.x - 29, b.door_world.y + 59);
            let section = r.town_section(b);
            let mass = Mass::survey(b, section, [f64::from(origin.x), f64::from(origin.y)]);
            let grammar = facade_grammar_for(b.identity.genre);
            let mut seen = [false; 4];
            for f in mass.elevations() {
                for level in f.start..f.end {
                    let mut last = -f.span * 0.5;
                    for pane in f.windows(level, b.use_kind, grammar, section.rise) {
                        let left = pane.x - pane.width * 0.5;
                        let right = left + pane.width;
                        assert!(pane.head <= section.rise - 0.14 && pane.bottom > 0.35);
                        assert!(left > last + 0.08 && right < f.span * 0.5 - 0.08);
                        last = right;
                        assert!(
                            !f.party && (level > 0 || !f.crosses_door(pane.x, pane.width * 0.5))
                        );
                        for x in [left, right] {
                            let point =
                                mass.rot.conjugate() * (f.mid + f.rot * Vec3::X * x - mass.center);
                            let axis = if f.wall.axis() == 0 { point.z } else { point.x };
                            assert!((axis - f.local(x)).abs() < 0.0001);
                        }
                        counts[0] += 1;
                        counts[1] += usize::from(pane.shop);
                        counts[2] += usize::from(level > 0);
                    }
                }
                let Some([lo, hi]) = f.opening else {
                    continue;
                };
                assert_eq!(f.start, 0);
                let slot = portal.openings[f.side].unwrap();
                let ends = [lo, hi].map(|x| (f.local(x) * 1000.).round() as i32);
                assert_eq!(
                    [slot.lo, slot.hi],
                    [ends[0].min(ends[1]), ends[0].max(ends[1])]
                );
                seen[f.side] = true;
                counts[3] += 1;
                counts[4] += usize::from(wrap);
                let mut batch = Batch::default();
                let st = genre_style(b);
                bays::draw(
                    &mut batch,
                    f,
                    section.slab(0),
                    section.rise,
                    b.use_kind,
                    b.identity.genre,
                    color(st.trim_rgb, 1.),
                    color(st.accent_rgb, 1.),
                    b.style_hash,
                    None,
                );
                // Check the actual stone, trim, glass and canopy triangles,
                // independent of the selected entrance leaves.
                for tri in batch.indices.chunks_exact(3) {
                    let points = [tri[0], tri[1], tri[2]].map(|i| {
                        f.rot.conjugate() * (Vec3::from_array(batch.positions[i as usize]) - f.mid)
                            - Vec3::Y * section.slab(0)
                    });
                    let min = points[0].min(points[1]).min(points[2]);
                    let max = points[0].max(points[1]).max(points[2]);
                    assert!(
                        max.y < 0.01 || min.y >= 2.10 || max.x <= lo + 0.001 || min.x >= hi - 0.001,
                        "{seed} {} f{} {lo}..{hi} {min:?}..{max:?}",
                        b.id,
                        f.side
                    );
                }
            }
            assert_eq!(portal.openings.map(|s| s.is_some()), seen);
        }
    }
    eprintln!("windows, shop cases, upper lights, entry planes, wrap faces {counts:?}");
    assert!(
        counts[0] > 4000
            && counts[1] > 500
            && counts[2] > 3000
            && counts[3] > 300
            && counts[4] > 70
    );
}
