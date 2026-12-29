mod public;

use super::*;
use crate::{
    BuildingKind, FixtureKind, PropRole, PropSlot, RoomKind,
    furnishing::kitchen::{KitchenModule, KitchenRun, KitchenRunKind},
    storeys::{self, DwellingPlan, FloorCell, FloorEdge, FloorEdgeKind, FloorPlan, StoreyPosition},
};

fn room(kind: BuildingKind, level: i8, facing: u8, width: i32) -> BuildingPlan {
    let at = |x: i32, y: i32| {
        let (dx, dy) = match facing {
            0 => (-x, -y),
            1 => (y, -x),
            2 => (x, y),
            _ => (-y, x),
        };
        Point::new(-51 + dx, 82 + dy)
    };
    let door = at(0, 2);
    let mut cells = Vec::new();
    let mut props = Vec::new();
    for x in 0..width {
        for y in 0..=2 {
            let point = at(x, y);
            cells.push(FloorCell {
                point,
                kind: if point == door {
                    Cell::Door
                } else {
                    Cell::Room(RoomKind::Kitchen)
                },
            });
        }
        let role = if x == 2 {
            PropRole::Shelf
        } else {
            PropRole::Counter
        };
        props.push(PropSlot {
            point: at(x, 0),
            facing,
            role,
        });
    }
    cells.sort_by_key(|c| c.point);
    let unit = DwellingPlan {
        entrance: StoreyPosition { point: door, level },
        cells: cells
            .iter()
            .filter(|c| c.point != door)
            .map(|c| c.point)
            .collect(),
    };
    let floor = FloorPlan {
        level,
        cells,
        edges: Vec::new(),
        props,
    };
    let mut plan = BuildingPlan {
        id: door,
        door,
        supply: door,
        storeys: 1,
        kind,
        tiles: Vec::new(),
        room_tiles: Vec::new(),
        props: Vec::new(),
        resolved_storeys: None,
        dwellings: vec![unit],
        storefront: None,
        detached_family: None,
    };
    let mut storeys = storeys::plan_building(&plan);
    storeys.floors = vec![floor];
    plan.resolved_storeys = Some(Box::new(storeys));
    plan
}

#[test]
fn equipment_follows_reachable_surfaces_in_any_shell_and_orientation() {
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Shop, 2),
        (BuildingKind::Hospital, -1),
    ] {
        for face in 0..4 {
            for width in 1..=4 {
                let mut plan = room(kind, level, face, width);
                let banks = plan.kitchen_counters(level);
                assert_eq!(banks.len(), width.min(3) as usize);
                assert!(plan.kitchen_counters(level + 1).is_empty());
                let slots: Vec<_> = banks.iter().flat_map(|b| b.fixtures()).collect();
                assert_eq!(slots.len(), 5);
                for kind in [
                    FixtureKind::Stove,
                    FixtureKind::Fridge,
                    FixtureKind::CoffeeMachine,
                    FixtureKind::Toaster,
                    FixtureKind::Radio,
                ] {
                    assert_eq!(slots.iter().filter(|s| s.kind == kind).count(), 1);
                }
                let physical = plan.resolved_storeys.as_deref_mut().unwrap();
                let reachable = physical.reachable_cells(plan.dwellings[0].entrance, |_| true);
                for b in &banks {
                    assert_eq!(b.side.facing, face);
                    assert!(reachable.contains(&b.side.standing()));
                    assert!(!reachable.contains(&b.side.at));
                }
                physical.floors[0].props.reverse();
                assert_eq!(plan.kitchen_counters(level), banks);
            }
        }
    }
}

