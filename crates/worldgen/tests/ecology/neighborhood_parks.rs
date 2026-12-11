use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    regional::{
        MANAGED_PARK_REGION_GENERATOR_VERSION, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION,
        NeighborhoodPark, OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION, ParkKind, ParkPlantKind,
        RegionalWorld, TractTile, UNIFORM_TRACT_REGION_GENERATOR_VERSION,
    },
};

#[test]
fn fitted_park_beds_preserve_paths_and_canopy_and_leave_open_ground() {
    use worldgen::regional::{
        MEDICAL_EXAM_WORKGROUP_REGION_GENERATOR_VERSION, PARK_PLANTING_FIT_REGION_GENERATOR_VERSION,
    };

    let squared = |a: Point, b: Point| a.x.abs_diff(b.x).pow(2) + a.y.abs_diff(b.y).pow(2);
    let mut programs = BTreeSet::new();
    let mut seam = false;
    let mut compact = 0;
    for seed in [42, 731, 99173] {
        let old =
            RegionalWorld::with_version(seed, MEDICAL_EXAM_WORKGROUP_REGION_GENERATOR_VERSION)
                .unwrap();
        let fitted =
            RegionalWorld::with_version(seed, PARK_PLANTING_FIT_REGION_GENERATOR_VERSION).unwrap();
        let archived = old.neighborhood_parks().collect::<Vec<_>>();
        let parks = fitted.neighborhood_parks().collect::<Vec<_>>();
        assert_eq!(archived.len(), parks.len());
        let mut old_shrubs = 0;
        let mut new_shrubs = 0;
        for (&park, before) in parks.iter().zip(archived) {
            assert_eq!(park.center, before.center);
            assert_eq!(park.kind, before.kind);
            assert_eq!(park.entrances, before.entrances);
            assert_eq!(park.frontages, before.frontages);
            assert_eq!(park.pavilion, before.pavilion);
            assert!(park.tiles().eq(before.tiles()));
            let trees = |park: &NeighborhoodPark| {
                park.plants()
                    .copied()
                    .filter(|p| p.kind.is_tree())
                    .collect::<Vec<_>>()
            };
            let stems = trees(park);
            assert_eq!(stems, trees(before));
            if before.plants().next().is_none() {
                assert!(park.plants().next().is_some());
                assert!(
                    park.plants()
                        .all(|p| p.kind == ParkPlantKind::GroundCover && p.height_dm <= 3)
                );
                compact += 1;
            }
            let benches: Vec<_> = park
                .tiles()
                .filter_map(|(p, role)| matches!(role, TractTile::ParkBench { .. }).then_some(p))
                .collect();
            let shrubs: Vec<_> = park
                .plants()
                .filter(|p| p.kind == ParkPlantKind::Shrub)
                .collect();
            for (index, shrub) in shrubs.iter().enumerate() {
                assert_eq!(park.tile(shrub.at), Some(TractTile::Planting));
                assert!(
                    shrubs[..index]
                        .iter()
                        .all(|other| squared(shrub.at, other.at) >= 4)
                );
                assert!(stems.iter().all(|other| squared(shrub.at, other.at) >= 4));
                assert!(
                    park.entrances
                        .iter()
                        .all(|&gate| squared(shrub.at, gate) >= 9)
                );
                assert!(benches.iter().all(|&bench| squared(shrub.at, bench) >= 5));
            }
            let mut open_lawn = 0;
            let mut occupied_chunks = BTreeSet::new();
            for (p, role) in park.tiles() {
                assert_eq!(old.tile(p), fitted.tile(p));
                let Some(plant) = park.plant_at(p) else {
                    open_lawn += usize::from(role == TractTile::Lawn);
                    continue;
                };
                if !plant.kind.is_tree() {
                    assert!(matches!(role, TractTile::Planting | TractTile::Lawn));
                    assert!(park.pavilion.is_none_or(|roof| roof.roof_cell(p).is_none()));
                    assert_eq!(plant.radius_dm, 4);
                    occupied_chunks.insert(p.chunk());
                }
            }
            seam |= occupied_chunks.len() > 1 && (park.center.x < 0 || park.center.y < 0);
            assert!(open_lawn > 0);
            programs.insert(park.kind);
            old_shrubs += before
                .plants()
                .filter(|p| p.kind == ParkPlantKind::Shrub)
                .count();
            new_shrubs += shrubs.len();
        }
        assert!(new_shrubs > 0 && new_shrubs * 2 < old_shrubs);
    }
    assert_eq!(programs.len(), 3);
    assert!(seam);
    assert!(compact >= 10);
}

