use super::*;
use crate::furnishing::lodging::guest_rooms;
use std::collections::VecDeque;

#[test]
fn court_wings_fit_the_reserved_grade_and_keep_two_public_routes_to_each_room() {
    for (program, bays, depth, deck_area, room_area, bath_area, pitch) in [
        (MotelDistrictFit::TownCollector, 6, 9, 66, 20, 8, 4),
        (MotelDistrictFit::SparseCollector, 7, 10, 118, 34, 6, 5),
    ] {
        for (n, inward) in CARDINAL.into_iter().enumerate() {
            let site = MotelSite {
                entrance: Point::new(213, 417),
                inward,
                front_bays: bays,
                rear_bays: bays,
                grade_bay_depth: depth,
            };
            let seed = 42 + n as u64;
            let g = MotelGallery::select_for_district(&site, seed, 60, Some(program)).unwrap();
            let b = site.plan_with_gallery(seed, 60, Some(&g));
            let f = b.resolved_storeys.as_ref().unwrap().floor(1).unwrap();
            let rooms = guest_rooms(&b, 1);
            if n == 0 {
                println!(
                    "{program:?}: {} deck squares, {} guarded exposed edges, {} joined arrivals, {} wall lights and {} deck chairs",
                    g.deck.len(),
                    g.rails.len(),
                    g.stairs.len(),
                    g.wall_lights.len(),
                    g.deck_chairs.len()
                );
            }
            assert_eq!(
                (g.deck.len(), g.guests.len(), rooms.len(), g.stairs.len()),
                (deck_area, 8, 8, 2)
            );
            assert_eq!(
                g.deck_chairs.len(),
                if program == MotelDistrictFit::TownCollector {
                    2
                } else {
                    0
                }
            );
            let (kind, count, boards) = if program == MotelDistrictFit::TownCollector {
                (PropRole::PottedFicus, 2, GalleryBoardSpecies::Oak)
            } else {
                (PropRole::LitterBin, 1, GalleryBoardSpecies::Pine)
            };
            assert_eq!(
                (g.finish, g.board_species),
                (GalleryDeckFinish::Boards, Some(boards))
            );
            assert_eq!(g.deck_fixtures.len(), count);
            for slot in &g.deck_fixtures {
                assert_eq!(slot.role, kind);
                assert!(f.props.contains(slot) && g.deck.contains(&slot.point));
                assert_eq!(f.props.iter().filter(|s| s.point == slot.point).count(), 1);
                let n = CARDINAL[usize::from(slot.facing)];
                let approach = Point::new(slot.point.x + n.x, slot.point.y + n.y);
                assert!(g.deck.contains(&approach));
                assert!(!f.props.iter().any(|s| s.point == approach));
                assert!(!g.guests.iter().any(|guest| guest.outside == slot.point));
            }
            for wing in g.guests.as_chunks::<4>().0 {
                for doors in wing.windows(2) {
                    let a = doors[0].outside;
                    let b = doors[1].outside;
                    assert_eq!(a.x.abs_diff(b.x) + a.y.abs_diff(b.y), pitch);
                }
            }
            let solid: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
            for flight in &g.stairs {
                let mut seen = BTreeSet::from([flight.upper.point]);
                let mut q = VecDeque::from([flight.upper.point]);
                while let Some(p) = q.pop_front() {
                    for d in CARDINAL {
                        let next = Point::new(p.x + d.x, p.y + d.y);
                        if f.cell(next).is_some_and(|kind| kind.walkable())
                            && !solid.contains(&next)
                            && f.edge_between(p, next)
                                .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                            && seen.insert(next)
                        {
                            q.push_back(next);
                        }
                    }
                }
                assert!(
                    g.stairs
                        .iter()
                        .all(|flight| seen.contains(&flight.upper.point))
                );
                assert!(
                    g.deck
                        .iter()
                        .filter(|p| !solid.contains(p))
                        .all(|p| seen.contains(p))
                );
                for room in rooms {
                    assert_eq!(f.room_region(room.entrance, |_| true).len(), room_area);
                    assert_eq!(f.room_region(room.bath_door, |_| true).len(), bath_area);
                    assert!(room.beds.iter().all(|bed| seen.contains(&bed.approach)));
                    assert!(
                        [
                            room.entrance,
                            room.outside,
                            room.bath_approach,
                            room.bath_door
                        ]
                        .iter()
                        .all(|p| seen.contains(p))
                    );
                }
            }
            for (&p, space) in &g.spaces {
                if matches!(space, Space::Guest(_) | Space::Bath(_)) {
                    assert!(site.space_at(seed, p).is_some());
                }
            }
            for p in &g.deck {
                for d in CARDINAL {
                    let q = Point::new(p.x + d.x, p.y + d.y);
                    if !g.spaces.contains_key(&q) {
                        let open_stair = g
                            .stairs
                            .iter()
                            .any(|s| s.upper.point == *p && s.treads[2] == q);
                        assert_eq!(
                            g.rails
                                .contains(&FloorEdge::new(*p, q, FloorEdgeKind::Wall)),
                            !open_stair
                        );
                    }
                }
            }
        }
    }
}