#[test]
fn a_wardrobe_and_sideways_bed_keep_both_fronts_and_the_exit_open() {
    use crate::furnishing::domestic::{
        BedroomFinishTier, BedroomLayout, BedroomSize, BedroomStorage, BedroomThreshold,
        DomesticBedroomPlan, DomesticRoom, DomesticRoomVariant,
    };
    for (kind, level) in [
        (BuildingKind::Apartment, 5),
        (BuildingKind::House, 0),
        (BuildingKind::Shop, 1),
    ] {
        for facing in 0..4 {
            let mut plan = room(kind, level, facing, 8);
            let storeys = plan.resolved_storeys.as_mut().unwrap();
            let floor = &mut storeys.floors[0];
            let row: Vec<_> = floor.props.iter().map(|s| s.point).collect();
            let (dx, dy) = SIDES[usize::from(facing)];
            let at = |i: usize, d: i32| Point::new(row[i].x + d * dx, row[i].y + d * dy);
            floor.props.pop();
            for (i, prop) in floor.props.iter_mut().enumerate() {
                prop.role = match i {
                    2 => PropRole::Cot,
                    6 => PropRole::Shelf,
                    _ => PropRole::Lamp,
                };
            }
            for cell in &mut floor.cells {
                if cell.kind != Cell::Door {
                    cell.kind = if cell.point == at(2, 2) {
                        Cell::Wall
                    } else {
                        Cell::Room(RoomKind::Rest)
                    };
                }
            }
            let bay = BedroomStorage {
                slot: floor.props[6],
                stand: at(6, 1),
                reused: true,
            };
            storeys.domestic_rooms.insert(
                level,
                vec![DomesticRoom {
                    anchor: row[2],
                    variant: DomesticRoomVariant::BedroomFurnished,
                    fixtures: vec![],
                    bath: None,
                    bedroom: Some(DomesticBedroomPlan {
                        layout: BedroomLayout::Wardrobe,
                        size: BedroomSize::Compact,
                        tier: BedroomFinishTier::Refined,
                        area: 22,
                        clear_area: 15,
                        threshold: BedroomThreshold {
                            inside: at(0, 1),
                            outside: plan.door,
                        },
                        zones: vec![],
                        contacts: vec![],
                        storage: vec![bay],
                        decorations: vec![],
                        subdivision: None,
                    }),
                }],
            );
            let survey = |p: &BuildingPlan| p.fitted_services(level, 823, 300);
            let fit = survey(&plan);
            let bed = fit.bed_at(row[6]).expect("foldout below the wardrobe");
            let front = WorkingSide {
                at: bed.side.at,
                approach: bay.stand,
                facing: bay.slot.facing,
            };
            assert_eq!(bed.overhead, Some(front));
            assert_eq!(bed.side.approach, row[7]);
            assert_ne!(bed.side.facing, bay.slot.facing);
            let root = plan.resolved_storeys.as_ref().unwrap();
            let access = ServiceFloor::new(&plan, root, &root.floors[0]);
            assert_eq!(access.bed_places(823, 300), [bed.side]);
            assert!(access.can_stand(bay.stand));
            assert!(!access.can_stand(bay.slot.point));
            let mut blocked = plan.clone();
            blocked.dwellings[0].cells.retain(|&p| p != row[7]);
            let narrow = survey(&blocked);
            let shared = narrow
                .bed_at(bay.slot.point)
                .expect("one front for alternate uses");
            assert_eq!(shared.overhead, Some(front));
            assert_eq!(shared.side.approach, bay.stand);
            blocked.dwellings[0].cells.retain(|&p| p != bay.stand);
            assert!(survey(&blocked).beds.is_empty());
            plan.resolved_storeys
                .as_mut()
                .unwrap()
                .domestic_rooms
                .get_mut(&level)
                .unwrap()[0]
                .bedroom
                .as_mut()
                .unwrap()
                .storage[0]
                .reused = false;
            assert_eq!(survey(&plan), fit);
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor.props[6].facing = (facing + 1) % 4;
            assert!(survey(&plan).beds.is_empty());
        }
    }
}

#[test]
fn a_private_clear_vestibule_allows_a_dry_step_but_a_shared_hall_does_not() {
    use FixtureKind::{Shower, Vanity};
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Apartment, 3),
        (BuildingKind::Shop, 6),
    ] {
        for face in 0..4 {
            let mut plan = bath(kind, level, face, 1);
            let check = |p: &BuildingPlan, expected: bool| {
                let fit = p.fitted_services(level, 17, 300);
                let tap = fit.slots.iter().find(|s| s.kind == Vanity).unwrap();
                let rail = fit.slots.iter().find(|s| s.kind == Shower);
                assert_eq!(rail.map(|s| s.point), expected.then_some(tap.point));
            };
            check(&plan, false);
            let landing = plan.door;
            let (dx, dy) = SIDES[usize::from(face)];
            let door = Point::new(landing.x + dx, landing.y + dy);
            let drain = Point::new(landing.x - dx, landing.y - dy);
            plan.door = door;
            plan.dwellings[0].entrance.point = door;
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor
                .cells
                .iter_mut()
                .find(|c| c.point == landing)
                .unwrap()
                .kind = Cell::Room(RoomKind::Circulation);
            floor.cells.push(FloorCell {
                point: door,
                kind: Cell::Door,
            });
            floor.cells.sort_by_key(|c| c.point);
            check(&plan, false);
            plan.dwellings[0].cells.push(landing);
            plan.dwellings[0].cells.sort();
            check(&plan, true);

            let mut blocked = plan.clone();
            blocked.resolved_storeys.as_mut().unwrap().floors[0]
                .edges
                .push(FloorEdge::new(
                    drain,
                    landing,
                    FloorEdgeKind::Door { anchor: landing },
                ));
            check(&blocked, false);
            let mut public = plan.clone();
            public.dwellings[0].entrance.point = landing;
            check(&public, false);
            let mut kitchen = plan.clone();
            kitchen.resolved_storeys.as_mut().unwrap().floors[0]
                .cells
                .iter_mut()
                .find(|c| c.point == landing)
                .unwrap()
                .kind = Cell::Room(RoomKind::Kitchen);
            check(&kitchen, false);
            let mut flight = plan.clone();
            flight
                .resolved_storeys
                .as_mut()
                .unwrap()
                .stairs
                .push(storeys::StairFlight {
                    lower: StoreyPosition {
                        point: landing,
                        level,
                    },
                    upper: StoreyPosition {
                        point: Point::new(landing.x + 4 * dx, landing.y + 4 * dy),
                        level: level + 1,
                    },
                    treads: [1, 2, 3].map(|k| Point::new(landing.x + dx * k, landing.y + dy * k)),
                });
            check(&flight, false);
        }
    }
}

