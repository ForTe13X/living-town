#[allow(unused_imports)]
use crate::common::venue_walk;

#[allow(unused_imports)]
use crate::common::neighborhood_cinema_visit;

use sandbox_world::{Sandbox, stock::ItemKind};
use venue_walk::{adjacent, walk};
use worldgen::{
    PropRole, RoomKind,
    regional::{CivicVenue, ROOM_FITOUT_REGION_GENERATOR_VERSION, RegionalWorld, SiteKind},
    storeys::FloorCellKind,
};

#[test]
fn banks_and_cinemas_fit_public_parcels_and_preserve_prior_worlds() {
    for seed in [42, 191, 57241] {
        let region = RegionalWorld::new(seed).unwrap();
        let mut counts = [0, 0];
        for building in region.public_venues() {
            let venue = building.civic_venue().unwrap();
            let f = building
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(0)
                .unwrap();
            let (index, rooms, role) = match venue {
                CivicVenue::Bank => (
                    0,
                    [RoomKind::Staff, RoomKind::Service, RoomKind::Storage],
                    PropRole::DepositBox,
                ),
                CivicVenue::Cinema => (
                    1,
                    [RoomKind::Reading, RoomKind::Meeting, RoomKind::Bath],
                    PropRole::CinemaScreen,
                ),
            };
            counts[index] += 1;
            assert!(
                rooms
                    .into_iter()
                    .all(|kind| f.cells.iter().any(|c| c.kind == FloorCellKind::Room(kind)))
            );
            assert!(f.props.iter().any(|s| s.role == role));
            assert!(
                f.cells
                    .iter()
                    .filter(|c| c.kind == FloorCellKind::Door)
                    .count()
                    >= 3
            );
            assert!(f.props.windows(2).all(|s| s[0].point < s[1].point));
            let halls = worldgen::regional::venue::auditoriums(building);
            assert!(f.props.iter().all(|s| {
                if let Some(route) = halls
                    .as_ref()
                    .and_then(|h| h.iter().find_map(|a| a.row_access(s.point)))
                {
                    return route.first().is_some_and(|p| {
                        f.cell(*p) == f.cell(s.point) && !f.props.iter().any(|t| t.point == *p)
                    });
                }
                adjacent(s.point).iter().any(|p| {
                    f.cell(*p) == f.cell(s.point) && !f.props.iter().any(|t| t.point == *p)
                })
            }));
        }
        eprintln!("seed {seed}: banks={} cinemas={}", counts[0], counts[1]);
        assert!(counts.into_iter().all(|n| n > 0));
    }
    let archived = RegionalWorld::with_version(42, ROOM_FITOUT_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(archived.public_venues().count(), 0);
}

#[test]
fn bank_drawer_holds_a_real_deposit_through_an_occupied_shift_and_cold_reload() {
    let mut world = Sandbox::new_site_visit(191, SiteKind::Bank).unwrap();
    let floor = world
        .active_building_plan()
        .unwrap()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap()
        .clone();
    let counter = world
        .stock_within_reach()
        .into_iter()
        .find(|s| s.room == RoomKind::Service)
        .unwrap();
    let item = counter.stacks[0].item;
    assert!(matches!(
        item,
        ItemKind::Pencil | ItemKind::CoinRoll | ItemKind::DepositSlip
    ));
    assert!(world.take_item(counter.at, item));
    let locker = world
        .active_stock()
        .into_iter()
        .find(|s| s.role == PropRole::DepositBox)
        .unwrap();
    assert!(locker.stacks.is_empty());
    assert!(!world.put_item(locker.at, item));
    let stand = adjacent(locker.at.point)
        .into_iter()
        .find(|p| {
            floor.cell(*p) == Some(FloorCellKind::Room(RoomKind::Storage)) && world.is_walkable(*p)
        })
        .unwrap();
    walk(&mut world, &floor, stand);
    assert!(world.put_item(locker.at, item));
    assert!(world.inventory().is_empty());
    for _ in 0..90 {
        world.advance_inhabitants();
    }
    let staff = world.inhabitants();
    for name in [
        "Bank teller",
        "Branch officer",
        "Branch assistant",
        "Bank customer",
    ] {
        assert!(staff.iter().any(|p| p.occupation == name), "{staff:?}");
    }
    let mut resumed = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(resumed.active_stock(), world.active_stock());
    assert!(resumed.take_item(locker.at, item));
    assert!(!resumed.take_item(locker.at, item));
    assert_eq!(resumed.inventory()[0].quantity, 1);
}

#[test]
fn a_seated_patron_survives_an_early_save_in_both_public_venues() {
    for venue in [SiteKind::Bank, SiteKind::Cinema] {
        let mut world = Sandbox::new_site_visit(42, venue).unwrap();
        for _ in 0..14 {
            world.advance_inhabitants();
        }
        assert!(world.inhabitants().iter().any(|r| r.seated_at.is_some()));
        let save = world.to_json().unwrap();
        let mut restored = Sandbox::from_json(&save).unwrap();
        assert_eq!(restored.to_json().unwrap(), save);
        for _ in 0..18 {
            world.advance_inhabitants();
            restored.advance_inhabitants();
        }
        assert_eq!(restored.inhabitants(), world.inhabitants());
    }
}

#[test]
fn picture_house_visit_starts_with_a_projectionist_and_a_working_print() {
    let region = RegionalWorld::with_version(191, 49).unwrap();
    let start = region.spawn();
    let mut world = Sandbox::from_region_at(region, start)
        .unwrap()
        .fresh_site_visit(SiteKind::Cinema)
        .unwrap();
    let print = world
        .stock_within_reach()
        .into_iter()
        .find(|s| s.stacks.iter().any(|i| i.item == ItemKind::FilmCan))
        .unwrap();
    assert_eq!(print.room, RoomKind::Meeting);
    assert!(world.take_item(print.at, ItemKind::FilmCan));
    let mut saw_viewer = false;
    for _ in 0..48 {
        world.advance_inhabitants();
        saw_viewer |= world
            .inhabitants()
            .iter()
            .any(|p| p.occupation == "Cinema patron" && p.seated_at.is_some());
    }
    assert!(saw_viewer);
    let restored = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(restored.inhabitants(), world.inhabitants());
    let staff = world.inhabitants();
    for name in ["Projectionist", "Box office attendant", "Usher"] {
        assert!(staff.iter().any(|p| p.occupation == name), "{staff:?}");
    }
}

#[test]
fn neighborhood_cinema_admits_patrons_and_retains_reel_custody_between_storeys() {
    for seed in [42, 97] {
        let region = RegionalWorld::new(seed).unwrap();
        neighborhood_cinema_visit::visit(region, |_, _| {});
    }
}
