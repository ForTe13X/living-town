use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    Point, PropSlot, RoomKind,
    regional::{
        BANK_PUBLIC_HALL_REGION_GENERATOR_VERSION as VERSION, BankHallZone, BankProgram,
        RegionalWorld,
    },
    storeys::FloorCellKind,
};

fn front(slot: PropSlot) -> Point {
    let [dx, dy] = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(slot.facing)];
    Point::new(slot.point.x + dx, slot.point.y + dy)
}

#[test]
fn bank_halls_follow_public_contacts_and_preserve_the_underlying_branches() {
    use BankHallZone::{Entry, Queue, SelfService, Teller, Waiting};

    let mut programs = BTreeSet::new();
    for seed in [42, 191, 170219] {
        let previous = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        assert!(previous.bank_branches().eq(current.bank_branches()));
        assert!(
            previous
                .catalogued_parking_bays()
                .eq(current.catalogued_parking_bays())
        );
        for branch in current.bank_branches() {
            let id = branch.building;
            assert!(previous.bank_hall(id).is_none());
            let hall = current.bank_hall(id).expect("signed public hall");
            let building = current.public_venues().find(|b| b.id == id).unwrap();
            assert_eq!(
                previous.public_venues().find(|b| b.id == id),
                Some(building)
            );
            let floor = building
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(branch.level)
                .unwrap();
            let forms = branch
                .counter_run
                .iter()
                .find(|slot| slot.point != branch.teller.point)
                .unwrap();
            assert_eq!(hall.forms, *forms);
            assert_eq!(hall.route_to_forms.first(), Some(&branch.entrance));
            assert_eq!(hall.route_to_forms.last(), Some(&front(*forms)));
            assert_eq!(hall.route_to_teller.first(), Some(&front(*forms)));
            assert_eq!(hall.route_to_teller.last(), Some(&branch.customer));
            assert_eq!(hall.zone(branch.customer), Some(Teller));
            assert!(!hall.contains_public(branch.clerk));
            let [dx, dy] = hall.inward;
            assert_eq!(
                hall.zone(Point::new(branch.entrance.x + dx, branch.entrance.y + dy)),
                Some(Entry)
            );

            for route in [&hall.route_to_forms, &hall.route_to_teller] {
                for &p in route {
                    assert_ne!(p, branch.clerk);
                    assert!(p == branch.entrance || hall.contains_public(p));
                    assert!(p == branch.entrance || hall.zone(p).is_some());
                    assert!(!current.ground_detail_blocks_at(p));
                    assert!(floor.props.iter().all(|prop| prop.point != p));
                }
                for step in route.windows(2) {
                    let [a, b] = [step[0], step[1]];
                    assert_eq!(a.x.abs_diff(b.x) + a.y.abs_diff(b.y), 1);
                    assert!(!branch.queue_blocks(a, b));
                    assert!(floor.edge_between(a, b).is_none());
                }
            }
            for prop in branch
                .counter_run
                .iter()
                .chain(&branch.waiting)
                .chain(&branch.public_counter)
            {
                assert!(hall.contains_public(prop.point));
                assert!(hall.zone(prop.point).is_none());
            }

            let mut chunks = BTreeMap::new();
            let mut zones = BTreeMap::new();
            for (point, zone) in hall.zones() {
                *zones.entry(zone).or_insert(0) += 1;
                assert_eq!(hall.zone(point), Some(zone));
                assert!(hall.contains_public(point));
                assert_eq!(
                    floor.cell(point),
                    Some(FloorCellKind::Room(RoomKind::Service))
                );
                let tile = current.tile(point);
                assert_eq!(previous.tile(point), tile);
                assert_eq!(
                    chunks
                        .entry(point.chunk())
                        .or_insert_with(|| current.chunk(point.chunk()))
                        .tile(point),
                    Some(tile)
                );
            }
            for zone in [Entry, Queue, Teller, Waiting] {
                assert!(
                    zones.contains_key(&zone),
                    "seed {seed}, {id:?}, {:?}, {zones:?}",
                    branch.program
                );
            }
            assert_eq!(
                zones.contains_key(&SelfService),
                branch.program == BankProgram::TellerTerminal
            );
            programs.insert(branch.program);
            println!(
                "seed {seed}, {id:?}, {:?}: {zones:?}; forms/teller paths {}/{}",
                branch.program,
                hall.route_to_forms.len(),
                hall.route_to_teller.len()
            );
        }
    }
    assert_eq!(
        programs,
        BTreeSet::from([
            BankProgram::Compact,
            BankProgram::OfficeBonsai,
            BankProgram::TellerTerminal
        ])
    );
}