#[test]
fn a_room_name_alone_cannot_power_a_kitchen() {
    let mut plan = room(BuildingKind::House, 0, 2, 1);
    let counter = plan.kitchen_counters(0)[0];
    let side = counter.side;
    for edge in [
        FloorEdgeKind::Wall,
        FloorEdgeKind::Window,
        FloorEdgeKind::Door {
            anchor: side.at.point,
        },
    ] {
        plan.resolved_storeys.as_deref_mut().unwrap().floors[0].edges =
            vec![FloorEdge::new(side.at.point, side.approach, edge)];
        assert!(plan.kitchen_counters(0).is_empty());
    }
    let floor = &mut plan.resolved_storeys.as_deref_mut().unwrap().floors[0];
    floor.edges = vec![FloorEdge::new(
        side.approach,
        plan.door,
        FloorEdgeKind::Wall,
    )];
    assert!(plan.kitchen_counters(0).is_empty());
    let floor = &mut plan.resolved_storeys.as_deref_mut().unwrap().floors[0];
    floor.edges.clear();
    floor.props.clear();
    assert!(plan.kitchen_counters(0).is_empty());
}

#[test]
fn a_fixed_contact_cannot_migrate_to_the_wrong_side_of_a_cabinet() {
    let mut plan = room(BuildingKind::Apartment, 2, 2, 2);
    let body = Point::new(-51, 82);
    let working = Point::new(-51, 83);
    let storeys = plan.resolved_storeys.as_deref_mut().unwrap();
    storeys.kitchen_runs.insert(
        2,
        vec![KitchenRun {
            kind: KitchenRunKind::Single,
            room: body,
            corner: None,
            program: None,
            modules: vec![KitchenModule {
                point: body,
                approach: working,
                facing: 2,
                role: PropRole::Counter,
                reused: true,
            }],
        }],
    );
    let floor = &mut storeys.floors[0];
    floor.props.truncate(1);
    floor
        .edges
        .push(FloorEdge::new(body, working, FloorEdgeKind::Wall));
    assert!(plan.kitchen_counters(2).is_empty());
    plan.resolved_storeys
        .as_deref_mut()
        .unwrap()
        .kitchen_runs
        .clear();
    assert_eq!(
        plan.kitchen_counters(2)[0].side.approach,
        Point::new(-50, 82)
    );
}

#[test]
fn adjacent_leases_each_keep_their_own_kitchen() {
    let mut plan = room(BuildingKind::Apartment, 1, 2, 2);
    let mut second = plan.dwellings[0].clone();
    second.entrance.point = Point::new(-50, 84);
    second.cells.retain(|p| p.x == -50 && p.y != 84);
    plan.dwellings[0].cells.retain(|p| p.x == -51);
    plan.dwellings.push(second);
    let banks = plan.kitchen_counters(1);
    assert_eq!(banks.len(), 2);
    for counter in banks {
        assert_eq!(counter.side.at.point.x, counter.side.approach.x);
        assert_eq!(counter.fixtures().count(), 5);
    }
}

