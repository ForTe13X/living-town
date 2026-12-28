use super::*;
use NonGridFixtureKind as F;

#[test]
fn paid_places_see_a_picture_and_keep_doors_stairs_and_aisles_open() {
    for seed in [42, 573114, 99173] {
        let world = RegionalWorld::load_or_build_cached(seed, V3).expect("region");
        let mut sites: Vec<_> = world
            .non_grid_towns()
            .iter()
            .flat_map(|town| &town.buildings)
            .filter(|b| b.role() == Role::CinemaEntertainment)
            .collect();
        sites.sort_by_key(|b| (b.id ^ seed).wrapping_mul(0x9e3779b97f4a7c15));
        let (mut seats, mut seen, mut upstairs, mut suspended, mut edges, mut multi) =
            (0, 0, 0, 0, 0, 0);
        for b in sites.into_iter().take(64) {
            let fx = world.shared_town_interior(b.id).expect("cinema plan");
            let pt = |p| b.interior_point_mm(p);
            for floor in &fx.floors {
                let level = floor.start_level as i8;
                let Some(show) = floor.auditorium.as_deref() else {
                    assert!(!floor.fixtures.iter().any(|f| f.kind == F::StageSeat));
                    continue;
                };
                assert!(!show.views.is_empty());
                if level > 0 {
                    upstairs += 1
                }
                if show.screens.len() > 1 {
                    multi += 1;
                }
                let mut assigned = BTreeSet::new();
                for (index, panel) in show.screens.iter().enumerate() {
                    assert!(
                        panel.bottom_mm > 700
                            && panel.top_mm < (b.storey_height_m() * 1000.) as i32 - 120
                    );
                    assert!(floor.rooms[panel.room].encloses(panel.bounds));
                    assert!(floor.plate.encloses(panel.bounds, OUTER_WALL_MM));
                    assert!(floor.partitions.iter().all(|r| !r.intersects(panel.bounds)));
                    assert!(
                        floor
                            .openings
                            .iter()
                            .all(|o| !o.gap.intersects(panel.bounds))
                    );
                    assert!(
                        !floor
                            .core
                            .is_some_and(|c| c.bounds.intersects(panel.bounds))
                    );
                    assert!(
                        show.screens
                            .iter()
                            .enumerate()
                            .all(|(i, q)| i == index || !q.bounds.intersects(panel.bounds))
                    );
                    if panel.suspended {
                        assert!(panel.bottom_mm >= 2100);
                        suspended += 1;
                    } else {
                        let padded = panel.bounds.expanded(WALK_CLEARANCE_MM);
                        assert!(!padded.contains(pt(fx.landing(level))));
                        if level == 0 {
                            assert!(!touches(padded, pt(fx.door), pt(fx.entry)));
                        }
                        for from in fx.reachable_tiles(level) {
                            for dir in [1, 2] {
                                let to = cardinal_step(from, dir);
                                if fx.allows_step(level, from, to) {
                                    assert!(
                                        !touches(padded, pt(from), pt(to)),
                                        "{} floor {level} {panel:?}",
                                        b.id
                                    );
                                    edges += 1;
                                }
                            }
                        }
                    }
                    let mut viewers = 0;
                    for v in show.views.iter().filter(|v| v.screen == index) {
                        assert!(assigned.insert(v.seat));
                        let f = floor.fitting_at(v.seat).expect("actual seat");
                        assert_eq!((f.room, f.kind), (panel.room, F::StageSeat));
                        assert_eq!((f.quarter_turns + 2) & 3, panel.quarter_turns);
                        assert_eq!(floor.screen_at(v.seat), Some(*panel));
                        let eye = f.bounds.center();
                        let axis = rotate([0, 1], f.quarter_turns);
                        let face = panel.face_mm();
                        let depth = axis[0] * (face[0] - eye[0]) + axis[1] * (face[1] - eye[1]);
                        assert!(depth >= 900);
                        let room = floor.rooms[panel.room];
                        // Independently clip nine rays against the actual
                        // planar obstacles, including the outer image edges.
                        for sample in -4..=4 {
                            let offset = rotate(
                                [(panel.width_mm() / 2 - 36) * sample / 4, 0],
                                panel.quarter_turns,
                            );
                            let target = [face[0] + offset[0], face[1] + offset[1]];
                            assert!(floor.plate.clear_segment(eye, target, OUTER_WALL_MM));
                            assert!(room.contains(target));
                            for area in room
                                .cutouts()
                                .chain(floor.core.map(|s| s.bounds))
                                .chain(floor.partitions.iter().copied())
                                .chain(
                                    floor
                                        .fixtures
                                        .iter()
                                        .filter(|f| {
                                            !matches!(
                                                f.kind,
                                                F::StageSeat | F::EntertainmentSeat | F::DiningSeat
                                            )
                                        })
                                        .map(|f| f.bounds),
                                )
                            {
                                assert!(
                                    !touches(area, eye, target),
                                    "{} level {level} {eye:?} -> {target:?} through {area:?}",
                                    b.id
                                );
                            }
                        }
                        seen += 1;
                        viewers += 1;
                    }
                    assert!(viewers > 0);
                }
                for f in floor.fixtures.iter().filter(|f| f.kind == F::StageSeat) {
                    seats += 1;
                    assert_eq!(
                        floor.fitting_department(fx.role, f) == Some(TownDepartment::Auditorium),
                        assigned.contains(&f.point)
                    );
                }
            }
        }
        eprintln!(
            "seed {seed} views {seen}/{seats}, {upstairs} upper plans, {multi} split halls, {suspended} suspended, {edges} swept paths"
        );
        assert!(
            seen * 100 >= seats * 96
                && seats > 550
                && edges > 1000
                && upstairs > 0
                && multi > 0
                && suspended > 0
        );
    }
}
