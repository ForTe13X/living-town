use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    BuildingPlan, Point, RoomKind, Terrain,
    region::{LandUse, SettlementKind},
    regional::{
        ESTATE_REGION_GENERATOR_VERSION, RegionalWorld, SettlementTract,
        TRACT_REGION_GENERATOR_VERSION, TractParcelKind, TractRejection, TractTile,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

#[test]
fn seeded_tracts_keep_real_connected_streets_and_individual_parcels() {
    let mut kinds = BTreeSet::new();
    let mut pitches = Vec::new();
    let mut gaps = Vec::new();
    let (mut same_grade, mut alternate_grade, mut upper_pairs, mut alternate_upper) = (0, 0, 0, 0);
    for seed in [42, 731, 20_261_117] {
        let world = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(world.version(), TRACT_REGION_GENERATOR_VERSION);
        assert!(!world.settlement_tracts().is_empty());
        assert_eq!(
            world.settlement_tracts().len(),
            world
                .tract_fit_statistics()
                .iter()
                .map(|s| s.activated)
                .sum::<usize>(),
        );
        for stats in world.tract_fit_statistics() {
            assert!(stats.activated <= stats.fitted && stats.fitted <= stats.ground_fitted);
            let rejected: usize = TractRejection::ALL
                .into_iter()
                .map(|r| stats.rejected(r))
                .sum();
            assert_eq!(stats.fitted + rejected, stats.evaluated);
            assert!(stats.evaluated <= stats.candidates);
        }
        let mut donors = BTreeSet::new();
        for tract in world.settlement_tracts() {
            kinds.insert(tract.tier);
            let blocks = tract.blocks.len();
            assert!((3..=4).contains(&blocks));
            assert!(tract.blocks.iter().all(|block| {
                block.max.x - block.min.x == 56 && block.max.y - block.min.y == 56
            }));
            check_street(&world, tract);
            assert_eq!(tract.parcels.len(), 2 * blocks);
            let public = pavement_reachable(tract);
            let mut footprint = BTreeSet::new();
            for parcel in &tract.parcels {
                assert!(public.contains(&parcel.approach));
                assert_eq!(tract.tile(parcel.approach), Some(TractTile::Path));
                let Some(plan) = parcel.plan() else {
                    assert_eq!(parcel.kind, TractParcelKind::Commons);
                    assert!(parcel.donor.is_none());
                    continue;
                };
                let [dx, dy] = parcel.forward;
                assert_eq!(
                    parcel.id,
                    Point::new(parcel.approach.x + dx, parcel.approach.y + dy)
                );
                assert_eq!(tract.tile(parcel.id), Some(TractTile::Door));
                for &point in &plan.tiles {
                    assert!(within(point, parcel.min, parcel.max));
                    assert!(footprint.insert(point));
                    assert_eq!(world.building_id_at(point), Some(parcel.id));
                }
                let structure = plan.resolved_storeys.as_ref().unwrap();
                let own_door = StoreyPosition {
                    point: parcel.id,
                    level: 0,
                };
                let open = structure.reachable_cells(own_door, |_| true);
                for floor in &structure.floors {
                    for cell in &floor.cells {
                        let at = StoreyPosition {
                            point: cell.point,
                            level: floor.level,
                        };
                        let fixture = floor.props.iter().any(|prop| prop.point == cell.point);
                        assert_eq!(open.contains(&at), cell.kind.walkable() && !fixture);
                        if floor.level == 0 {
                            assert_eq!(world.ground_detail_blocks_at(cell.point), fixture);
                        }
                    }
                }
                if parcel.kind == TractParcelKind::Home {
                    assert!(parcel.compact_family().is_some());
                    assert_eq!(plan.dwellings.len(), 1);
                    let donor = parcel.donor.unwrap();
                    assert!(donors.insert(donor));
                    assert!(parcel.donor_tiles().all(|point| {
                        world.tract_donor_at(point) == Some(donor)
                            && world.building_id_at(point).is_none()
                    }));
                } else {
                    assert!(plan.dwellings.is_empty());
                    assert!(
                        plan.room_tiles
                            .iter()
                            .any(|(_, room)| *room == RoomKind::Meeting)
                    );
                }
            }

            for block in &tract.blocks {
                let [dx, dy] = tract.forward;
                let along = |p: Point| p.x * dx + p.y * dy;
                let mut homes: Vec<_> = tract
                    .parcels
                    .iter()
                    .filter(|p| {
                        p.kind == TractParcelKind::Home && within(p.id, block.min, block.max)
                    })
                    .collect();
                homes.sort_unstable_by_key(|p| along(p.id));
                if let [a, b] = homes.as_slice() {
                    pitches.push(along(b.id) - along(a.id));
                    let [a, b] = [a.plan().unwrap(), b.plan().unwrap()];
                    let near = a.tiles.iter().copied().map(along).max().unwrap();
                    let far = b.tiles.iter().copied().map(along).min().unwrap();
                    assert!(far > near);
                    gaps.push(far - near - 1);
                    let a_grade = floor_signature(&a, 0).unwrap();
                    let b_grade = floor_signature(&b, 0).unwrap();
                    if a_grade == b_grade {
                        same_grade += 1;
                        if let (Some(a_upper), Some(b_upper)) =
                            (floor_signature(&a, 1), floor_signature(&b, 1))
                        {
                            upper_pairs += 1;
                            alternate_upper += usize::from(a_upper != b_upper);
                        }
                    } else if a_grade
                        .iter()
                        .map(|(p, _)| p)
                        .eq(b_grade.iter().map(|(p, _)| p))
                    {
                        alternate_grade += 1;
                    }
                } else {
                    assert!(homes.is_empty());
                }
            }
        }
    }
    assert_eq!(
        kinds,
        BTreeSet::from([
            SettlementKind::Metro,
            SettlementKind::Regional,
            SettlementKind::Town,
            SettlementKind::Village
        ])
    );
    pitches.sort_unstable();
    gaps.sort_unstable();
    assert!(pitches.last().unwrap() - pitches[0] >= 3);
    assert!((18..=24).contains(&pitches[pitches.len() / 2]));
    assert!(same_grade >= 10 && same_grade < pitches.len() / 2);
    assert!(alternate_grade >= 2);
    assert!(alternate_upper > 0 && alternate_upper < upper_pairs);
    println!(
        "{} adjacent receiver pairs, pitch min/median/max {}/{}/{} m, clear gap median {} m",
        pitches.len(),
        pitches[0],
        pitches[pitches.len() / 2],
        pitches.last().unwrap(),
        gaps[gaps.len() / 2]
    );
    println!(
        "{} pairs repeat the grade, {} share only the shell, {} of {} same-grade two-level pairs change their upper floor",
        same_grade, alternate_grade, alternate_upper, upper_pairs
    );
}

fn floor_signature(plan: &BuildingPlan, level: i8) -> Option<Vec<(Point, FloorCellKind)>> {
    let floor = plan.resolved_storeys.as_ref()?.floor(level)?;
    Some(
        floor
            .cells
            .iter()
            .map(|cell| {
                (
                    Point::new(cell.point.x - plan.id.x, cell.point.y - plan.id.y),
                    cell.kind,
                )
            })
            .collect(),
    )
}

#[test]
fn fitted_parcels_keep_owned_walks_and_all_storeys_inside_the_lot() {
    use worldgen::regional::{
        PARK_PLANTING_FIT_REGION_GENERATOR_VERSION, RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION,
    };

    let mut widths = BTreeSet::new();
    let mut depths = BTreeSet::new();
    let mut directions = BTreeSet::new();
    let mut moved = 0;
    let mut kept = 0;
    for seed in [42, 731, 99_173] {
        let archive =
            RegionalWorld::with_version(seed, PARK_PLANTING_FIT_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION)
                .unwrap();
        assert_eq!(
            archive.settlement_tracts().len(),
            world.settlement_tracts().len()
        );
        let mut donor_ids = BTreeSet::new();
        for (before, tract) in archive
            .settlement_tracts()
            .iter()
            .zip(world.settlement_tracts())
        {
            assert_eq!(before.id, tract.id);
            assert_eq!(before.blocks, tract.blocks);
            assert_eq!(before.access, tract.access);
            assert_eq!(before.road_approach(), tract.road_approach());
            let public = pavement_reachable(tract);
            let old_homes: Vec<_> = before
                .parcels
                .iter()
                .filter(|p| p.compact_family().is_some())
                .collect();
            let homes: Vec<_> = tract
                .parcels
                .iter()
                .filter(|p| p.compact_family().is_some())
                .collect();
            assert_eq!(old_homes.len(), homes.len());
            for (old, home) in old_homes.into_iter().zip(homes.iter().copied()) {
                assert_eq!(
                    (home.donor, home.compact_family(), home.forward),
                    (old.donor, old.compact_family(), old.forward)
                );
                assert_eq!(
                    home.donor_tiles().collect::<Vec<_>>(),
                    old.donor_tiles().collect::<Vec<_>>()
                );
                if let Some(donor) = home.donor {
                    assert!(donor_ids.insert(donor));
                    assert!(
                        home.donor_tiles()
                            .all(|p| world.tract_donor_at(p) == Some(donor)
                                && world.building_id_at(p).is_none())
                    );
                }
                kept += usize::from(old.id == home.id);
                moved += usize::from(old.id != home.id);
                let [dx, dy] = home.forward;
                directions.insert(home.forward);
                let [w, h] = [home.max.x - home.min.x, home.max.y - home.min.y];
                widths.insert(w * dy.abs() + h * dx.abs());
                depths.insert(w * dx.abs() + h * dy.abs());
                assert_eq!(
                    home.id,
                    Point::new(home.approach.x + dx, home.approach.y + dy)
                );
                assert_eq!(tract.tile(home.id), Some(TractTile::Door));
                assert!(public.contains(&home.approach));
                let mut step = home.approach;
                let mut reach = 0;
                while home.residential_walk_contains(step) {
                    assert_eq!(tract.tile(step), Some(TractTile::Path));
                    assert!(within(step, home.min, home.max));
                    step = Point::new(step.x - dx, step.y - dy);
                    reach += 1;
                }
                assert_eq!(tract.tile(step), Some(TractTile::Sidewalk));
                assert!((4..=9).contains(&reach));
                let plan = home.plan().unwrap();
                for floor in &plan.resolved_storeys.as_ref().unwrap().floors {
                    assert!(
                        floor
                            .cells
                            .iter()
                            .all(|c| within(c.point, home.min, home.max))
                    );
                    assert!(floor.cells.iter().all(|c| homes.iter().all(|peer| {
                        home.id == peer.id || !within(c.point, peer.min, peer.max)
                    })));
                }
                assert_eq!(world.building_id_at(home.id), Some(home.id));
            }
        }
    }
    assert!(moved > 0 && kept > moved);
    assert!(widths.len() >= 5 && depths.len() >= 5);
    assert_eq!(directions.len(), 4);
    eprintln!("widths {widths:?}, depths {depths:?}; moved {moved}, kept {kept}");
}

#[test]
fn village_410_preserves_its_checked_mask_and_moves_each_home_once() {
    let old = RegionalWorld::with_version(731, ESTATE_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::with_version(731, TRACT_REGION_GENERATOR_VERSION).unwrap();
    let site = new
        .settlement_tracts()
        .iter()
        .find(|site| site.settlement == 410)
        .unwrap();
    assert_eq!(site.id, Point::new(-11_642, -52_072));
    assert_eq!(site.blocks.len(), 4);
    assert_eq!(site.tiles().count(), 13_891);
    assert_eq!(site.road, [410, 409]);
    assert_eq!(site.street_centerline().len(), 192);
    assert!(old.settlement_tracts().is_empty());
    assert_eq!(new.atlas().roads(), old.atlas().roads());
    assert_eq!(new.county_connections(), old.county_connections());
    assert_eq!(new.employment_estates(), old.employment_estates());
    assert_eq!(new.fringe_sites(), old.fringe_sites());

    let mut chunks = BTreeMap::new();
    for (point, role) in site.tiles() {
        let before = old.tile(point);
        assert_eq!(before.terrain, Terrain::Grass);
        assert_eq!(before.feature, None);
        assert_eq!(
            old.atlas().sample(point).unwrap().land_use,
            LandUse::Pasture
        );
        assert!(old.atlas().is_dry_ground(point));
        let coord = point.chunk();
        let (chunk, plans) = chunks.entry(coord).or_insert_with(|| {
            assert!(new.settlement_tracts_in_chunk(coord).contains(&site));
            (new.chunk(coord), new.buildings_in_chunk(coord))
        });
        let tile = new.tile(point);
        assert_eq!(chunk.tile(point), Some(tile));
        assert_eq!(new.settlement_tract_tile_at(point), Some(role));
        assert_eq!(
            new.building_id_at(point),
            plans
                .iter()
                .find(|plan| plan.tiles.contains(&point))
                .map(|plan| plan.id),
        );
    }
    for parcel in &site.parcels {
        if let Some(donor) = parcel.donor {
            let before = old
                .buildings_in_chunk(donor.chunk())
                .into_iter()
                .find(|plan| plan.id == donor)
                .unwrap();
            assert_eq!(
                before.dwellings.len(),
                parcel.plan().unwrap().dwellings.len()
            );
            assert_eq!(
                before.tiles.into_iter().collect::<BTreeSet<_>>(),
                parcel.donor_tiles().collect()
            );
            assert!(
                parcel
                    .donor_tiles()
                    .all(|point| new.tile(point).terrain == Terrain::Grass)
            );
        }
    }
    assert_eq!(
        site.parcels
            .iter()
            .filter(|parcel| parcel.donor.is_some())
            .count(),
        6
    );
}

fn adjacent(p: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(p.x + dx, p.y + dy))
}

fn check_street(world: &RegionalWorld, site: &SettlementTract) {
    let route = site.road_approach();
    assert_eq!(route.last(), Some(&site.access));
    assert!(route.iter().all(|&point| {
        matches!(world.tile(point).terrain, Terrain::Road | Terrain::Bridge)
            && world.settlement_tract_at(point).is_none()
    }));
    let street = site.street_centerline();
    assert!(street.iter().all(|&point| {
        site.tile(point) == Some(TractTile::Street) && world.tile(point).terrain == Terrain::Road
    }));
    assert!(adjacent(site.access).contains(&street[0]));
    for points in [route, &street] {
        assert!(
            points
                .windows(2)
                .all(|pair| adjacent(pair[0]).contains(&pair[1]))
        );
    }
}

fn pavement_reachable(site: &SettlementTract) -> BTreeSet<Point> {
    let start = site.street_centerline()[0];
    let mut found = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        for p in adjacent(point) {
            if matches!(
                site.tile(p),
                Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
            ) && found.insert(p)
            {
                queue.push_back(p);
            }
        }
    }
    found
}

