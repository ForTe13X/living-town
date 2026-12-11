//! Ordinary print offices preserve their original shops and share one fit across the public queries.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        CIVIC_CROSSING_REGION_GENERATOR_VERSION, LIBRARY_PRINT_REGION_GENERATOR_VERSION,
        LibraryPrintLayout, LibraryPrintRoom, PrintAmenityKind, PrintFixtureKind, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorPlan},
};

const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[test]
fn library_print_rooms_fit_both_layouts_on_ordinary_signed_streets() {
    let mut layouts = BTreeSet::new();
    for seed in [42, 731] {
        let world = RegionalWorld::with_version(seed, LIBRARY_PRINT_REGION_GENERATOR_VERSION)
            .expect("ordinary v190 seed");
        let mut libraries = BTreeSet::new();
        let mut sample = BTreeMap::new();
        for site in world.library_print_rooms() {
            assert!(
                libraries.insert(site.library),
                "{seed} duplicated a library"
            );
            layouts.insert(site.layout);
            sample.entry(site.layout).or_insert(site);
            assert_eq!(world.library_print_room(site.entrance), Some(site));
            check_routes(&world, site);
        }
        println!("{seed}: {} library print rooms", libraries.len());
        assert!(!libraries.is_empty(), "no print rooms on seed {seed}");
        for site in sample.into_values() {
            check_print_floor(&world, site, &plan_at(&world, site.entrance));
        }
        let captured = if seed == 42 {
            Point::new(-112684, -292162)
        } else {
            Point::new(-110756, 291503)
        };
        let site = world.library_print_room(captured).unwrap();
        check_print_floor(&world, site, &plan_at(&world, site.entrance));
        assert_eq!(site.amenities.len(), if seed == 42 { 5 } else { 3 });
    }
    assert_eq!(
        layouts,
        BTreeSet::from([LibraryPrintLayout::Compact, LibraryPrintLayout::Wide])
    );
}