#[test]
fn guard_rails_prevent_isolated_standing_spaces_and_treads_are_for_travel() {
    let mut plan = room(BuildingKind::House, 0, 2, 5);
    let at = |x, y| Point::new(-51 + x, 82 + y);
    let tread = at(2, 1);
    let pocket = at(2, 2);
    let install = |plan: &mut BuildingPlan| {
        let storeys = plan.resolved_storeys.as_mut().unwrap();
        storeys.stairs = vec![storeys::StairFlight {
            lower: StoreyPosition {
                point: at(0, 1),
                level: 0,
            },
            upper: StoreyPosition {
                point: at(4, 1),
                level: 1,
            },
            treads: [at(1, 1), tread, at(3, 1)],
        }];
        for cell in &mut storeys.floors[0].cells {
            if [at(1, 2), at(3, 2)].contains(&cell.point) {
                cell.kind = Cell::Wall;
            }
        }
    };
    install(&mut plan);
    let reaches = |plan: &BuildingPlan, p| {
        let storeys = plan.resolved_storeys.as_deref().unwrap();
        ServiceFloor::new(plan, storeys, &storeys.floors[0]).can_stand(p)
    };
    let storeys = plan.resolved_storeys.as_ref().unwrap();
    let access = ServiceFloor::new(&plan, storeys, &storeys.floors[0]);
    assert!(access.can_traverse(tread));
    assert!(reaches(&plan, at(4, 1)), "walk along the run");
    assert!(!reaches(&plan, tread));
    assert!(!reaches(&plan, pocket));
    assert!(
        !plan
            .kitchen_counters(0)
            .iter()
            .any(|c| c.side.approach == tread)
    );
    let blocks_only_exit = |b: &BuildingPlan| {
        use std::collections::BTreeSet;
        let storeys = b.resolved_storeys.as_ref().expect("floor plan");
        let mut floor = storeys.floors[0].clone();
        let exit = at(3, 2);
        floor
            .cells
            .iter_mut()
            .find(|c| c.point == exit)
            .expect("exit")
            .kind = Cell::Room(RoomKind::Living);
        let occupied = floor.props.iter().map(|p| p.point).collect();
        !crate::furnishing::room_fit::contacts_connected(
            floor.passages(&storeys.stairs),
            exit,
            &occupied,
            &BTreeSet::from([exit]),
        )
    };
    assert!(blocks_only_exit(&plan), "the rail rules out a detour");
    plan.resolved_storeys.as_mut().unwrap().floors[0]
        .edges
        .push(FloorEdge::new(
            tread,
            pocket,
            FloorEdgeKind::Door { anchor: pocket },
        ));
    assert!(reaches(&plan, pocket), "the side door is an actual passage");
    assert!(!reaches(&plan, tread));
    assert!(!blocks_only_exit(&plan), "the door supplies another route");
}

#[test]
fn a_private_lounge_keeps_its_furniture_and_needs_a_real_front_for_each_tray() {
    use crate::RoomKind::Living;
    use crate::furnishing::seating::{SeatForm, SeatingGroup};
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Apartment, 4),
        (BuildingKind::Shop, 2),
    ] {
        for face in 0..4 {
            let mut plan = room(kind, level, face, 4);
            let storeys = plan.resolved_storeys.as_mut().unwrap();
            let floor = &mut storeys.floors[0];
            let (dx, dy) = SIDES[face as usize];
            let front = |p: Point| Point::new(p.x + dx, p.y + dy);
            for (i, s) in floor.props.iter_mut().enumerate().skip(1) {
                s.role = if i == 1 {
                    PropRole::Table
                } else {
                    PropRole::Chair
                };
                for p in [s.point, front(s.point), front(front(s.point))] {
                    floor.cells.iter_mut().find(|c| c.point == p).unwrap().kind =
                        Cell::Room(Living);
                }
            }
            let cabinet = floor.props[1].point;
            let seats = [floor.props[2].point, floor.props[3].point];
            storeys.seating.insert(
                level,
                vec![SeatingGroup {
                    seats: seats.to_vec(),
                    facing: face,
                    form: SeatForm::Sofa,
                    side_table: Some(cabinet),
                    rug: None,
                    television: None,
                    coffee_table: None,
                    variant: 1,
                }],
            );
            let read = |plan: &BuildingPlan| plan.fitted_services(level, 42, 300);
            let fit = read(&plan);
            assert_eq!(fit.dining.len(), 2);
            for place in &fit.dining {
                let p = place.side.at.point;
                assert!(seats.contains(&p));
                assert_eq!(place.surface, DiningSurface::LapTray);
                assert_eq!(place.table(), None);
                assert_eq!(place.side.approach, front(p));
                let slot = fit.slots.iter().find(|slot| slot.point == p).unwrap();
                assert_eq!(slot.kind, FixtureKind::TraySeat);
                assert_eq!(fit.installation_for(slot), Some((place.side, None)));
            }
            assert!(fit.working_side(cabinet).is_none());
            let mut split = plan.clone();
            split.dwellings[0].cells.retain(|p| *p != front(seats[0]));
            let places = read(&split).dining;
            assert_eq!(places.len(), 1);
            assert_eq!(places[0].side.at.point, seats[1]);
            let mut wall = plan.clone();
            wall.resolved_storeys.as_mut().unwrap().floors[0]
                .edges
                .push(FloorEdge::new(
                    seats[1],
                    front(seats[1]),
                    FloorEdgeKind::Wall,
                ));
            assert_eq!(read(&wall).dining.len(), 1);
            let mut missing = plan.clone();
            missing.resolved_storeys.as_mut().unwrap().floors[0].props[0].role = PropRole::Lamp;
            assert!(read(&missing).dining.is_empty());
            plan.resolved_storeys.as_mut().unwrap().floors[0].props[2].role = PropRole::Lamp;
            assert_eq!(read(&plan).dining.len(), 1);
        }
    }
}

