use std::collections::BTreeSet;

use worldgen::{
    Point, RoomKind,
    hotel::HotelServiceCorridor,
    regional::{
        HOTEL_SERVICE_CORRIDOR_REGION_GENERATOR_VERSION as VERSION, HotelBuilding, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

fn hotel(world: &RegionalWorld, id: Point) -> &HotelBuilding {
    world
        .hotel_buildings()
        .iter()
        .find(|hotel| hotel.site.entrance == id)
        .unwrap()
}

fn grade(hotel: &HotelBuilding) -> &FloorPlan {
    hotel
        .plan()
        .resolved_storeys
        .as_deref()
        .unwrap()
        .floor(0)
        .unwrap()
}

fn assert_separated(floor: &FloorPlan, corridor: &HotelServiceCorridor) {
    assert_eq!(corridor.rows.len(), 15);
    assert_eq!(corridor.partitions.len(), 30);
    let cells: BTreeSet<_> = corridor.rows.iter().flatten().copied().collect();
    assert_eq!(cells.len(), 30);
    assert_eq!(corridor.rows[0][0], corridor.rear_door);
    assert_eq!(
        corridor.rows.last().unwrap()[0]
            .x
            .abs_diff(corridor.kitchen_door.x)
            + corridor.rows.last().unwrap()[0]
                .y
                .abs_diff(corridor.kitchen_door.y),
        1
    );
    let mut portal_anchors = BTreeSet::new();
    for &point in &cells {
        assert!(corridor.contains(point));
        assert_eq!(
            floor.cell(point),
            Some(FloorCellKind::Room(RoomKind::Circulation))
        );
        assert!(floor.props.iter().all(|slot| slot.point != point));
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Point::new(point.x + dx, point.y + dy);
            let edge = floor.edge_between(point, next);
            if cells.contains(&next) {
                assert!(edge.is_none());
            } else {
                match edge.expect("continuous enclosed perimeter").kind {
                    FloorEdgeKind::Wall | FloorEdgeKind::Window => (),
                    FloorEdgeKind::Door { anchor } => {
                        portal_anchors.insert(anchor);
                    }
                }
            }
        }
    }
    assert_eq!(
        portal_anchors,
        BTreeSet::from([corridor.rear_door, corridor.kitchen_door])
    );
    assert!(corridor.partitions.iter().all(|edge| {
        edge.kind == FloorEdgeKind::Wall && floor.edge_between(edge.a, edge.b) == Some(edge)
    }));
}

#[test]
fn enclosed_rear_service_preserves_the_prep_handoff_and_the_archived_plan() {
    let id = Point::new(-86880, -171076);
    let current = RegionalWorld::with_version(42, VERSION).unwrap();
    let old = RegionalWorld::with_version(42, VERSION - 1).unwrap();
    let live = hotel(&current, id);
    let prior = hotel(&old, id);
    assert!(prior.service_corridor().is_none());
    let corridor = live.service_corridor().expect("eligible mixed hotel");
    assert_separated(grade(live), corridor);
    assert_eq!(corridor.rear_door, Point::new(-86854, -171037));
    assert_eq!(corridor.kitchen_door, Point::new(-86854, -171052));
    assert_eq!(
        corridor.rows[2],
        [Point::new(-86854, -171039), Point::new(-86853, -171039)]
    );
    assert_eq!(current.service_landing(id), old.service_landing(id));
    assert!(live.street_to_lobby().eq(prior.street_to_lobby()));

    let mut restored = live.plan().clone();
    let ground = &mut restored.resolved_storeys.as_deref_mut().unwrap().floors[0];
    let original: BTreeSet<_> = grade(prior).edges.iter().copied().collect();
    assert!(
        original
            .iter()
            .all(|edge| ground.edge_between(edge.a, edge.b) == Some(edge))
    );
    ground
        .edges
        .retain(|edge| !corridor.partitions.contains(edge));
    assert_eq!(&restored, prior.plan());
}

#[test]
fn the_same_corridor_encloses_both_lanes_on_a_rotated_hotel() {
    let id = Point::new(-114467, -14883);
    let current = RegionalWorld::with_version(13781, VERSION).unwrap();
    let hotel = hotel(&current, id);
    let corridor = hotel.service_corridor().expect("rotated mixed hotel");
    assert_separated(grade(hotel), corridor);
    assert_eq!(corridor.rear_door, Point::new(-114428, -14857));
    assert_eq!(corridor.kitchen_door, Point::new(-114443, -14857));
    assert_eq!(
        corridor.rows[2],
        [Point::new(-114430, -14857), Point::new(-114430, -14858)]
    );
}
