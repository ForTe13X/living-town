use super::*;
use crate::{
    regional::CORNER_RECEIVING_REGION_GENERATOR_VERSION,
    storeys::{DwellingPlan, FloorCell, FloorEdge, StoreyPosition},
};

fn rotated((x, y): (i32, i32), turn: u8) -> Point {
    let (x, y) = match turn {
        0 => (x, y),
        1 => (-y, x),
        2 => (-x, -y),
        _ => (y, -x),
    };
    Point::new(24 + x, -25 + y)
}

fn fixture_room(
    kind: RoomKind,
    (width, depth): (i32, i32),
    turn: u8,
    level: i8,
    notched: bool,
) -> BuildingPlan {
    let at = |x, y| rotated((x, y), turn);
    let door = at(0, 1);
    let mut cells = Vec::new();
    let mut unit = Vec::new();
    for y in 0..=depth + 1 {
        for x in 0..=width + 1 {
            let point = at(x, y);
            let exterior = x == 0 || y == 0 || x == width + 1 || y == depth + 1;
            let kind = if point == door {
                FloorCellKind::Door
            } else if exterior || notched && x == width && y == depth {
                FloorCellKind::Wall
            } else {
                unit.push(point);
                FloorCellKind::Room(kind)
            };
            cells.push(FloorCell { point, kind });
        }
    }
    cells.sort_unstable_by_key(|cell| cell.point);
    unit.sort_unstable();
    let props = if kind == RoomKind::Rest {
        vec![crate::PropSlot {
            point: at(2, 1),
            role: PropRole::Cot,
            facing: (2 + turn) % 4,
        }]
    } else {
        Vec::new()
    };
    let mut edges: Vec<_> = unit
        .iter()
        .flat_map(|&point| {
            let cells = &cells;
            neighbors(point).into_iter().filter_map(move |wall| {
                let index = cells.binary_search_by_key(&wall, |cell| cell.point).ok()?;
                (cells[index].kind == FloorCellKind::Wall).then(|| {
                    let kind = if point == at(1, 1) && wall == at(1, 0) {
                        FloorEdgeKind::Window
                    } else {
                        FloorEdgeKind::Wall
                    };
                    FloorEdge::new(point, wall, kind)
                })
            })
        })
        .collect();
    edges.sort_unstable();
    let floor = FloorPlan {
        level,
        cells,
        props: props.clone(),
        edges,
    };
    let tiles = floor.cells.iter().map(|cell| cell.point).collect();
    let room_tiles = unit.iter().map(|&point| (point, kind)).collect();
    BuildingPlan {
        id: door,
        door,
        supply: at(-2, 1),
        kind: BuildingKind::House,
        storeys: 1,
        tiles,
        room_tiles,
        props,
        dwellings: vec![DwellingPlan {
            entrance: StoreyPosition { point: door, level },
            cells: unit,
        }],
        detached_family: None,
        storefront: None,
        resolved_storeys: Some(Box::new(BuildingStoreys {
            id: door,
            floors: vec![floor],
            stairs: Vec::new(),
            upper_home: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            lodging: Default::default(),
            seating: Default::default(),
        })),
    }
}

fn groups(building: &BuildingPlan, seed: u64) -> Vec<DomesticRoom> {
    let levels = building.resolved_storeys.as_deref().unwrap();
    fit_floor(
        seed,
        DOMESTIC_ROOM_REGION_GENERATOR_VERSION,
        building,
        levels,
        &levels.floors[0],
    )
}

