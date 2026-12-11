use std::collections::BTreeSet;
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::upper_home::WallRelation,
    regional::{RegionalWorld, UPPER_FRONTAGE_REGION_GENERATOR_VERSION as VERSION},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge},
    windows::upper_window_face,
};

fn building(w: &RegionalWorld, id: Point) -> BuildingPlan {
    w.buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap()
}

#[test]
fn adjoining_landing_windows_have_one_signed_street_or_yard_opening() {
    for (seed, door) in [
        (42, Point::new(52008, -213124)),
        (99173, Point::new(63259, -209051)),
    ] {
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let row = world.attached_homes_at(door).unwrap();
        for unit in row.bays {
            let b = building(&world, unit.door);
            let s = b.resolved_storeys.as_deref().unwrap();
            let r = &s.upper_home[&1][0];
            let f = s.floor(1).unwrap();
            let bays = r.frontage.as_ref().unwrap();
            assert_eq!(r.cells.len(), 22);
            assert_eq!(bays.len(), 1);
            let bay = bays[0];
            assert_eq!(bay.outward.0, 0);
            assert!(r.walls.iter().any(|wall| wall.inside == bay.inside
                && wall.outward == bay.outward
                && matches!(
                    wall.relation,
                    WallRelation::StreetFacing | WallRelation::RearYard
                )));
            if unit.party_walls.into_iter().all(|x| x) {
                assert!(
                    r.walls
                        .iter()
                        .any(|w| w.relation == WallRelation::NeighboringProperty)
                );
            }
            assert!(world.compact_owner_at(bay.wall.point, 1).is_none());
            assert!(
                r.shelves
                    .iter()
                    .all(|s| s.anchor != bay.inside && s.approach != bay.inside)
            );
            for edge in &f.edges {
                if !r.cells.contains(&edge.a) && !r.cells.contains(&edge.b) {
                    continue;
                }
                assert_eq!(
                    world
                        .compact_edge_between(edge.a, edge.b, 1)
                        .map(|edge| edge.kind),
                    Some(edge.kind)
                );
                if edge.kind == Edge::Window {
                    assert!([edge.a, edge.b].contains(&bay.inside));
                    assert!([edge.a, edge.b].contains(&bay.wall.point));
                }
            }
        }
    }
}

#[test]
fn corner_sitting_area_fits_two_adjacent_pairs_and_retains_its_working_kitchen() {
    for (seed, id, expected) in [
        (42, Point::new(62890, -212215), [(0, -1), (1, 0)]),
        (99173, Point::new(63407, -209146), [(-1, 0), (0, -1)]),
    ] {
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let b = building(&world, id);
        let s = b.resolved_storeys.as_deref().unwrap();
        let f = s.floor(1).unwrap();
        let r = &s.upper_home[&1][0];
        let unit = b
            .dwellings
            .iter()
            .find(|u| u.entrance == r.entrance)
            .unwrap();
        let access = world
            .shop_access_at(id)
            .expect("shop street and private stair registration");
        assert!(access.dwelling_doors().any(|door| door == r.entrance));
        assert!(worldgen::furnishing::upper_home::private_latch(&b, r.entrance).is_some());
        assert_eq!(f.room_region(r.cells[0], |_| true).len(), r.cells.len());
        assert!(r.cells.iter().all(|p| unit.cells.binary_search(p).is_ok()));
        let bays = r.frontage.as_ref().unwrap();
        assert_eq!(bays.len(), 4);
        let mut keys = BTreeSet::new();
        let mut inside = BTreeSet::new();
        for &out in &expected {
            let pair: Vec<_> = bays.iter().filter(|bay| bay.outward == out).collect();
            assert_eq!(pair.len(), 2);
            assert_eq!(
                pair[0].inside.x.abs_diff(pair[1].inside.x)
                    + pair[0].inside.y.abs_diff(pair[1].inside.y),
                1
            );
            for &bay in &pair {
                assert!(inside.insert(bay.inside));
                assert!(keys.insert(bay.wall));
                assert!(r.walls.iter().any(|w| w.inside == bay.inside
                    && w.outward == bay.outward
                    && matches!(
                        w.relation,
                        WallRelation::StreetFacing
                            | WallRelation::SideYard
                            | WallRelation::RearYard
                    )));
                assert_eq!(upper_window_face(&b, 1, bay.inside, out), Some(Some(*bay)));
                assert_eq!(f.cell(bay.wall.point), Some(Cell::Wall));
                assert_eq!(
                    f.cell(Point::new(
                        bay.wall.point.x + out.0,
                        bay.wall.point.y + out.1
                    )),
                    None
                );
            }
        }
        let kitchen = f
            .props
            .iter()
            .find(|s| {
                s.role == PropRole::Counter
                    && unit.cells.contains(&s.point)
                    && f.cell(s.point) == Some(Cell::Room(RoomKind::Kitchen))
            })
            .unwrap();
        assert!(f.room_region(kitchen.point, |_| true).len() >= 10);
        let old = building(&RegionalWorld::with_version(seed, VERSION - 1).unwrap(), id);
        let previous = old.resolved_storeys.as_ref().unwrap();
        assert!(previous.upper_home[&1][0].frontage.is_none());
        assert_eq!(s.floor(0), previous.floor(0));
        assert_eq!(s.stairs, previous.stairs);
        assert_eq!(old.dwellings, b.dwellings);
    }
}

#[test]
fn mixed_shop_keeps_a_windowless_sibling_above_its_real_corner_apartment() {
    let w = RegionalWorld::with_version(42, VERSION).unwrap();
    let b = building(&w, Point::new(62890, -212368));
    let floors = b.resolved_storeys.as_deref().unwrap();
    let corner = &floors.upper_home[&1][0];
    let windows = corner.frontage.as_ref().unwrap();
    assert_eq!(windows.len(), 4);
    assert_eq!(
        windows.iter().map(|b| b.outward).collect::<BTreeSet<_>>(),
        BTreeSet::from([(-1, 0), (0, 1)])
    );
    let floor = floors.floor(1).unwrap();
    assert_eq!(floor.cell(corner.entrance.point), Some(Cell::Door));
    assert_eq!(floor.cell(Point::new(62892, -212363)), Some(Cell::Wall));
    let dwelling = b
        .dwellings
        .iter()
        .find(|u| u.entrance == corner.entrance)
        .unwrap();
    assert!(
        corner
            .cells
            .iter()
            .all(|p| dwelling.cells.binary_search(p).is_ok())
    );
    for role in [RoomKind::Kitchen, RoomKind::Rest, RoomKind::Bath] {
        assert!(
            dwelling
                .cells
                .iter()
                .any(|&p| floor.cell(p) == Some(Cell::Room(role)))
        );
    }
    assert!(
        floors.upper_home[&2][0]
            .frontage
            .as_ref()
            .unwrap()
            .is_empty()
    );
}
