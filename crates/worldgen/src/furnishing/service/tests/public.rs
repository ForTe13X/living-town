use super::*;
use crate::FixtureSlot;

fn public_room(kind: BuildingKind, face: u8, width: i32) -> BuildingPlan {
    let mut plan = bath(kind, 0, face, width);
    plan.dwellings.clear();
    let f = &plan.resolved_storeys.as_ref().unwrap().floors[0];
    plan.room_tiles = f
        .cells
        .iter()
        .filter_map(|c| match c.kind {
            Cell::Room(r) => Some((c.point, r)),
            _ => None,
        })
        .collect();
    plan.props = f.props.clone();
    plan
}

#[test]
fn a_shared_unit_needs_a_real_bay_and_a_reachable_side_in_the_same_room() {
    use FixtureKind::{Toilet, Vanity};
    for kind in [
        BuildingKind::Shop,
        BuildingKind::Civic,
        BuildingKind::Hospital,
    ] {
        for face in 0..4 {
            let mut plan = public_room(kind, face, 1);
            let mount = plan.props[0];
            let survey = |p: &BuildingPlan| p.fitted_services(0, 42, 300);
            let layout = survey(&plan);
            let station = layout.washing[0];
            assert_eq!(layout.washing.len(), 1);
            assert_eq!(station.side.facing, face);
            assert_eq!(station.fitting, WashFitting::Combined);
            assert_eq!(
                layout.slots.iter().map(|s| s.kind).collect::<Vec<_>>(),
                [Toilet, Vanity]
            );
            for slot in &layout.slots {
                assert_eq!(
                    layout.installation_for(slot),
                    Some((station.side, Some(mount.point)))
                );
            }
            assert_ne!(mount.point, station.side.approach);
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor.edges.push(FloorEdge::new(
                mount.point,
                station.side.approach,
                FloorEdgeKind::Door {
                    anchor: station.side.approach,
                },
            ));
            assert!(survey(&plan).slots.is_empty());
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor.edges.clear();
            floor.props.clear();
            plan.props.clear();
            assert!(survey(&plan).slots.is_empty());
            assert!(plan.declared_services(&layout.slots).slots.is_empty());
        }
    }
}

#[test]
fn declarations_control_the_program_and_blocked_fittings_do_not_move_to_another_cabinet() {
    use FixtureKind::{Shower, Toilet};
    for face in 0..4 {
        let mut plan = public_room(BuildingKind::Civic, face, 2);
        let fixtures: Vec<_> = plan
            .props
            .iter()
            .zip([Toilet, Shower])
            .map(|(p, kind)| FixtureSlot {
                point: p.point,
                kind,
                facing: (face + 2) % 4,
                room: RoomKind::Bath,
            })
            .collect();
        let layout = plan.declared_services(&fixtures);
        assert_eq!(layout.washing.len(), 2);
        assert_eq!(
            layout.slots.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [Toilet, Shower]
        );
        let first = layout.installation_for(&fixtures[0]).unwrap().0;
        let second = layout.installation_for(&fixtures[1]).unwrap().0;
        assert_ne!(first.approach, second.approach);
        assert_eq!([first.facing, second.facing], [face, face]);
        let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
        floor.edges.push(FloorEdge::new(
            first.at.point,
            first.approach,
            FloorEdgeKind::Wall,
        ));
        let revised = plan.declared_services(&fixtures);
        assert_eq!(revised.slots, [layout.slots[1]]);
        assert_eq!(revised.installation_for(&fixtures[1]), Some((second, None)));
        assert!(revised.installation_for(&fixtures[0]).is_none());
    }
}

#[test]
fn room_partitions_prevent_two_incomplete_suites_from_becoming_one() {
    let mut plan = public_room(BuildingKind::Hospital, 2, 2);
    let f = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
    f.props[1].role = PropRole::Shelf;
    plan.props.clone_from(&f.props);
    for y in 82..=84 {
        let a = Point::new(-51, y);
        let b = Point::new(-50, y);
        let kind = if y == 84 {
            FloorEdgeKind::Door { anchor: b }
        } else {
            FloorEdgeKind::Wall
        };
        f.edges.push(FloorEdge::new(a, b, kind));
    }
    f.edges.sort_unstable();
    let a = plan.fitted_services(0, 99_173, 400);
    assert_eq!(a.washing.len(), 2);
    assert!(
        a.washing
            .iter()
            .all(|w| w.fitting == WashFitting::Combined && w.side.at.point.x == w.side.approach.x)
    );
    assert_eq!(a.slots.len(), 4);
    plan.props.reverse();
    plan.resolved_storeys.as_mut().unwrap().floors[0]
        .props
        .reverse();
    assert_eq!(a, plan.fitted_services(0, 99_173, 400));
}