#[test]
fn replacing_one_shop_room_plan_preserves_its_shell_and_other_chunk_buildings() {
    let seed = 42;
    let old = RegionalWorld::with_version(seed, CIVIC_CROSSING_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::with_version(seed, LIBRARY_PRINT_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(old.library_print_rooms().count(), 0);
    let site = new.library_print_rooms().next().unwrap();
    let original = plan_at(&old, site.entrance);
    let changed = plan_at(&new, site.entrance);
    assert_eq!(new.library_print_room(site.entrance), Some(site));
    assert!(old.library_print_room(site.entrance).is_none());
    assert_eq!(original.tiles, changed.tiles);
    assert_eq!(original.door, changed.door);
    assert_eq!(original.supply, changed.supply);
    assert_eq!(original.storeys, changed.storeys);
    assert_eq!(original.dwellings, changed.dwellings);
    assert_ne!(original.room_tiles, changed.room_tiles);
    assert_eq!(old.civic_sites(), new.civic_sites());

    let chunks: BTreeSet<_> = original.tiles.iter().map(|p| p.chunk()).collect();
    for chunk in chunks.into_iter().rev() {
        let old_chunk = old.chunk(chunk);
        let new_chunk = new.chunk(chunk);
        let before: BTreeMap<_, _> = old
            .buildings_in_chunk(chunk)
            .into_iter()
            .map(|plan| (plan.id, plan))
            .collect();
        let after: BTreeMap<_, _> = new
            .buildings_in_chunk(chunk)
            .into_iter()
            .map(|plan| (plan.id, plan))
            .collect();
        assert!(before.keys().eq(after.keys()));
        for (id, plan) in &after {
            if new.library_print_room(*id).is_none() {
                assert_eq!(plan, &before[id]);
            }
        }
        assert_eq!(after[&site.entrance], changed);
        for point in original
            .tiles
            .iter()
            .copied()
            .filter(|p| p.chunk() == chunk)
        {
            assert_eq!(old_chunk.tile(point), new_chunk.tile(point));
            assert_eq!(new_chunk.tile(point), Some(new.tile(point)));
            assert_eq!(new.building_id_at(point), Some(site.entrance));
        }
    }
    for &outdoors in site
        .approach_from_street
        .iter()
        .chain(&site.road_to_library)
    {
        assert_eq!(old.tile(outdoors), new.tile(outdoors));
    }
}

fn plan_at(world: &RegionalWorld, entrance: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(entrance.chunk())
        .into_iter()
        .find(|building| building.id == entrance)
        .unwrap()
}

fn check_routes(world: &RegionalWorld, site: &LibraryPrintRoom) {
    let zone = world.civic_frontage_at(site.entrance).unwrap();
    assert_eq!(zone.entrance, site.library);
    assert_eq!(zone.road_route, site.road_to_library);
    assert!((1..=150).contains(&zone.metres));
    assert_eq!(site.approach_from_street.first(), Some(&zone.street));
    assert_eq!(site.approach_from_street.last(), Some(&site.entrance));
    let library = world
        .civic_sites()
        .iter()
        .find(|b| b.id == site.library)
        .unwrap();
    assert!(library.recreation().is_none());
    assert_eq!(site.road_to_library.last(), Some(&library.access));

    for edge in site
        .approach_from_street
        .windows(2)
        .chain(site.road_to_library.windows(2))
    {
        assert_eq!(
            edge[0].x.abs_diff(edge[1].x) + edge[0].y.abs_diff(edge[1].y),
            1
        );
        let a = world.atlas().sample(edge[0]).unwrap();
        let b = world.atlas().sample(edge[1]).unwrap();
        assert!(a.elevation_m.abs_diff(b.elevation_m) <= 1);
    }
    for &p in &site.road_to_library {
        let tile = world.tile(p);
        assert!(matches!(tile.terrain, Terrain::Road | Terrain::Bridge));
        assert!(tile.feature.is_none());
    }
}

fn check_print_floor(world: &RegionalWorld, site: &LibraryPrintRoom, plan: &BuildingPlan) {
    assert_eq!(plan.kind, BuildingKind::Shop);
    assert_eq!(plan.storeys, 1);
    assert!(plan.dwellings.is_empty());
    let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    assert_eq!(floor.cell(site.production_door), Some(FloorCellKind::Door));
    assert_eq!(
        world.tile(site.production_door).feature,
        Some(Feature::Door)
    );
    let public = reach(floor, site.entrance, Some(site.production_door));
    let all = reach(floor, site.entrance, None);
    let mut anchors_and_contacts = BTreeSet::new();
    for kind in [
        PrintFixtureKind::Intake,
        PrintFixtureKind::Press,
        PrintFixtureKind::Output,
        PrintFixtureKind::Supply,
    ] {
        let fixture = site.fixture(kind).unwrap();
        assert!(anchors_and_contacts.insert(fixture.at));
        assert!(anchors_and_contacts.insert(fixture.approach));
        let (dx, dy) = STEPS[usize::from(fixture.facing)];
        assert_eq!(
            fixture.approach,
            Point::new(fixture.at.x + dx, fixture.at.y + dy)
        );
        assert!(world.ground_detail_blocks_at(fixture.at));
        assert!(!world.ground_detail_blocks_at(fixture.approach));
        assert!(all.contains(&fixture.approach));
        let public_use = matches!(kind, PrintFixtureKind::Intake | PrintFixtureKind::Output);
        assert_eq!(public.contains(&fixture.approach), public_use);
        let room = if public_use {
            RoomKind::Reception
        } else {
            RoomKind::Staff
        };
        assert_eq!(floor.cell(fixture.at), Some(FloorCellKind::Room(room)));
        assert_eq!(
            floor.cell(fixture.approach),
            Some(FloorCellKind::Room(room))
        );
        let role = match kind {
            PrintFixtureKind::Intake => PropRole::Counter,
            PrintFixtureKind::Press => PropRole::Table,
            PrintFixtureKind::Output | PrintFixtureKind::Supply => PropRole::Shelf,
        };
        let prop = floor
            .props
            .iter()
            .find(|slot| slot.point == fixture.at)
            .unwrap();
        assert_eq!(prop.role, role);
        assert_eq!(prop.facing, fixture.facing);
    }
    let mut kinds = BTreeSet::new();
    for amenity in &site.amenities {
        assert!(kinds.insert(amenity.kind));
        assert!(anchors_and_contacts.insert(amenity.at));
        assert!(anchors_and_contacts.insert(amenity.approach));
        let (dx, dy) = STEPS[usize::from(amenity.facing)];
        assert_eq!(
            amenity.approach,
            Point::new(amenity.at.x + dx, amenity.at.y + dy)
        );
        let wall = Point::new(amenity.at.x - dx, amenity.at.y - dy);
        assert_eq!(floor.cell(wall), Some(FloorCellKind::Wall));
        assert!(world.ground_detail_blocks_at(amenity.at));
        assert!(!world.ground_detail_blocks_at(amenity.approach));
        assert!(public.contains(&amenity.approach));
        let room = if matches!(
            amenity.kind,
            PrintAmenityKind::Washbasin | PrintAmenityKind::Toilet
        ) {
            RoomKind::Bath
        } else {
            assert!(amenity.at.x.abs_diff(site.entrance.x) > 1);
            assert!(amenity.approach.x.abs_diff(site.entrance.x) > 1);
            RoomKind::Reception
        };
        assert_eq!(floor.cell(amenity.at), Some(FloorCellKind::Room(room)));
        assert_eq!(
            floor.cell(amenity.approach),
            Some(FloorCellKind::Room(room))
        );
        assert!(
            floor
                .props
                .iter()
                .any(|prop| prop.point == amenity.at && prop.facing == amenity.facing)
        );
    }
    assert_eq!(
        kinds.contains(&PrintAmenityKind::Washbasin),
        kinds.contains(&PrintAmenityKind::Toilet)
    );
}

fn reach(floor: &FloorPlan, start: Point, excluded: Option<Point>) -> BTreeSet<Point> {
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let mut reached = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(point) = pending.pop_front() {
        for (dx, dy) in STEPS {
            let next = Point::new(point.x + dx, point.y + dy);
            if Some(next) != excluded
                && floor.cell(next).is_some_and(FloorCellKind::walkable)
                && !occupied.contains(&next)
                && reached.insert(next)
            {
                pending.push_back(next);
            }
        }
    }
    reached
}