fn assert_clear_group(building: &BuildingPlan, fit: &DomesticRoom, kind: RoomKind) {
    let floor = &building.resolved_storeys.as_ref().unwrap().floors[0];
    let mut occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let mut claimed = BTreeSet::new();
    for fixture in &fit.fixtures {
        for &point in &fixture.footprint {
            assert_eq!(floor.cell(point), Some(FloorCellKind::Room(kind)));
            assert!(claimed.insert(point));
            if !fixture.reused {
                assert!(occupied.insert(point));
            }
        }
        if fixture.mount_height_dm.is_some() {
            assert!(fixture.footprint.is_empty());
            let back = step(fixture.point, fixture.facing + 2);
            assert_ne!(
                floor
                    .edge_between(fixture.point, back)
                    .map(|edge| edge.kind),
                Some(FloorEdgeKind::Window)
            );
            assert_eq!(floor.cell(back), Some(FloorCellKind::Wall));
        }
    }
    let reached = reachable(floor, building.door, &occupied);
    for point in fit.fixtures.iter().flat_map(|f| &f.working) {
        assert!(reached.contains(point), "{point:?} in {fit:?}");
    }
    let clean: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let before = reachable(floor, building.door, &clean);
    assert!(before.difference(&occupied).all(|p| reached.contains(p)));
}

#[test]
fn signed_bath_groups_choose_compact_shower_and_tub_without_breaking_the_room() {
    for turn in 0..4 {
        for level in [-2, 2] {
            for (size, expected) in [
                ((2, 2), DomesticRoomVariant::BathWash),
                ((3, 3), DomesticRoomVariant::BathShower),
                ((4, 4), DomesticRoomVariant::BathTub),
            ] {
                let building = fixture_room(RoomKind::Bath, size, turn, level, false);
                let fits = groups(&building, 83);
                assert_eq!(fits.len(), 1, "{size:?}, turn {turn}, level {level}");
                let fit = &fits[0];
                assert_eq!(fit.variant, expected, "turn {turn}, level {level}");
                assert_eq!(fits, groups(&building, 83));
                assert_clear_group(&building, fit, RoomKind::Bath);
                for role in [DomesticRole::Vanity, DomesticRole::Toilet] {
                    assert!(fit.fixtures.iter().any(|f| f.role == role));
                }
                if expected == DomesticRoomVariant::BathShower {
                    let shower = fit
                        .fixtures
                        .iter()
                        .find(|f| f.role == DomesticRole::Shower)
                        .unwrap();
                    let panel = fit
                        .fixtures
                        .iter()
                        .find(|f| f.role == DomesticRole::ShowerScreen)
                        .unwrap();
                    assert_eq!(
                        panel.screen_edge,
                        Some([shower.point, step(shower.point, shower.facing + 1)])
                    );
                    assert!(panel.footprint.is_empty());
                    assert!(!panel.screen_edge.unwrap().contains(&building.door));
                    assert!(!panel.screen_edge.unwrap().contains(&shower.working[0]));
                } else if expected == DomesticRoomVariant::BathTub {
                    let tub = fit
                        .fixtures
                        .iter()
                        .find(|f| f.role == DomesticRole::Tub)
                        .unwrap();
                    assert_eq!(tub.footprint, [tub.point, step(tub.point, tub.facing + 1)]);
                }
            }
        }
    }
}

#[test]
fn fitted_bedrooms_keep_the_bed_and_reachable_flanks_in_actual_room_cells() {
    for turn in 0..4 {
        for (size, notched) in [((2, 3), false), ((4, 4), true)] {
            let building = fixture_room(RoomKind::Rest, size, turn, 1, notched);
            let fits = groups(&building, 87);
            assert_eq!(fits.len(), 1);
            let fit = &fits[0];
            assert_eq!(
                fit.variant,
                if notched {
                    DomesticRoomVariant::BedroomFurnished
                } else {
                    DomesticRoomVariant::BedroomCompact
                }
            );
            let source = building.props[0];
            let bed = fit
                .fixtures
                .iter()
                .find(|f| f.role == DomesticRole::Bed)
                .unwrap();
            assert_eq!((bed.point, bed.facing), (source.point, source.facing));
            assert_eq!(bed.footprint, [source.point]);
            assert!(bed.reused);
            assert!(bed.working.contains(&step(source.point, source.facing)));
            assert!(bed.working.len() >= 2);
            assert_clear_group(&building, fit, RoomKind::Rest);
            assert_eq!(fits, groups(&building, 87));
        }
    }
}

