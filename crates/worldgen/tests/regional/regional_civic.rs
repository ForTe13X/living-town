use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    BuildingKind, CivicSite, CivicTile, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        CIVIC_REGION_GENERATOR_VERSION, LIBRARY_UPPER_REGION_GENERATOR_VERSION, RegionalWorld,
        WALKUP_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, StoreyPosition, plan_building},
};

#[test]
fn branch_libraries_give_public_and_staff_independent_routes() {
    let world =
        RegionalWorld::with_version(731, LIBRARY_UPPER_REGION_GENERATOR_VERSION - 1).unwrap();
    let mut headings = BTreeSet::new();
    let mut areas = BTreeSet::new();
    let mut isolated_wings = 0;
    for &site in world.civic_sites() {
        check_library_rooms(site);
        check_approaches(site);
        if site.meeting_entrance.is_some() {
            isolated_wings += 1;
            check_after_hours(site);
        } else {
            assert!(site.meeting_door.is_none());
        }
        headings.insert(site.forward);
        areas.insert(site.plan().tiles.len());
    }
    assert_eq!(headings, BTreeSet::from([[-1, 0], [1, 0], [0, -1], [0, 1]]));
    assert!(areas.len() > 5);
    assert!(isolated_wings >= 5 && world.civic_sites().len() - isolated_wings >= 5);
}