#[test]
fn site_reads_replay_planting_across_signed_chunks() {
    use worldgen::regional::PARK_PLANTING_FIT_REGION_GENERATOR_VERSION;

    let open =
        || RegionalWorld::with_version(42, PARK_PLANTING_FIT_REGION_GENERATOR_VERSION).unwrap();
    let world = open();
    let replay = open();
    let placements = |world: &RegionalWorld, coord| {
        let mut placements: Vec<_> = world
            .settlement_tracts_in_chunk(coord)
            .into_iter()
            .filter_map(|site| site.park.as_ref())
            .chain(
                world
                    .urban_districts_in_chunk(coord)
                    .into_iter()
                    .filter_map(|site| site.park.as_ref()),
            )
            .flat_map(NeighborhoodPark::plants)
            .copied()
            .filter(|plant| plant.at.chunk() == coord)
            .collect();
        placements.sort_unstable_by_key(|plant| plant.at);
        placements
    };
    let coords: BTreeSet<_> = world
        .neighborhood_parks()
        .flat_map(NeighborhoodPark::plants)
        .map(|plant| plant.at.chunk())
        .collect();
    assert!(coords.len() > 10);
    for &coord in coords.iter().rev() {
        assert_eq!(placements(&world, coord), placements(&replay, coord));
    }
}

