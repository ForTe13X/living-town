use std::collections::BTreeSet;

use worldgen::{
    BuildingKind, Point, PropRole, Terrain,
    regional::{
        HOTEL_ESCALATOR_REGION_GENERATOR_VERSION, RegionalWorld, TractParcel, TractParcelKind,
        VOCATIONAL_STUDIO_REGION_GENERATOR_VERSION, VocationalDisplacedUse, VocationalProgram,
        VocationalRoom,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn within(p: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&p.x) && (min.y..max.y).contains(&p.y)
}

fn shift(p: Point, [x, y]: [i32; 2]) -> Point {
    Point::new(p.x + x, p.y + y)
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn compare_parcels(old: &[TractParcel], now: &[TractParcel], world: &RegionalWorld) {
    assert_eq!(old.len(), now.len());
    for (before, after) in old.iter().zip(now) {
        if world.vocational_site(after.id).is_none() {
            assert_eq!(before, after);
        } else {
            assert_eq!(before.id, after.id);
            assert_eq!(before.kind, TractParcelKind::Service);
            assert_eq!(after.kind, before.kind);
            assert_eq!((before.min, before.max), (after.min, after.max));
            assert_eq!(before.approach, after.approach);
            assert_eq!(before.forward, after.forward);
            assert_eq!(before.donor, after.donor);
        }
    }
}

#[test]
fn vocational_parcels_keep_other_civic_uses_and_sign_physical_workstations() {
    let mut programs = BTreeSet::new();
    let mut orientations = BTreeSet::new();
    let mut seen_tract = false;
    let mut seen_urban = false;
    for seed in [42, 731, 702, 708] {
        let old =
            RegionalWorld::with_version(seed, HOTEL_ESCALATOR_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, VOCATIONAL_STUDIO_REGION_GENERATOR_VERSION).unwrap();
        assert!(old.vocational_sites().next().is_none());
        assert!(old.public_venues().eq(world.public_venues()));
        assert_eq!(old.civic_sites(), world.civic_sites());
        assert_eq!(
            old.settlement_tracts().len(),
            world.settlement_tracts().len()
        );
        assert_eq!(old.urban_districts().len(), world.urban_districts().len());
        for (before, after) in old
            .settlement_tracts()
            .iter()
            .zip(world.settlement_tracts())
        {
            assert_eq!(before.id, after.id);
            assert_eq!(before.blocks, after.blocks);
            assert_eq!(before.park, after.park);
            assert_eq!(before.compounds(), after.compounds());
            assert_eq!(before.residential_drives(), after.residential_drives());
            compare_parcels(&before.parcels, &after.parcels, &world);
        }
        for (before, after) in old.urban_districts().iter().zip(world.urban_districts()) {
            assert_eq!(before.id, after.id);
            assert_eq!(before.blocks, after.blocks);
            assert_eq!(before.accesses, after.accesses);
            assert!(before.parks().eq(after.parks()));
            compare_parcels(&before.parcels, &after.parcels, &world);
        }
        if old.neighborhood_halls().next().is_some() {
            assert!(world.neighborhood_halls().next().is_some());
        }
        for hall in old.neighborhood_halls() {
            if world.vocational_site(hall.entrance).is_none() {
                assert_eq!(world.neighborhood_hall(hall.entrance), Some(hall));
                assert_eq!(
                    old.neighborhood_forecourt(hall.entrance),
                    world.neighborhood_forecourt(hall.entrance)
                );
            }
        }
        let mut settlements = BTreeSet::new();
        let mut types = BTreeSet::new();
        for site in world.vocational_sites() {
            let tract = world.settlement_tract_at(site.entrance);
            let district = world.urban_district_at(site.entrance);
            let (settlement, parcels) = tract
                .map(|site| (site.settlement, &site.parcels))
                .or_else(|| district.map(|site| (site.settlement, &site.parcels)))
                .unwrap();
            assert!(settlements.insert(settlement));
            assert!(types.insert(site.program));
            let parcel = parcels.iter().find(|p| p.id == site.entrance).unwrap();
            let plan = parcel.plan().unwrap();
            assert_eq!(plan.kind, BuildingKind::Civic);
            assert_eq!(plan.storeys, 1);
            assert_eq!(site.approach, parcel.approach);
            assert_eq!(site.forward, parcel.forward);
            assert_eq!(world.vocational_site(site.entrance), Some(site));
            assert!(world.neighborhood_hall(site.entrance).is_none());
            assert!(world.neighborhood_forecourt(site.entrance).is_none());
            assert_eq!(
                old.neighborhood_hall(site.entrance).is_some(),
                site.displaced == VocationalDisplacedUse::MunicipalHall
            );
            assert!(within(
                Point::new(site.min.x - 1, site.min.y - 1),
                parcel.min,
                parcel.max
            ));
            assert!(within(site.max, parcel.min, parcel.max));
            for x in site.min.x - 1..=site.max.x {
                for y in site.min.y - 1..=site.max.y {
                    let p = Point::new(x, y);
                    assert!(world.urban_verge_plant_at(p).is_none());
                    assert!(!world.atlas().sample(p).unwrap().water);
                    if within(p, site.min, site.max) {
                        assert!(!world.parking_pavement_at(p));
                        assert_eq!(world.building_id_at(p), Some(site.entrance));
                    } else if world.parking_pavement_at(p) {
                        assert_eq!(world.tile(p), old.tile(p));
                        assert!(world.tile(p).feature.is_none());
                    }
                }
            }
            let grades: Vec<_> = plan
                .tiles
                .iter()
                .map(|&p| world.atlas().sample(p).unwrap().elevation_m)
                .collect();
            assert!(grades.iter().max().unwrap() - grades.iter().min().unwrap() <= 1);
            assert_eq!(site.street_to_door.last(), Some(&site.entrance));
            assert_eq!(
                site.street_to_door.iter().rev().nth(1),
                Some(&site.approach)
            );
            assert_eq!(world.tile(site.street_to_door[0]).terrain, Terrain::Road);
            for &p in &site.street_to_door[1..site.street_to_door.len() - 1] {
                assert_eq!(world.tile(p).terrain, Terrain::Pavement);
                assert_eq!(world.tile(p), old.tile(p));
            }
            assert!(
                site.street_to_door
                    .windows(2)
                    .all(|pair| shift(pair[0], site.forward) == pair[1])
            );
            let storeys = plan.resolved_storeys.as_ref().unwrap();
            let floor = storeys.floor(0).unwrap();
            assert_eq!(floor.cell(site.workshop_door), Some(FloorCellKind::Door));
            assert!(floor.props.iter().all(|p| p.point != site.workshop_door));
            let reachable = storeys.reachable_cells(grade(site.entrance), |_| true);
            let closed_workshop =
                storeys.reachable_cells(grade(site.entrance), |p| p.point != site.workshop_door);
            let mut contacts = BTreeSet::new();
            for fixture in [site.instructor, site.reception, site.stock]
                .into_iter()
                .chain(site.wheels.iter().chain(&site.wash).copied())
            {
                assert!(contacts.insert(fixture.contact));
                assert!(reachable.contains(&grade(fixture.contact)));
                assert_eq!(
                    shift(fixture.at, DIRECTIONS[usize::from(fixture.facing)]),
                    fixture.contact
                );
                assert!(
                    floor
                        .props
                        .iter()
                        .any(|slot| slot.point == fixture.at && slot.facing == fixture.facing)
                );
            }
            assert_eq!(
                site.room(site.instructor.at),
                Some(VocationalRoom::Workshop)
            );
            assert!(closed_workshop.contains(&grade(site.reception.contact)));
            assert!(!closed_workshop.contains(&grade(site.instructor.contact)));
            for wheel in &site.wheels {
                assert!(
                    floor
                        .props
                        .iter()
                        .any(|slot| slot.point == wheel.at && slot.role == PropRole::Table)
                );
            }
            assert_eq!(site.board.facing, site.forward);
            let middle = Point::new(
                (site.board.first.x + site.board.last.x) / 2,
                (site.board.first.y + site.board.last.y) / 2,
            );
            for point in [site.board.first, middle, site.board.last] {
                assert_eq!(floor.cell(point), Some(FloorCellKind::Wall));
                let contact = shift(point, site.board.facing);
                assert_eq!(site.room(contact), Some(VocationalRoom::Workshop));
                assert!(reachable.contains(&grade(contact)));
            }
            let workshop_cells = floor
                .cells
                .iter()
                .filter(|cell| site.room(cell.point) == Some(VocationalRoom::Workshop))
                .count();
            if site.program == VocationalProgram::TeachingStudio {
                assert_eq!(workshop_cells, 104);
                assert_eq!(site.wheels.len(), 4);
                assert_eq!(site.wash.len(), 3);
                assert!(closed_workshop.contains(&grade(site.washroom_door.unwrap())));
            } else {
                assert!(workshop_cells >= 36);
                assert_eq!(site.wheels.len(), 2);
                assert_eq!(site.wash.len(), 1);
                assert!(site.washroom_door.is_none());
            }
            programs.insert(site.program);
            orientations.insert(site.forward);
            seen_tract |= tract.is_some();
            seen_urban |= district.is_some();
            eprintln!(
                "seed {seed}: {:?} {:?}, entrance {:?}, {:?}, plate {:?}..{:?}, classroom {workshop_cells}, street {:?}, workshop {:?}, instructor {:?}, wheels {:?}, wash {:?}, displaced {:?}",
                site.program,
                district.map(|site| site.id),
                site.entrance,
                site.forward,
                site.min,
                site.max,
                site.street_to_door[0],
                site.workshop_door,
                site.instructor,
                site.wheels,
                site.wash,
                site.displaced,
            );
        }
    }
    assert_eq!(programs.len(), 2);
    assert!(orientations.len() >= 2 && seen_tract && seen_urban);
}