#[test]
fn loose_chairs_use_their_own_sides_of_one_real_table() {
    for (kind, level) in [
        (BuildingKind::Apartment, 1),
        (BuildingKind::Shop, 5),
        (BuildingKind::House, 0),
    ] {
        for face in 0..4 {
            let mut plan = room(kind, level, face, 3);
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            let table = floor.props[1].point;
            for slot in &mut floor.props {
                slot.role = if slot.point == table {
                    PropRole::Table
                } else {
                    PropRole::Chair
                };
            }
            let seats = plan.fitted_services(level, 1, 300);
            assert_eq!(seats.dining.len(), 2);
            assert_eq!(seats.slots.len(), 2);
            assert_ne!(seats.dining[0].side.approach, seats.dining[1].side.approach);
            for d in &seats.dining {
                assert_eq!(d.surface, DiningSurface::Table(table));
                assert_eq!(d.table(), Some(table));
                assert_eq!(d.side.at.level, level);
                assert_eq!(seats.working_side(d.side.at.point), Some(d.side));
            }
            assert!(seats.working_side(table).is_none());
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor.props.reverse();
            assert_eq!(plan.fitted_services(level, 1, 300), seats);
            let one = seats.dining[0].side;
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor
                .edges
                .push(FloorEdge::new(one.at.point, table, FloorEdgeKind::Wall));
            assert_eq!(
                plan.fitted_services(level, 1, 300).dining,
                [seats.dining[1]]
            );
        }
    }
}

#[test]
fn a_compact_place_needs_a_table_and_a_clear_approach_in_its_own_home() {
    let mut plan = room(BuildingKind::Shop, 3, 2, 1);
    let read = |p: &BuildingPlan| p.fitted_services(3, 1, 300).dining;
    assert!(read(&plan).is_empty());
    plan.resolved_storeys.as_mut().unwrap().floors[0].props[0].role = PropRole::Table;
    let seat = read(&plan)[0];
    assert!(seat.compact());
    assert_eq!(seat.side.facing, 2);
    let mut next = plan.dwellings[0].clone();
    next.cells.retain(|&p| p == seat.side.approach);
    plan.dwellings[0].cells.retain(|&p| p != seat.side.approach);
    plan.dwellings.push(next);
    assert!(read(&plan).is_empty());
    plan.dwellings.clear();
    assert!(read(&plan).is_empty(), "an unleased shop is not a home");
}

fn bath(kind: BuildingKind, level: i8, face: u8, width: i32) -> BuildingPlan {
    let mut plan = room(kind, level, face, width);
    let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
    for c in &mut floor.cells {
        if matches!(c.kind, Cell::Room(_)) {
            c.kind = Cell::Room(RoomKind::Bath);
        }
    }
    plan
}

#[test]
fn small_washrooms_share_plumbing_only_within_one_room_and_lease() {
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Apartment, 7),
        (BuildingKind::Shop, 2),
    ] {
        for face in 0..4 {
            let mut plan = bath(kind, level, face, 1);
            let fit = plan.fitted_services(level, 5, 300);
            assert_eq!(fit.washing.len(), 1);
            let wc = fit.washing[0];
            assert_eq!(wc.fitting, WashFitting::Combined);
            assert_eq!(wc.side.facing, face);
            assert_eq!(
                fit.slots.iter().map(|s| s.kind).collect::<Vec<_>>(),
                [FixtureKind::Toilet, FixtureKind::Vanity]
            );
            for slot in &fit.slots {
                assert_eq!(
                    fit.installation(slot.point),
                    Some((wc.side, Some(slot.point)))
                );
            }
            let read = |p: &BuildingPlan| p.fitted_services(level, 5, 300).washing;
            let mut other = plan.dwellings[0].clone();
            other.cells.retain(|p| *p == wc.side.approach);
            plan.dwellings[0].cells.retain(|p| *p != wc.side.approach);
            plan.dwellings.push(other);
            assert!(read(&plan).is_empty());
            plan.dwellings.remove(1);
            plan.dwellings[0].cells.push(wc.side.approach);
            plan.dwellings[0].cells.sort();
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            let i = floor
                .cells
                .iter()
                .position(|c| c.point == wc.side.approach)
                .unwrap();
            floor.cells[i].kind = Cell::Room(RoomKind::Kitchen);
            assert!(read(&plan).is_empty(), "no reach from the kitchen");
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor.cells[i].kind = Cell::Room(RoomKind::Bath);
            floor.props.clear();
            assert!(read(&plan).is_empty(), "tile alone supplies nothing");
        }
    }
}