#[test]
fn domestic_plan_metadata_keeps_existing_floor_and_archived_fingerprint() {
    let building = fixture_room(RoomKind::Bath, (4, 4), 3, 0, false);
    let mut archived = building.clone();
    let mut fitted = building.clone();
    fit(9, CORNER_RECEIVING_REGION_GENERATOR_VERSION, &mut archived);
    assert_eq!(building, archived);
    fit(9, DOMESTIC_ROOM_REGION_GENERATOR_VERSION, &mut fitted);
    assert_eq!(fitted.domestic_rooms(0).len(), 1);
    assert!(fitted.domestic_rooms(1).is_empty());
    let once = fitted.clone();
    fit(9, DOMESTIC_ROOM_REGION_GENERATOR_VERSION, &mut fitted);
    assert_eq!(once, fitted);
    let storeys = fitted.resolved_storeys.as_deref_mut().unwrap();
    storeys.domestic_rooms.clear();
    assert_eq!(fitted, archived);
}

#[test]
fn apertures_force_a_notched_bath_to_keep_the_complete_wash_pair() {
    let mut building = fixture_room(RoomKind::Bath, (4, 4), 0, 0, true);
    let levels = building.resolved_storeys.as_deref_mut().unwrap();
    let floor = &mut levels.floors[0];
    let protected = [
        FloorEdge::new(rotated((3, 1), 0), rotated((3, 0), 0), FloorEdgeKind::Wall),
        FloorEdge::new(rotated((4, 3), 0), rotated((5, 3), 0), FloorEdgeKind::Wall),
    ];
    for edge in &mut floor.edges {
        if !protected.contains(edge) {
            edge.kind = FloorEdgeKind::Window;
        }
    }
    let fittings = groups(&building, 83);
    assert_eq!(fittings[0].variant, DomesticRoomVariant::BathWash);
    assert_eq!(
        fittings[0]
            .fixtures
            .iter()
            .filter(|f| !f.footprint.is_empty())
            .count(),
        2
    );
    assert_clear_group(&building, &fittings[0], RoomKind::Bath);
}

#[test]
#[cfg(feature = "legacy-worldgen")]
fn generated_house_and_flat_preserve_archived_floor_and_operating_sides() {
    let current =
        crate::regional::RegionalWorld::with_version(42, DOMESTIC_ROOM_REGION_GENERATOR_VERSION)
            .unwrap();
    let archive =
        crate::regional::RegionalWorld::with_version(42, CORNER_RECEIVING_REGION_GENERATOR_VERSION)
            .unwrap();
    let building = |world: &crate::regional::RegionalWorld, id: Point| {
        world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)
            .unwrap()
    };
    for (id, variants) in [
        (
            Point::new(63138, -212120),
            vec![
                (0, DomesticRoomVariant::BathWash),
                (1, DomesticRoomVariant::BathTub),
                (1, DomesticRoomVariant::BedroomCompact),
            ],
        ),
        (
            Point::new(55842, -192381),
            vec![
                (0, DomesticRoomVariant::BathTub),
                (1, DomesticRoomVariant::BathShower),
            ],
        ),
        (
            Point::new(63114, -212303),
            vec![
                (1, DomesticRoomVariant::BedroomFurnished),
                (2, DomesticRoomVariant::BedroomCompact),
            ],
        ),
    ] {
        let plan = building(&current, id);
        let before = building(&archive, id);
        let mut structure = plan.clone();
        structure
            .resolved_storeys
            .as_deref_mut()
            .unwrap()
            .domestic_rooms
            .clear();
        assert_eq!(structure, before);
        for (level, variant) in variants {
            assert!(
                plan.domestic_rooms(level)
                    .iter()
                    .any(|room| room.variant == variant),
                "{id:?} level {level} {variant:?}"
            );
        }

        let levels = plan.resolved_storeys.as_deref().unwrap();
        for floor in &levels.floors {
            let groups = levels.domestic_rooms(floor.level);
            let mut occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
            let roles = groups.iter().flat_map(|room| &room.fixtures);
            for fixture in roles.clone() {
                for &point in &fixture.footprint {
                    if !fixture.reused {
                        assert!(occupied.insert(point));
                        if floor.level == 0 {
                            assert!(current.ground_detail_blocks_at(point));
                            assert!(!archive.ground_detail_blocks_at(point));
                            assert_eq!(current.tile(point), archive.tile(point));
                        }
                    }
                }
                if fixture.role == DomesticRole::Bed {
                    assert!(floor.props.iter().any(|slot| {
                        slot.role == PropRole::Cot
                            && slot.point == fixture.point
                            && slot.facing == fixture.facing
                    }));
                }
            }
            let reached: BTreeSet<_> = plan
                .dwellings
                .iter()
                .map(|unit| unit.entrance)
                .chain(
                    levels
                        .stairs
                        .iter()
                        .flat_map(|flight| [flight.lower, flight.upper]),
                )
                .chain(std::iter::once(StoreyPosition {
                    point: plan.door,
                    level: 0,
                }))
                .filter(|at| at.level == floor.level)
                .flat_map(|at| reachable(floor, at.point, &occupied))
                .collect();
            for &working in roles.flat_map(|fixture| &fixture.working) {
                assert!(
                    reached.contains(&working),
                    "{id:?} level {} {working:?}",
                    floor.level
                );
                assert!(!levels.domestic_blocks_at(floor.level, working));
            }
        }
    }
}