#[test]
fn new_neighborhood_parks_connect_multiple_real_addresses_in_occupied_blocks() {
    let mut programs = BTreeSet::new();
    let mut areas = BTreeSet::new();
    let mut shelters = 0;
    for seed in [47071, 15749, 81347] {
        // v41 changed common land while preserving every v40 parcel. Later
        // facility programs legitimately refit service parcels on those streets.
        let world =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION)
                .unwrap();
        assert_eq!(
            world.neighborhood_parks().count(),
            current.neighborhood_parks().count()
        );
        for (old, new) in world.neighborhood_parks().zip(current.neighborhood_parks()) {
            let mut original_frontage = new.clone();
            original_frontage.frontages.clone_from(&old.frontages);
            assert_eq!(original_frontage, *old);
            assert_eq!(new.frontages.len(), old.frontages.len());
            for (&from, &to) in old.frontages.iter().zip(&new.frontages) {
                if let Some(compound) = current.tract_compounds().find(|c| c.id == from) {
                    assert!(
                        [compound.produce.entrance, compound.stationery.entrance].contains(&to)
                    );
                    assert_eq!(current.building_id_at(to), Some(to));
                } else {
                    // Some existing facilities retain a public side door
                    // after moving their primary building key.
                    assert_eq!(to, from);
                    assert!(current.building_id_at(to).is_some());
                }
            }
        }
        for site in current.settlement_tracts() {
            if let Some(park) = &site.park {
                check_routes(park, |p| site.tile(p));
            }
        }
        for site in current.urban_districts() {
            if let Some(park) = &site.park {
                check_routes(park, |p| site.tile(p));
            }
        }
        let archive =
            RegionalWorld::with_version(seed, UNIFORM_TRACT_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(archive.neighborhood_parks().count(), 0);
        let tracts = world.settlement_tracts();
        let urban = world.urban_districts();
        assert_eq!(tracts.len(), archive.settlement_tracts().len());
        assert_eq!(urban.len(), archive.urban_districts().len());
        for (site, old) in tracts.iter().zip(archive.settlement_tracts()) {
            assert_eq!(site.parcels, old.parcels);
            assert_eq!(site.street_centerline(), old.street_centerline());
            if let Some(park) = &site.park {
                check_routes(park, |p| site.tile(p));
            }
        }
        for (site, old) in urban.iter().zip(archive.urban_districts()) {
            assert_eq!(site.parcels, old.parcels);
            assert_eq!(
                site.dwelling_relocations().collect::<Vec<_>>(),
                old.dwelling_relocations().collect::<Vec<_>>()
            );
            assert_eq!(site.street_centerline(), old.street_centerline());
            if let Some(park) = &site.park {
                check_routes(park, |p| site.tile(p));
            }
        }
        let mut sizes = Vec::new();
        let mut links = 0;
        let mut seen = BTreeSet::new();
        for park in world.neighborhood_parks() {
            assert!(park.frontages.len() >= 2);
            assert!(
                park.entrances[0].x.abs_diff(park.entrances[1].x)
                    + park.entrances[0].y.abs_diff(park.entrances[1].y)
                    >= 5
            );
            assert!(seen.insert(park.center));
            programs.insert(park.kind);
            areas.insert(park.tiles().count());
            sizes.push(park.tiles().count());
            links += park.frontages.len();
            for &id in &park.frontages {
                assert_eq!(world.building_id_at(id), Some(id));
                assert!(
                    world
                        .buildings_in_chunk(id.chunk())
                        .iter()
                        .any(|p| p.id == id)
                );
            }
            assert_eq!(world.tile(park.center).terrain, Terrain::Pavement);
            assert!(world.tile(park.center).walkable());
            let seats = park
                .tiles()
                .filter(|(p, role)| {
                    let TractTile::ParkBench { facing: [dx, dy] } = role else {
                        return false;
                    };
                    assert_eq!(
                        park.tile(Point::new(p.x + dx, p.y + dy)),
                        Some(TractTile::Path)
                    );
                    true
                })
                .count();
            assert!(seats >= 2);
            if let Some(pavilion) = park.pavilion {
                let roof = park
                    .tiles()
                    .filter(|(p, _)| pavilion.roof_cell(*p).is_some())
                    .collect::<Vec<_>>();
                assert_eq!(roof.len(), 15);
                assert_eq!(
                    roof.iter()
                        .filter(|(_, t)| *t == TractTile::PavilionPost)
                        .count(),
                    4
                );
                shelters += 1;
            }
            let chunks: BTreeSet<_> = park.tiles().map(|(p, _)| p.chunk()).collect();
            let mut additional_path_tiles = 0;
            for coord in chunks {
                let chunk = world.chunk(coord);
                let old = archive.chunk(coord);
                for (point, role) in park.tiles().filter(|(p, _)| p.chunk() == coord) {
                    let tile = chunk.tile(point).unwrap();
                    assert_eq!(world.tile(point), tile);
                    assert_eq!(world.building_id_at(point), None);
                    assert_eq!(
                        tile.walkable(),
                        !matches!(
                            role,
                            TractTile::Planting
                                | TractTile::ParkBench { .. }
                                | TractTile::PavilionPost
                        )
                    );
                    assert!(matches!(
                        old.tile(point).unwrap().terrain,
                        Terrain::Grass | Terrain::Pavement
                    ));
                    if role == TractTile::Path && old.tile(point) != Some(tile) {
                        additional_path_tiles += 1;
                    }
                }
            }
            assert!(additional_path_tiles >= 15, "{seed}/{:?}", park.center);
            assert!(park.tiles().any(|(_, t)| t == TractTile::Lawn));
        }
        assert!(tracts.iter().filter(|s| s.park.is_some()).count() >= 3);
        assert!(urban.iter().filter(|s| s.park.is_some()).count() >= 2);
        eprintln!(
            "seed={seed} parks={} area={:?} frontage_links={links}",
            sizes.len(),
            (sizes.iter().min(), sizes.iter().max())
        );
    }
    assert_eq!(
        programs,
        BTreeSet::from([
            ParkKind::VillageGreen,
            ParkKind::FormalGarden,
            ParkKind::NeighborhoodSquare
        ])
    );
    assert!(areas.len() >= 3);
    assert!(shelters >= 15);
}