#[test]
fn a_bath_uses_the_accessible_end_without_losing_the_second_cell() {
    use crate::furnishing::domestic::{
        DomesticFixture, DomesticRole, DomesticRoom, DomesticRoomVariant,
    };
    for face in 0..4 {
        let mut plan = bath(BuildingKind::Apartment, 3, face, 2);
        let storeys = plan.resolved_storeys.as_mut().unwrap();
        let floor = &mut storeys.floors[0];
        let [a, b] = [floor.props[0].point, floor.props[1].point];
        floor.props.clear();
        let (dx, dy) = SIDES[usize::from(face)];
        let front = |p: Point| Point::new(p.x + dx, p.y + dy);
        floor
            .edges
            .push(FloorEdge::new(a, front(a), FloorEdgeKind::Wall));
        storeys.domestic_rooms.insert(
            3,
            vec![DomesticRoom {
                anchor: a,
                variant: DomesticRoomVariant::BathTub,
                bath: None,
                bedroom: None,
                fixtures: vec![DomesticFixture {
                    role: DomesticRole::Tub,
                    point: a,
                    facing: face,
                    footprint: vec![a, b],
                    working: vec![front(a), front(b)],
                    variant: 0,
                    reused: false,
                    mount_height_dm: None,
                    screen_edge: None,
                }],
            }],
        );
        let fit = plan.fitted_services(3, 5, 300);
        assert_eq!(fit.slots.len(), 1);
        assert_eq!(fit.slots[0].kind, FixtureKind::Shower);
        assert_eq!(fit.washing[0].fitting, WashFitting::Tub { other: a });
        assert_eq!(fit.washing[0].side.at.point, b);
        assert_eq!(fit.washing[0].side.approach, front(b));
        let storeys = plan.resolved_storeys.as_mut().unwrap();
        storeys.floors[0]
            .edges
            .push(FloorEdge::new(b, front(b), FloorEdgeKind::Wall));
        // The plan indexes undirected edges by canonical endpoint order.
        storeys.floors[0].edges.sort_unstable();
        let floor = &storeys.floors[0];
        for point in [a, b] {
            assert!(floor.edge_between(point, front(point)).is_some());
        }
        assert!(plan.fitted_services(3, 5, 300).slots.is_empty());
    }
}

#[test]
fn a_rinse_rail_shares_the_plumbing_wall_and_reserves_a_dry_exit() {
    use crate::FixtureKind::{Shower, Toilet, Vanity};
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Apartment, 6),
        (BuildingKind::Shop, 2),
    ] {
        for face in 0..4 {
            let mut plan = bath(kind, level, face, 2);
            let read = |p: &BuildingPlan| p.fitted_services(level, 5, 300);
            let fit = read(&plan);
            let find = |kind| fit.slots.iter().find(|s| s.kind == kind).unwrap();
            let tap = find(Vanity);
            let spray = find(Shower);
            let wc = find(Toilet);
            assert_eq!(tap.point, spray.point);
            assert_ne!(wc.point, tap.point);
            let (side, drain) = fit.installation_for(spray).expect("overhead supply");
            assert_eq!(drain, Some(side.approach));
            assert_eq!(fit.installation_for(tap), Some((side, None)));
            assert_eq!(side.facing, face);
            assert_eq!(fit.slots.len(), 3);
            assert_eq!(fit, read(&plan));

            // Keep one cabinet but a full clear floor for the two operations.
            let mut suite = plan.clone();
            suite.resolved_storeys.as_mut().unwrap().floors[0]
                .props
                .truncate(1);
            let fit = read(&suite);
            let wc = fit.slots.iter().find(|s| s.kind == Toilet).unwrap();
            let (position, pan) = fit.installation_for(wc).unwrap();
            assert_eq!(pan, Some(wc.point));
            let shower = fit.slots.iter().find(|s| s.kind == Shower).unwrap();
            assert_eq!(
                fit.installation_for(shower),
                Some((position, Some(position.approach)))
            );

            // The adjacent dry square cannot belong to the next flat.
            let adjacent = read(&plan).working_side(wc.point).unwrap();
            let mut flat = plan.dwellings[0].clone();
            flat.cells
                .retain(|&p| p == adjacent.approach || p == adjacent.at.point);
            plan.dwellings[0].cells.retain(|p| !flat.cells.contains(p));
            plan.dwellings.push(flat);
            let split = read(&plan);
            let has_rail = |unit: usize| {
                split
                    .slots
                    .iter()
                    .any(|s| s.kind == Shower && plan.dwellings[unit].cells.contains(&s.point))
            };
            assert!(!has_rail(1));
            assert!(has_rail(0));
            assert!(
                split
                    .slots
                    .iter()
                    .any(|s| { s.kind == Vanity && s.point == adjacent.at.point })
            );
        }
    }
}

