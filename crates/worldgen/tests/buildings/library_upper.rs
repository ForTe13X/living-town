use std::collections::BTreeSet;

use worldgen::{
    CivicSite, CivicTile, Point, PropRole, RoomKind,
    regional::{LIBRARY_UPPER_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind as Cell, RoomConnectionKind, StoreyPosition},
};

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn offset(p: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn check_library(archive: CivicSite, site: CivicSite, world: &RegionalWorld) -> usize {
    assert_eq!(
        site.tiles().collect::<Vec<_>>(),
        archive.tiles().collect::<Vec<_>>()
    );
    assert!(!archive.has_upper());
    assert!(site.has_upper());
    assert_eq!(archive.fit_upper(world.seed()), site);

    let old = archive.plan();
    let new = site.plan();
    assert_eq!(old.id, new.id);
    assert_eq!(old.door, new.door);
    assert_eq!(old.supply, new.supply);
    assert_eq!(old.tiles, new.tiles);
    assert_eq!(old.room_tiles, new.room_tiles);
    assert_eq!(old.props, new.props);
    assert_eq!((old.storeys, new.storeys), (1, 2));
    let old = old.resolved_storeys.as_deref().unwrap();
    let planned = new.resolved_storeys.as_deref().unwrap();
    let grade = planned.floor(0).unwrap();
    let upper = planned.floor(1).unwrap();
    let previous = old.floor(0).unwrap();
    assert_eq!(previous.props, grade.props);
    assert_eq!(previous.edges, grade.edges);
    assert_eq!(planned.stairs.len(), 1);
    let stair = planned.stairs[0];
    assert_eq!((stair.lower.level, stair.upper.level), (0, 1));
    assert_eq!(planned.stair_at(stair.lower, true), Some(stair.upper));
    assert_eq!(planned.stair_at(stair.upper, false), Some(stair.lower));
    assert!(
        planned
            .room_topology()
            .connections()
            .iter()
            .any(|c| c.kind == RoomConnectionKind::Stair)
    );

    for old_cell in &previous.cells {
        let point = old_cell.point;
        if stair.treads.contains(&point) {
            assert!(old_cell.kind.walkable());
            assert!(!archive.blocks_ground(point));
            assert!(site.blocks_ground(point));
            assert!(world.ground_detail_blocks_at(point));
            assert_eq!(grade.cell(point), Some(Cell::Opening));
            assert_eq!(upper.cell(point), Some(Cell::Opening));
        } else {
            assert_eq!(grade.cell(point), Some(old_cell.kind));
            assert_eq!(site.blocks_ground(point), archive.blocks_ground(point));
        }
    }
    let lower = stair.lower.point;
    let first = stair.treads[0];
    let vector = [first.x - lower.x, first.y - lower.y];
    assert!(SIDES.contains(&vector));
    for (n, point) in [
        lower,
        stair.treads[0],
        stair.treads[1],
        stair.treads[2],
        stair.upper.point,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(point, offset(lower, vector.map(|axis| axis * n as i32)));
        for side in [-1, 1] {
            let shoulder = offset(point, [vector[1] * side, -vector[0] * side]);
            assert!(grade.cell(shoulder).is_some_and(Cell::walkable));
            assert!(upper.cell(shoulder).is_some_and(Cell::walkable));
            assert!(!site.blocks_ground(shoulder));
            assert!(upper.props.iter().all(|slot| slot.point != shoulder));
        }
    }
    for t in stair.treads {
        assert!(
            previous
                .props
                .iter()
                .all(|slot| slot.point.x.abs_diff(t.x) + slot.point.y.abs_diff(t.y) > 1)
        );
    }

    let compare_reach = |start, open: &[Point]| {
        let opened = |door: StoreyPosition| open.contains(&door.point);
        let expected: BTreeSet<_> = old
            .reachable_cells(at(start, 0), opened)
            .into_iter()
            .filter(|p| !stair.treads.contains(&p.point))
            .collect();
        let actual = planned.reachable_cells(at(start, 0), opened);
        let grade: BTreeSet<_> = actual.iter().copied().filter(|p| p.level == 0).collect();
        assert_eq!(
            expected, grade,
            "changed grade door-state route at {start:?}"
        );
        actual
    };
    let public = compare_reach(site.id, &[site.id]);
    assert!(public.contains(&stair.lower) && public.contains(&stair.upper));
    assert!(compare_reach(site.id, &[site.id, site.staff_door]).contains(&at(site.staff_door, 0)));
    assert!(
        compare_reach(site.id, &[site.id, site.service_door]).contains(&at(site.service_door, 0))
    );
    assert!(
        compare_reach(site.staff_entrance, &[site.staff_entrance])
            .iter()
            .all(|a| a.level == 0)
    );
    if let Some(meeting) = site.meeting_entrance {
        let separate = compare_reach(meeting, &[meeting, site.washroom_door]);
        assert!(separate.contains(&at(site.washroom_door, 0)));
        assert!(separate.iter().all(|a| a.level == 0));
        assert!(!separate.contains(&stair.lower));
        assert!(
            compare_reach(meeting, &[meeting, site.meeting_door.unwrap()]).contains(&stair.upper)
        );
    } else {
        assert!(
            compare_reach(site.id, &[site.id, site.washroom_door])
                .contains(&at(site.washroom_door, 0))
        );
    }

    let upper_cells: BTreeSet<_> = upper.cells.iter().map(|c| c.point).collect();
    for c in &upper.cells {
        assert!(site.tile(c.point).is_some_and(CivicTile::is_building));
        if c.kind.walkable() && !upper.props.iter().any(|p| p.point == c.point) {
            assert!(public.contains(&at(c.point, 1)));
        }
    }
    assert!(upper_cells.len() < grade.cells.len());
    assert!(
        upper
            .cells
            .iter()
            .filter(|c| c.kind == Cell::Wall && grade.cell(c.point) == Some(Cell::Wall))
            .count()
            >= 8
    );
    assert!(
        upper
            .props
            .iter()
            .filter(|p| p.role == PropRole::Shelf)
            .count()
            >= 3
    );
    assert!(upper.props.iter().any(|p| p.role == PropRole::Chair));
    assert!(upper.props.iter().any(|p| p.role == PropRole::Table));
    let mut signed = BTreeSet::new();
    for slot in &upper.props {
        let stand = offset(slot.point, SIDES[usize::from(slot.facing)]);
        assert_eq!(upper.cell(slot.point), Some(Cell::Room(RoomKind::Reading)));
        assert_eq!(upper.cell(stand), Some(Cell::Room(RoomKind::Reading)));
        assert!(signed.insert(stand) && public.contains(&at(stand, 1)));
    }
    upper_cells.len()
}

#[test]
fn upper_libraries_preserve_grade_routes_and_fit_rotated_reading_plates() {
    let mut plates = BTreeSet::new();
    let mut headings = BTreeSet::new();
    for (seed, id, wing) in [
        (731, Point::new(58950, 174660), true),
        (42, Point::new(115703, 289030), false),
    ] {
        let old = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        assert_eq!(old.civic_sites().len(), current.civic_sites().len());
        for (archive, site) in old.civic_sites().iter().zip(current.civic_sites()) {
            assert_eq!(archive.id, site.id);
            assert_eq!(archive.access, site.access);
            assert_eq!(archive.forward, site.forward);
            assert_eq!(archive.meeting_entrance, site.meeting_entrance);
            assert_eq!(archive.meeting_door, site.meeting_door);
        }
        let archive = *old.civic_sites().iter().find(|s| s.id == id).unwrap();
        let site = *current.civic_sites().iter().find(|s| s.id == id).unwrap();
        assert_eq!(site.meeting_entrance.is_some(), wing);
        headings.insert(site.forward);
        plates.insert(check_library(archive, site, &current));
    }
    assert_eq!(plates.len(), 2);
    assert_eq!(headings.len(), 2);
}