#[test]
fn civic_sites_do_not_displace_earlier_ground_and_keep_identity_across_chunks() {
    let world = RegionalWorld::with_version(42, CIVIC_REGION_GENERATOR_VERSION).unwrap();
    let previous = RegionalWorld::with_version(42, WALKUP_REGION_GENERATOR_VERSION).unwrap();
    assert!(previous.civic_sites().is_empty());
    assert_eq!(world.farmsteads(), previous.farmsteads());
    assert_eq!(world.public_courts(), previous.public_courts());
    assert_eq!(world.industrial_sites(), previous.industrial_sites());
    assert_eq!(world.atlas().roads(), previous.atlas().roads());
    assert_eq!(world.atlas().settlements(), previous.atlas().settlements());

    let mut by_heading = BTreeMap::new();
    for &site in world.civic_sites() {
        by_heading.entry(site.forward).or_insert(site);
    }
    assert_eq!(by_heading.len(), 4);
    for site in by_heading.into_values() {
        let building = site.plan();
        let chunks: BTreeSet<_> = site.tiles().map(|(point, _)| point.chunk()).collect();
        assert!(chunks.len() > 1);
        assert_eq!(world.tile(site.access), previous.tile(site.access));
        assert_eq!(world.tile(site.access).terrain, Terrain::Road);
        assert_eq!(world.civic_site_at(site.access), None);
        for coord in chunks {
            let streamed = world.chunk(coord);
            let baseline = previous.chunk(coord);
            let touches_building = building.tiles.iter().any(|point| point.chunk() == coord);
            assert_eq!(
                world.buildings_in_chunk(coord).contains(&building),
                touches_building
            );
            assert!(world.civic_sites_in_chunk(coord).contains(&site));
            for (point, role) in site.tiles().filter(|(point, _)| point.chunk() == coord) {
                let old = baseline.tile(point).unwrap();
                assert!(
                    old.terrain == Terrain::Grass
                        || (old.terrain == Terrain::Pavement && role == CivicTile::Path)
                );
                assert_eq!(old.feature, None);
                let direct = world.tile(point);
                assert_eq!(streamed.tile(point), Some(direct));
                assert_eq!(world.civic_site_at(point), Some(site));
                assert_eq!(
                    world.building_id_at(point),
                    role.is_building().then_some(site.id)
                );
                assert_eq!(
                    world.ground_detail_blocks_at(point),
                    site.blocks_ground(point)
                );
                if role == CivicTile::Planting {
                    assert!(!direct.walkable());
                } else if role == CivicTile::Door {
                    assert_eq!(direct.feature, Some(Feature::Door));
                }
            }
        }
    }
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn check_library_rooms(site: CivicSite) {
    let building = site.plan();
    assert_eq!(building.kind, BuildingKind::Civic);
    assert_eq!(building.id, site.id);
    assert!(building.dwellings.is_empty());
    let structure = plan_building(&building);
    let grade = structure.floor(0).unwrap();
    assert!(structure.stairs.is_empty());
    let public = structure.reachable_cells(at(site.id), |p| {
        p.point == site.id || Some(p.point) == site.meeting_door
    });
    let with_staff = structure.reachable_cells(at(site.id), |p| {
        [site.id, site.staff_door].contains(&p.point)
    });
    let with_service = structure.reachable_cells(at(site.id), |p| {
        [site.id, site.service_door].contains(&p.point)
    });
    let staff_exterior =
        structure.reachable_cells(at(site.staff_entrance), |p| p.point == site.staff_entrance);
    let with_washroom = structure.reachable_cells(at(site.id), |p| {
        [site.id, site.washroom_door].contains(&p.point) || Some(p.point) == site.meeting_door
    });
    let mut reading = 0;
    let mut meeting = 0;
    for cell in &grade.cells {
        if site.blocks_ground(cell.point) {
            assert!(building.props.iter().any(|prop| prop.point == cell.point));
            continue;
        }
        let pos = at(cell.point);
        match cell.kind {
            FloorCellKind::Room(RoomKind::Reading | RoomKind::Meeting) => {
                assert!(public.contains(&pos));
                assert!(!staff_exterior.contains(&pos));
                reading += usize::from(cell.kind == FloorCellKind::Room(RoomKind::Reading));
                meeting += usize::from(cell.kind == FloorCellKind::Room(RoomKind::Meeting));
            }
            FloorCellKind::Room(RoomKind::Staff) => {
                assert!(with_staff.contains(&pos) && staff_exterior.contains(&pos));
                assert!(
                    !public.contains(&pos)
                        && !with_service.contains(&pos)
                        && !with_washroom.contains(&pos)
                );
            }
            FloorCellKind::Room(RoomKind::Service) => {
                assert!(with_service.contains(&pos));
                assert!(
                    !public.contains(&pos)
                        && !with_staff.contains(&pos)
                        && !staff_exterior.contains(&pos)
                        && !with_washroom.contains(&pos)
                );
            }
            FloorCellKind::Room(RoomKind::Bath) => {
                assert!(with_washroom.contains(&pos));
                assert!(
                    !public.contains(&pos)
                        && !with_staff.contains(&pos)
                        && !staff_exterior.contains(&pos)
                        && !with_service.contains(&pos)
                );
            }
            _ => (),
        }
    }
    assert!(reading >= 36 && meeting >= 15);
    assert!(building.props.iter().any(|prop| {
        site.tile(prop.point) == Some(CivicTile::Room(RoomKind::Reading))
            && neighbors(prop.point).any(|next| public.contains(&at(next)))
    }));
    let washroom_props: Vec<_> = building
        .props
        .iter()
        .filter(|prop| site.tile(prop.point) == Some(CivicTile::Room(RoomKind::Bath)))
        .collect();
    assert_eq!(washroom_props.len(), 2);
    for role in [PropRole::Counter, PropRole::Chair] {
        assert!(washroom_props.iter().any(|prop| prop.role == role
            && neighbors(prop.point).any(|point| with_washroom.contains(&at(point)))));
    }
}

fn check_after_hours(site: CivicSite) {
    let entrance = site.meeting_entrance.unwrap();
    let inside_door = site.meeting_door.unwrap();
    assert_eq!(site.tile(entrance), Some(CivicTile::Door));
    assert_eq!(site.tile(inside_door), Some(CivicTile::Door));
    let structure = plan_building(&site.plan());
    let rooms = structure.floor(0).unwrap();
    let after_hours = structure.reachable_cells(at(entrance), |p| p.point == entrance);
    let after_hours_with_washroom = structure.reachable_cells(at(entrance), |p| {
        [entrance, site.washroom_door].contains(&p.point)
    });
    let public = structure.reachable_cells(at(site.id), |p| p.point == site.id);
    let through =
        structure.reachable_cells(at(entrance), |p| [entrance, inside_door].contains(&p.point));
    assert!(after_hours.contains(&at(entrance)));
    assert!(!after_hours.contains(&at(inside_door)));
    assert!(after_hours.iter().all(|p| p.point == entrance
        || rooms.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Meeting))));
    assert!(after_hours.is_disjoint(&public));
    assert!(after_hours.len() >= 16);
    assert!(after_hours.is_subset(&after_hours_with_washroom));
    assert!(!after_hours_with_washroom.contains(&at(inside_door)));
    assert!(after_hours_with_washroom.contains(&at(site.washroom_door)));
    assert!(after_hours_with_washroom.iter().all(|p| {
        [entrance, site.washroom_door].contains(&p.point)
            || matches!(
                rooms.cell(p.point),
                Some(FloorCellKind::Room(RoomKind::Meeting | RoomKind::Bath))
            )
    }));
    assert!(through.contains(&at(inside_door)));
    assert!(
        through
            .iter()
            .any(|p| rooms.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Reading)))
    );
    assert!(through.iter().all(|p| !matches!(
        rooms.cell(p.point),
        Some(FloorCellKind::Room(
            RoomKind::Staff | RoomKind::Service | RoomKind::Bath
        ))
    )));
    for cell in &rooms.cells {
        if !site.blocks_ground(cell.point) {
            match cell.kind {
                FloorCellKind::Room(RoomKind::Meeting) => {
                    assert!(after_hours.contains(&at(cell.point)));
                }
                FloorCellKind::Room(RoomKind::Bath) => {
                    assert!(!after_hours.contains(&at(cell.point)));
                    assert!(after_hours_with_washroom.contains(&at(cell.point)));
                }
                _ => (),
            }
        }
    }
}

fn check_approaches(site: CivicSite) {
    let mut reached = BTreeSet::from([site.access]);
    let mut pending = VecDeque::from([site.access]);
    while let Some(point) = pending.pop_front() {
        for next in neighbors(point) {
            if site.tile(next) == Some(CivicTile::Path) && reached.insert(next) {
                pending.push_back(next);
            }
        }
    }
    let [dx, dy] = site.forward;
    assert!(reached.contains(&Point::new(site.id.x - dx, site.id.y - dy)));
    assert!(reached.contains(&Point::new(
        site.staff_entrance.x + dx,
        site.staff_entrance.y + dy
    )));
    if let Some(entrance) = site.meeting_entrance {
        assert!(neighbors(entrance).any(|point| reached.contains(&point)));
    }
}

fn neighbors(point: Point) -> impl Iterator<Item = Point> {
    [(-1, 0), (1, 0), (0, -1), (0, 1)]
        .into_iter()
        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
}