#[test]
fn a_bathroom_does_not_get_a_second_shower_over_its_existing_tray() {
    for face in 0..4 {
        let mut plan = bath(BuildingKind::Apartment, 7, face, 3);
        let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
        floor.props[2].role = PropRole::Chair;
        let fit = plan.fitted_services(7, 5, 300);
        assert_eq!(
            fit.slots
                .iter()
                .filter(|s| s.kind == FixtureKind::Shower)
                .count(),
            1
        );
        assert!(fit.washing.iter().any(|s| s.fitting == WashFitting::Shower));
        assert!(
            !fit.washing
                .iter()
                .any(|s| s.fitting == WashFitting::RinseRail)
        );
    }
}

#[test]
fn a_private_workroom_with_household_furniture_uses_the_ordinary_controls() {
    use crate::RoomKind::{Bath, Rest, Storage, Workshop};
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Apartment, 3),
        (BuildingKind::Shop, 7),
    ] {
        for face in 0..4 {
            let mut plan = room(kind, level, face, 5);
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            let (dx, dy) = SIDES[usize::from(face)];
            for (s, role) in floor.props.iter_mut().zip([
                PropRole::Counter,
                PropRole::Table,
                PropRole::Chair,
                PropRole::Shelf,
                PropRole::Cot,
            ]) {
                s.role = role;
                for j in 0..3 {
                    let p = Point::new(s.point.x + j * dx, s.point.y + j * dy);
                    let cell = floor.cells.iter_mut().find(|c| c.point == p).unwrap();
                    if matches!(cell.kind, Cell::Room(_)) {
                        cell.kind = Cell::Room(match role {
                            PropRole::Shelf => Storage,
                            PropRole::Cot => Rest,
                            _ => Workshop,
                        });
                    }
                }
            }
            let cupboard = floor.props[3].point;
            let before = floor.clone();
            let read = |p: &BuildingPlan| p.fitted_services(level, 42, 300);
            let fit = read(&plan);
            let slots = |k| {
                fit.slots
                    .iter()
                    .find(|s| s.kind == k)
                    .unwrap_or_else(|| panic!("missing {k:?} in {fit:?}"))
            };
            let cold = slots(FixtureKind::Fridge);
            let hob = slots(FixtureKind::Stove);
            assert_eq!(hob.point, cold.point);
            assert_eq!(slots(FixtureKind::DiningTable).point, before.props[2].point);
            for kind in [
                FixtureKind::Toilet,
                FixtureKind::Vanity,
                FixtureKind::Shower,
            ] {
                let slot = slots(kind);
                assert_eq!(slot.point, cupboard);
                assert_eq!(slot.room, Bath);
                let (side, _) = fit.installation_for(slot).unwrap();
                assert_eq!(before.cell(side.approach), Some(Cell::Room(Storage)));
            }
            assert_eq!(plan.resolved_storeys.as_ref().unwrap().floors[0], before);
            assert_eq!(read(&plan), fit);
            assert_eq!(plan.kitchen_counters(level), fit.counters);
            // A neighboring cupboard and an active workshop both fail
            // the domestic survey.
            let mut neighbor = plan.clone();
            neighbor.dwellings[0].cells.retain(|&p| p != cupboard);
            assert!(read(&neighbor).washing.is_empty());
            let mut plant = plan.clone();
            plant.resolved_storeys.as_mut().unwrap().floors[0].props[2].role =
                PropRole::TextileMachine;
            let only_beds =
                |plan: &BuildingPlan| read(plan).slots.iter().all(|s| s.kind == FixtureKind::Bed);
            assert!(only_beds(&plant));
            assert_eq!(read(&plant).beds, fit.beds);
            plan.dwellings.clear();
            assert!(only_beds(&plan));
            if kind == BuildingKind::Shop {
                assert!(read(&plan).beds.is_empty());
            }
        }
    }
}

#[test]
fn a_bed_needs_a_private_clear_side_on_its_own_floor() {
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Apartment, 4),
        (BuildingKind::Shop, 2),
    ] {
        for facing in 0..4 {
            let mut plan = room(kind, level, facing, 5);
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            for cell in &mut floor.cells {
                if let Cell::Room(_) = cell.kind {
                    cell.kind = Cell::Room(RoomKind::Rest);
                }
            }
            let cot = &mut floor.props[4];
            cot.role = PropRole::Cot;
            let head = cot.point;
            let (dx, dy) = SIDES[usize::from(facing)];
            let p = Point::new(head.x + dx, head.y + dy);
            let survey = |b: &BuildingPlan| b.fitted_services(level, 8123, 300);
            let surveyed = survey(&plan);
            let side = WorkingSide {
                at: StoreyPosition { point: head, level },
                approach: p,
                facing,
            };
            assert_eq!(
                surveyed.beds,
                [BedInstallation {
                    side,
                    overhead: None
                }]
            );
            assert_eq!(surveyed.slots.len(), 1);
            assert_eq!(surveyed.slots[0].kind, FixtureKind::Bed);
            assert_eq!(
                surveyed.installation_for(&surveyed.slots[0]),
                Some((side, None))
            );
            assert!(plan.fitted_services(level + 1, 8123, 300).beds.is_empty());
            let mut split = plan.clone();
            split.dwellings[0].cells.retain(|&q| q != p);
            assert!(survey(&split).beds.is_empty());
            let mut blocked = plan.clone();
            blocked.resolved_storeys.as_mut().unwrap().floors[0]
                .props
                .push(PropSlot {
                    role: PropRole::Shelf,
                    point: p,
                    facing,
                });
            assert!(survey(&blocked).beds.is_empty());
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            floor
                .edges
                .push(FloorEdge::new(head, p, FloorEdgeKind::Door { anchor: p }));
            assert!(survey(&plan).beds.is_empty());
        }
    }
}