fn within(point: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}

#[test]
fn new_tracts_use_seeded_frontages_and_archive_versions_keep_their_parcels() {
    use worldgen::regional::{
        GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION, UNIFORM_TRACT_REGION_GENERATOR_VERSION,
    };
    for seed in [731, 81347, 17019] {
        let archive =
            RegionalWorld::with_version(seed, GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION)
                .unwrap();
        let fresh =
            RegionalWorld::with_version(seed, UNIFORM_TRACT_REGION_GENERATOR_VERSION).unwrap();
        let sites = fresh.settlement_tracts();
        assert!(!sites.is_empty());
        for site in sites {
            check_street(&fresh, site);
            for parcel in &site.parcels {
                if let Some(plan) = parcel.plan() {
                    assert!(fresh.buildings_in_chunk(parcel.id.chunk()).contains(&plan));
                }
            }
        }
        if seed == 731 {
            let old = archive
                .settlement_tracts()
                .iter()
                .find(|s| s.id == Point::new(-11_642, -52_072))
                .unwrap();
            assert_eq!(
                (old.settlement, old.road, old.blocks.len()),
                (410, [410, 409], 4)
            );
            assert!(!sites.iter().any(|s| s.id == old.id));
        } else {
            assert_eq!(sites, archive.settlement_tracts());
        }
    }
}