#[test]
fn managed_planting_respects_signed_public_ground_and_is_owned_by_the_stem_chunk() {
    let mut established_programs = BTreeSet::new();
    let mut border_plants = 0;
    for seed in [47071, 15749, 81347] {
        let world =
            RegionalWorld::with_version(seed, MANAGED_PARK_REGION_GENERATOR_VERSION).unwrap();
        let replay =
            RegionalWorld::with_version(seed, MANAGED_PARK_REGION_GENERATOR_VERSION).unwrap();
        let archive =
            RegionalWorld::with_version(seed, OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION)
                .unwrap();
        assert_eq!(
            world.neighborhood_parks().count(),
            archive.neighborhood_parks().count()
        );
        for ((park, cold), old) in world
            .neighborhood_parks()
            .zip(replay.neighborhood_parks())
            .zip(archive.neighborhood_parks())
        {
            assert!(park.has_managed_planting());
            assert_eq!(old.plants().count(), 0);
            assert_eq!(old.tiles().count(), park.tiles().count());

            assert_eq!(old.frontages, park.frontages);
            assert_eq!(old.entrances, park.entrances);
            assert_eq!(old.pavilion, park.pavilion);
            let chunks: BTreeSet<_> = park.tiles().map(|(p, _)| p.chunk()).collect();
            let mut seen = BTreeSet::new();
            for &chunk in chunks.iter().rev() {
                let new_tiles = world.chunk(chunk);
                let old_tiles = archive.chunk(chunk);
                for (p, role) in park.tiles().filter(|(p, _)| p.chunk() == chunk) {
                    assert_eq!(park.plant_at(p), cold.plant_at(p));
                    assert_eq!(park.tile(p), cold.tile(p));
                    let plant = park.plant_at(p);
                    if old.tile(p) == Some(role) {
                        assert_eq!(new_tiles.tile(p), old_tiles.tile(p));
                    } else {
                        assert_eq!(old.tile(p), Some(TractTile::Lawn));
                        assert_eq!(role, TractTile::Planting);
                        assert!(plant.is_some_and(|p| p.kind.is_tree()));
                        assert!(old_tiles.tile(p).unwrap().walkable());
                        assert!(!new_tiles.tile(p).unwrap().walkable());
                    }
                    if role == TractTile::Planting {
                        assert!(plant.is_some());
                    }
                    let Some(plant) = plant else { continue };
                    assert_eq!(plant.at, p);
                    assert!(seen.insert(p));
                    if plant.kind.is_tree() {
                        established_programs.insert(park.kind);
                        assert_eq!(role, TractTile::Planting);
                    } else if plant.kind == ParkPlantKind::Shrub {
                        assert_eq!(role, TractTile::Planting);
                    } else {
                        assert_eq!(role, TractTile::Lawn);
                        assert!(plant.height_dm <= 4);
                    }
                    let radius = i32::from(plant.radius_dm);
                    for y in -3_i32..=3 {
                        for x in -3_i32..=3 {
                            let corner_x = (x.abs() * 10 - 5).max(0);
                            let corner_y = (y.abs() * 10 - 5).max(0);
                            if corner_x * corner_x + corner_y * corner_y > radius * radius {
                                continue;
                            }
                            let q = Point::new(p.x + x, p.y + y);
                            assert!(matches!(
                                park.tile(q),
                                Some(TractTile::Lawn | TractTile::Planting)
                            ));
                            if park.pavilion.is_some_and(|s| s.roof_cell(q).is_some()) {
                                // An existing planted square can sit under a roof.
                                // Its replacement stays well below the lowest beam.
                                assert_eq!(plant.kind, ParkPlantKind::Shrub);
                                assert!(plant.height_dm < 10);
                            }
                            border_plants += usize::from(q.chunk() != p.chunk());
                        }
                    }
                }
            }
            assert_eq!(seen.len(), park.plants().count());
        }
    }
    assert!(established_programs.len() >= 2, "{established_programs:?}");
    assert!(border_plants > 0);
}

fn check_routes(park: &NeighborhoodPark, tile: impl Fn(Point) -> Option<TractTile>) {
    let mut reached = BTreeSet::from([park.center]);
    let mut queue = VecDeque::from([park.center]);
    while let Some(p) = queue.pop_front() {
        for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
            let next = Point::new(p.x + dx, p.y + dy);
            if matches!(tile(next), Some(TractTile::Path | TractTile::Sidewalk))
                && reached.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    for gate in park.entrances {
        assert_eq!(tile(gate), Some(TractTile::Sidewalk));
        assert!(reached.contains(&gate));
    }
    for &door in &park.frontages {
        assert_eq!(tile(door), Some(TractTile::Door));
        assert!(
            [(0, 1), (1, 0), (0, -1), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| reached.contains(&Point::new(door.x + dx, door.y + dy)))
        );
    }
    for (point, role) in park.tiles() {
        if role == TractTile::Path {
            assert!(reached.contains(&point), "{point:?}");
        }
    }
}