#[test]
fn a_bed_cannot_block_the_only_way_to_the_far_room() {
    let mut plan = room(BuildingKind::Apartment, 1, 2, 5);
    let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
    floor.props[2].role = PropRole::Cot;
    for cell in &mut floor.cells {
        if cell.kind != Cell::Door {
            cell.kind = Cell::Room(RoomKind::Rest);
        }
    }
    assert_eq!(plan.fitted_services(1, 77, 300).beds.len(), 1);
    let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
    floor
        .cells
        .iter_mut()
        .find(|c| c.point == Point::new(-49, 84))
        .unwrap()
        .kind = Cell::Wall;
    assert!(plan.fitted_services(1, 77, 300).beds.is_empty());
}

#[test]
fn a_foldout_uses_a_spare_bay_without_moving_walls_or_stealing_the_family_table() {
    use PropRole::{Chair, Cot, Lamp, Shelf, Table};
    for (kind, level) in [
        (BuildingKind::House, 0),
        (BuildingKind::Shop, 2),
        (BuildingKind::Apartment, 8),
    ] {
        for facing in 0..4 {
            for spill in [false, true] {
                let mut plan = room(kind, level, facing, 7);
                let f = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
                let row: Vec<_> = f.props.iter().map(|s| s.point).collect();
                let (dx, dy) = SIDES[usize::from(facing)];
                let cell =
                    |i: usize, depth: i32| Point::new(row[i].x + depth * dx, row[i].y + depth * dy);
                for (i, role) in [
                    Lamp,
                    Lamp,
                    Cot,
                    Table,
                    Chair,
                    Lamp,
                    if spill { Chair } else { Shelf },
                ]
                .into_iter()
                .enumerate()
                {
                    f.props[i].role = role;
                    for d in 0..=2 {
                        let c = f.cells.iter_mut().find(|c| c.point == cell(i, d)).unwrap();
                        if c.kind != Cell::Door {
                            c.kind = if i == 2 && d == 2 {
                                // The only route between the front and back is beside the cot.
                                Cell::Wall
                            } else if spill && i > 2 {
                                Cell::Room(RoomKind::Living)
                            } else {
                                Cell::Room(RoomKind::Rest)
                            };
                        }
                    }
                }
                let before = f.clone();
                let fit = plan.fitted_services(level, 77, 300);
                let side = WorkingSide {
                    at: StoreyPosition {
                        point: row[6],
                        level,
                    },
                    approach: cell(6, 1),
                    facing,
                };
                assert_eq!(
                    fit.beds,
                    [BedInstallation {
                        side,
                        overhead: (!spill).then_some(side)
                    }]
                );
                if !spill {
                    let mut rotated = plan.clone();
                    rotated.resolved_storeys.as_mut().unwrap().floors[0].props[6].facing =
                        (facing + 2) % 4;
                    assert_eq!(rotated.fitted_services(level, 77, 300).beds, fit.beds);
                }
                assert_eq!(plan.resolved_storeys.as_ref().unwrap().floors[0], before);
                let beds = |plan: &BuildingPlan| {
                    let root = plan.resolved_storeys.as_ref().unwrap();
                    ServiceFloor::new(plan, root, &root.floors[0]).bed_places(77, 300)
                };
                assert_eq!(beds(&plan), [fit.beds[0].side]);
                if spill {
                    assert_eq!(fit.dining.len(), 1);
                    assert_eq!(fit.dining[0].table(), Some(row[3]));
                    assert_eq!(fit.dining[0].side.at.point, row[4]);
                    assert!(
                        fit.slots
                            .iter()
                            .any(|s| s.kind == FixtureKind::Bed && s.room == RoomKind::Living)
                    );
                }
                plan.resolved_storeys.as_mut().unwrap().floors[0]
                    .props
                    .reverse();
                assert_eq!(plan.fitted_services(level, 77, 300), fit);
                // A spare bay must belong to the same lease.
                if spill {
                    plan.dwellings[0]
                        .cells
                        .retain(|&q| q != row[6] && q != cell(6, 1));
                    assert!(beds(&plan).is_empty());
                }
            }
        }
    }
}
