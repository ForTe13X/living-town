use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, RoomKind, Terrain,
    regional::{
        ATTACHED_HOMES_REGION_GENERATOR_VERSION, COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind, RoomConnectionKind, RoomNodeKind},
};

#[test]
fn compact_frontages_conserve_the_old_ledger_and_share_edges_across_level_owners() {
    let region =
        RegionalWorld::with_version(42, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let old = RegionalWorld::with_version(42, ATTACHED_HOMES_REGION_GENERATOR_VERSION).unwrap();
    for (probe, stepped) in [
        (Point::new(52144, -212954), false),
        (Point::new(52004, -213124), true),
    ] {
        let row = region.attached_homes_at(probe).unwrap();
        let before = old.attached_homes_at(probe).unwrap();
        assert_eq!(row.previous, before.previous);
        assert_eq!(row.bays.len(), before.bays.len());
        assert_eq!(
            (row.bay_width, row.depth),
            if stepped { (7, 11) } else { (6, 10) }
        );
        let mut ownership = BTreeMap::new();
        let mut walls = BTreeMap::new();
        for bay in &row.bays {
            assert!(bay.compact);
            assert_eq!(region.attached_bay_at(bay.door), Some(*bay));
            assert_eq!(region.tile(bay.door).terrain, Terrain::Floor);
            assert!(region.tile(bay.door).feature.is_none());
            let plan = region
                .buildings_in_chunk(bay.door.chunk())
                .into_iter()
                .find(|p| p.id == bay.door)
                .unwrap();
            let stack = plan.resolved_storeys.unwrap();
            let graph = stack.room_topology();
            assert_eq!(
                graph
                    .nodes()
                    .iter()
                    .filter(|n| n.anchor.level == 1 && n.kind == RoomNodeKind::Room(RoomKind::Rest))
                    .count(),
                2
            );
            assert_eq!(
                graph
                    .connections()
                    .iter()
                    .filter(|c| c.kind == RoomConnectionKind::Stair)
                    .count(),
                1
            );
            for floor in &stack.floors {
                for cell in &floor.cells {
                    assert_eq!(
                        region.compact_owner_at(cell.point, floor.level),
                        Some(bay.door)
                    );
                    assert!(
                        ownership
                            .insert((floor.level, cell.point), (bay.door, cell.kind))
                            .is_none()
                    );
                    if floor.level == 0 {
                        assert_eq!(region.building_id_at(cell.point), Some(bay.door));
                    }
                }
                let chunks = floor
                    .cells
                    .iter()
                    .map(|c| c.point.chunk())
                    .collect::<BTreeSet<_>>();
                for chunk in chunks {
                    assert!(
                        region
                            .buildings_in_chunk(chunk)
                            .iter()
                            .any(|p| p.id == bay.door)
                    );
                }
                for edge in &floor.edges {
                    assert_eq!(
                        region.compact_edge_between(edge.b, edge.a, floor.level),
                        Some(*edge)
                    );
                    assert_eq!(
                        region.compact_edge_between(edge.a, edge.b, floor.level),
                        Some(*edge)
                    );
                    if let Some(prior) = walls.insert((floor.level, edge.a, edge.b), *edge) {
                        assert_eq!(prior, *edge);
                        assert_eq!(edge.kind, FloorEdgeKind::Wall);
                    }
                }
            }
        }
        let transfers = ownership
            .iter()
            .filter(|((level, pt), (owner, kind))| {
                *level == 0
                    && *kind == FloorCellKind::Room(RoomKind::Kitchen)
                    && ownership.get(&(1, *pt)).is_some_and(|(up, role)| {
                        up != owner && *role == FloorCellKind::Room(RoomKind::Rest)
                    })
            })
            .count();
        assert_eq!(transfers > 0, stepped);
    }
}