#[test]
fn bathroom_program_routes_and_finish_packages_follow_measured_layouts() {
    for (size, kind) in [
        ((2, 2), DomesticRoomVariant::BathWash),
        ((3, 3), DomesticRoomVariant::BathShower),
        ((4, 4), DomesticRoomVariant::BathTub),
    ] {
        let mut tiers = [false; 3];
        for (level, turn) in [(0, 0), (2, 1), (2, 2), (0, 3)] {
            let building = fixture_room(RoomKind::Bath, size, turn, level, false);
            let floor = &building.resolved_storeys.as_ref().unwrap().floors[0];
            for seed in [1, 83, 215, 916, 3401, 16817, 27128, 93489] {
                let mut fitted = building.clone();
                fit(
                    seed,
                    DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION,
                    &mut fitted,
                );
                let [room] = fitted.domestic_rooms(level) else {
                    panic!("fitted bath")
                };
                assert_eq!(room.variant, kind);
                let bath = room.bath.as_ref().expect("real signed threshold");
                tiers[bath.tier as usize] = true;
                assert_eq!(bath.threshold.door, building.door);
                assert_eq!(bath.threshold.outside, building.door);
                assert_eq!(bath.threshold.inside, step(building.door, (1 + turn) % 4));
                let cells = floor.room_region(room.anchor, |_| true);
                let zoned: BTreeSet<_> = bath
                    .zones
                    .iter()
                    .flat_map(|zone| zone.cells.iter().copied())
                    .collect();
                assert_eq!(cells, zoned);
                assert_eq!(
                    cells.len(),
                    bath.zones.iter().map(|zone| zone.cells.len()).sum()
                );
                for zone in [
                    BathZoneKind::Circulation,
                    BathZoneKind::Vanity,
                    BathZoneKind::Toilet,
                ] {
                    assert!(bath.zones.iter().any(|item| item.kind == zone));
                }
                assert_eq!(
                    bath.zones.iter().any(|zone| zone.kind == BathZoneKind::Wet),
                    kind != DomesticRoomVariant::BathWash
                );
                assert_eq!(
                    bath.routes.len(),
                    room.fixtures
                        .iter()
                        .map(|fixture| fixture.working.len())
                        .sum()
                );
                let solids: BTreeSet<_> = room
                    .fixtures
                    .iter()
                    .flat_map(|f| &f.footprint)
                    .copied()
                    .collect();
                for route in &bath.routes {
                    let fixture = room
                        .fixtures
                        .iter()
                        .find(|f| f.role == route.role && f.point == route.fixture)
                        .unwrap();
                    assert_eq!(route.cells.first(), Some(&bath.threshold.inside));
                    assert!(fixture.working.contains(route.cells.last().unwrap()));
                    assert!(
                        route
                            .cells
                            .iter()
                            .all(|p| cells.contains(p) && !solids.contains(p))
                    );
                    assert!(
                        route
                            .cells
                            .windows(2)
                            .all(|p| neighbors(p[0]).contains(&p[1])
                                && floor.edge_between(p[0], p[1]).is_none())
                    );
                }
                assert_eq!(
                    bath.service_walls
                        .iter()
                        .flat_map(|wall| wall.bays.iter().copied())
                        .collect::<BTreeSet<_>>(),
                    solids
                );
                for wall in &bath.service_walls {
                    assert!(wall.bays.windows(2).all(|cell| {
                        neighbors(cell[0]).contains(&cell[1])
                            && floor.edge_between(cell[0], cell[1]).is_none()
                    }));
                    for &bay in &wall.bays {
                        let back = step(bay, wall.facing + 2);
                        assert_eq!(floor.cell(back), Some(FloorCellKind::Wall));
                        assert!(
                            floor
                                .edge_between(bay, back)
                                .is_none_or(|e| e.kind == FloorEdgeKind::Wall)
                        );
                    }
                }
                assert!(!bath.decorations.is_empty());
                for decoration in &bath.decorations {
                    match decoration.support {
                        BathDecorationSupport::VanityRim {
                            anchor,
                            facing,
                            offset_mm,
                            clear_mm,
                        } => {
                            assert_eq!(decoration.kind, BathDecorationKind::SoapDish);
                            assert!(room.fixtures.iter().any(|f| f.role == DomesticRole::Vanity
                                && f.point == anchor
                                && f.facing == facing));
                            assert_eq!(offset_mm, [-347, 830, -36]);
                            assert_eq!(clear_mm, [60, 115]);
                        }
                        BathDecorationSupport::Wall {
                            bay,
                            facing,
                            height_mm,
                            clear_mm,
                        } => {
                            assert!(cells.contains(&bay) && !solids.contains(&bay));
                            assert!(!room.fixtures.iter().any(|f| f.point == bay));
                            assert!(
                                !bath
                                    .zones
                                    .iter()
                                    .any(|z| z.kind == BathZoneKind::Wet && z.cells.contains(&bay))
                            );
                            assert_eq!(
                                floor.cell(step(bay, facing + 2)),
                                Some(FloorCellKind::Wall)
                            );
                            assert_eq!((height_mm, clear_mm), (1220, [650, 125]));
                        }
                    }
                }
                let mut archived = building.clone();
                fit(
                    seed,
                    DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION - 1,
                    &mut archived,
                );
                let mut without_program = fitted;
                without_program
                    .resolved_storeys
                    .as_mut()
                    .unwrap()
                    .domestic_rooms
                    .get_mut(&level)
                    .unwrap()[0]
                    .bath = None;
                assert_eq!(archived, without_program);
                assert_eq!(format!("{archived:?}"), format!("{without_program:?}"));
            }
        }
        assert!(tiers.into_iter().all(|present| present), "{size:?}");
    }
}

#[test]
fn bathroom_program_requires_a_tile_or_edge_door() {
    let mut building = fixture_room(RoomKind::Bath, (3, 3), 0, 0, false);
    let door = building.door;
    let inside = step(door, 1);
    let floor = &mut building.resolved_storeys.as_mut().unwrap().floors[0];
    floor
        .cells
        .iter_mut()
        .find(|cell| cell.point == door)
        .unwrap()
        .kind = FloorCellKind::Room(RoomKind::Circulation);
    let mut open = building.clone();
    fit(
        83,
        DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION,
        &mut open,
    );
    assert!(open.domestic_rooms(0)[0].bath.is_none());
    let floor = &mut building.resolved_storeys.as_mut().unwrap().floors[0];
    floor.edges.push(FloorEdge::new(
        door,
        inside,
        FloorEdgeKind::Door { anchor: door },
    ));
    floor.edges.sort_unstable();
    fit(
        83,
        DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION,
        &mut building,
    );
    assert_eq!(
        building.domestic_rooms(0)[0]
            .bath
            .as_ref()
            .unwrap()
            .threshold,
        BathThreshold {
            door,
            outside: door,
            inside
        }
    );
}
