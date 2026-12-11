use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    ChunkCoord, Feature, Point, Terrain,
    regional::{
        CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION,
        MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION,
        MEDICAL_PARKING_ISLAND_REGION_GENERATOR_VERSION, MedicalParkingIsland,
        MedicalParkingIslandKind, OPEN_WARD_REGION_GENERATOR_VERSION, ParkPlantKind, RegionalWorld,
        SiteKind, WORKS_RECEIVING_SKIDS_REGION_GENERATOR_VERSION,
    },
    storeys::FloorCellKind,
};

#[test]
fn regional_campuses_reserve_dry_ground_and_connect_each_grade_portal_to_the_mapped_road() {
    let mut layouts = BTreeSet::new();
    for seed in [42, 13781, 41849] {
        let world =
            RegionalWorld::with_version(seed, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION).unwrap();
        let [campus] = world.medical_campuses() else {
            panic!("missing campus for seed {seed}")
        };
        let plan = campus.building();
        let floors = plan.resolved_storeys.as_ref().unwrap();
        let grade = floors.floor(0).unwrap();
        let homes: Vec<_> = world.hospitals().collect();
        assert_eq!(homes.len(), 1);
        assert_eq!(homes[0].id, campus.entrance);
        assert!(world.clinics().next().is_some());
        assert_eq!(
            world.find_site(world.spawn(), SiteKind::Hospital, 64, |b| Some(b.id)),
            Some(campus.entrance)
        );
        assert!(
            grade
                .cells
                .iter()
                .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
                .count()
                >= 4190
        );
        let chunks: BTreeSet<ChunkCoord> = grade.cells.iter().map(|c| c.point.chunk()).collect();
        assert!(chunks.len() >= 9);
        for chunk in chunks {
            let projected = world.chunk(chunk);
            let p = grade
                .cells
                .iter()
                .find(|c| c.point.chunk() == chunk)
                .unwrap();
            assert_eq!(world.building_id_at(p.point), Some(plan.id));
            assert!(world.atlas().is_dry_ground(p.point));
            assert_eq!(world.tile(p.point).terrain, Terrain::Floor);
            assert_eq!(projected.tile(p.point), Some(world.tile(p.point)));
            let peers = world.buildings_in_chunk(chunk);
            assert_eq!(peers.iter().filter(|b| b.id == plan.id).count(), 1);
            assert!(
                peers
                    .iter()
                    .filter(|b| b.id != plan.id)
                    .all(|peer| peer.tiles.iter().all(|p| grade.cell(*p).is_none()))
            );
        }
        assert_eq!(campus.approaches.len(), 4);
        assert!(campus.approaches.iter().any(|a| a.receiving));
        assert!(campus.approaches.iter().any(|a| a.door == campus.entrance));
        let mut curbs = BTreeSet::new();
        let mut threshold_grounds = BTreeSet::new();
        for approach in &campus.approaches {
            let road = approach.points[0];
            assert!(world.road_link_covers(campus.road_link[0], campus.road_link[1], road));
            assert_eq!(world.tile(road).terrain, Terrain::Road);
            assert_eq!(approach.points.last(), Some(&approach.door));
            assert_eq!(world.tile(approach.door).feature, Some(Feature::Door));
            let outside = approach.points[approach.points.len() - 2];
            for dx in -12i32..=12 {
                let reach = 12 - dx.abs();
                for dy in -reach..=reach {
                    let q = Point::new(outside.x + dx, outside.y + dy);
                    if grade.cell(q).is_none() {
                        threshold_grounds.insert(q);
                    }
                }
            }
            for v in approach.points.windows(2) {
                assert_eq!(v[0].x.abs_diff(v[1].x) + v[0].y.abs_diff(v[1].y), 1);
            }
            for p in &approach.points[1..approach.points.len() - 1] {
                assert_eq!(world.tile(*p).terrain, Terrain::Pavement);
                assert!(!world.ground_detail_blocks_at(*p));
                assert_eq!(world.building_id_at(*p), None);
            }
            curbs.insert(road);
        }
        assert!(curbs.len() >= 2);
        // The smaller reference campus has 977 hard squares around its 14 exterior
        // swing doors (1,245 unique exterior squares within twelve cardinal steps).
        let mut hard = 0;
        for &q in &threshold_grounds {
            match world.tile(q).terrain {
                Terrain::Pavement | Terrain::Road => hard += 1,
                Terrain::Grass => {}
                other => panic!("unexpected threshold terrain {other:?} at {q:?}"),
            }
        }
        assert!((70..=88).contains(&(100 * hard / threshold_grounds.len())));
        let court = campus
            .parking
            .as_ref()
            .expect("sampled site fits a public court");
        assert_eq!(court.driveway.last(), court.walk_to_entrance.first());
        assert_eq!(court.walk_to_entrance.last(), Some(&campus.entrance));
        assert!(world.road_link_covers(
            campus.road_link[0],
            campus.road_link[1],
            court.driveway[0]
        ));
        let path = court
            .driveway
            .iter()
            .chain(&court.walk_to_entrance)
            .copied();
        for p in path.filter(|p| *p != campus.entrance && *p != court.driveway[0]) {
            assert_eq!(world.tile(p).terrain, Terrain::Pavement);
            assert!(world.tile(p).walkable());
        }
        let front = court.bays[0].forward;
        for bay in &court.bays {
            assert_eq!(bay.site, campus.entrance);
            assert_eq!(bay.use_kind, worldgen::regional::ParkingUse::Medical);
            assert_eq!(bay.forward, front);
            assert!(
                world
                    .parking_bays_in_chunk(bay.center.chunk())
                    .contains(bay)
            );
            assert!(world.parking_pavement_at(bay.center));
            assert!(world.parking_pavement_at(bay.aisle_point()));
            assert!(world.tile(bay.aisle_point()).walkable());
            assert_eq!(
                world.tile(bay.center).feature == Some(Feature::ParkedVehicle),
                bay.vehicle.is_some()
            );
            assert!(
                campus
                    .approaches
                    .iter()
                    .all(|a| a.points.iter().all(|p| !bay.blocks(*p)))
            );
        }
        for pair in court.bays.windows(2) {
            assert_eq!(
                pair[0].center.x.abs_diff(pair[1].center.x)
                    + pair[0].center.y.abs_diff(pair[1].center.y),
                3
            );
        }
        layouts.insert((campus.inward, campus.entrance));
        println!(
            "seed {seed} {:?} facing {:?} via {:?}, {:?} steps",
            campus.entrance,
            campus.inward,
            campus.road_class,
            campus
                .approaches
                .iter()
                .map(|a| a.points.len() - 1)
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(layouts.len(), 3);
}

#[test]
fn v48_retains_its_community_hospital_and_ordinary_roadside() {
    let world = RegionalWorld::with_version(42, OPEN_WARD_REGION_GENERATOR_VERSION).unwrap();
    assert!(world.medical_campuses().is_empty());
    let old = world.hospitals().next().unwrap();
    assert_eq!(old.id, Point::new(116556, 287777));
    assert_eq!(
        old.resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap()
            .cells
            .iter()
            .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
            .count(),
        313
    );
}

#[test]
fn medical_walks_reserve_a_dry_verge_on_the_public_and_receiving_frontages() {
    let world = RegionalWorld::with_version(97, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION).unwrap();
    let mut chunks = BTreeMap::new();
    // Two exterior viewpoints reached from the classified road in ordinary play.
    for point in [Point::new(71689, -229775), Point::new(71782, -229813)] {
        assert_eq!(world.tile(point).terrain, Terrain::Pavement);
        for north in 2..=13 {
            let q = Point::new(point.x, point.y - north);
            let tile = world.tile(q);
            assert!(matches!(tile.terrain, Terrain::Grass | Terrain::Pavement));
            assert!(world.atlas().is_dry_ground(q));
            let chunk = chunks
                .entry(q.chunk())
                .or_insert_with(|| world.chunk(q.chunk()));
            assert_eq!(chunk.tile(q), Some(tile));
        }
        assert!((14..=40).any(|north| {
            world.tile(Point::new(point.x, point.y - north)).terrain == Terrain::Field
        }));
    }
}

#[test]
fn medical_parking_islands_fit_after_all_signed_routes() {
    let mut signed_headings = BTreeSet::new();
    let mut fits = 0;
    let mut end = false;
    let mut outer = false;
    for seed in [42, 97, 13781] {
        let old =
            RegionalWorld::with_version(seed, CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, MEDICAL_PARKING_ISLAND_REGION_GENERATOR_VERSION)
                .unwrap();
        let [before] = old.medical_campuses() else {
            panic!("seed {seed} has no archive campus");
        };
        let [campus] = world.medical_campuses() else {
            panic!("seed {seed} has no current campus");
        };
        assert_eq!(before.entrance, campus.entrance);
        assert_eq!(before.road_link, campus.road_link);
        assert_eq!(before.inward, campus.inward);
        assert!(
            before.building().resolved_storeys == campus.building().resolved_storeys,
            "seed {seed} changed its archived hospital floor plan"
        );
        assert_eq!(campus.approaches, before.approaches);
        assert_eq!(campus.approaches.len(), 4);
        assert!(campus.approaches.iter().any(|approach| approach.receiving));
        let prior = before.parking.as_ref().unwrap();
        let court = campus.parking.as_ref().unwrap();
        assert!(prior.islands.is_empty());
        assert_eq!(court.bays, prior.bays);
        assert_eq!(court.driveway, prior.driveway);
        assert_eq!(court.walk_to_entrance, prior.walk_to_entrance);
        assert!(court.pavement().eq(prior.pavement()));
        let mut protected: BTreeSet<Point> = court
            .pavement()
            .chain(court.driveway.iter().copied())
            .chain(court.walk_to_entrance.iter().copied())
            .chain(
                campus
                    .approaches
                    .iter()
                    .flat_map(|a| a.points.iter().copied()),
            )
            .collect();
        for bay in court.bays {
            let [x, y] = bay.forward;
            for i in -2..=2 {
                let p = Point::new(bay.center.x - (5 + i) * x, bay.center.y - (5 + i) * y);
                assert!(world.parking_pavement_at(p) && world.tile(p).walkable());
                assert!(!world.ground_detail_blocks_at(p));
                assert!(protected.contains(&p));
            }
        }
        for &p in &protected {
            assert_eq!(old.tile(p), world.tile(p));
            assert_eq!(
                old.ground_detail_blocks_at(p),
                world.ground_detail_blocks_at(p)
            );
            assert!(old.medical_parking_island_at(p).is_none());
            assert!(world.medical_parking_island_at(p).is_none());
        }

        assert!(court.islands.len() <= 2);
        assert_eq!(
            court
                .islands
                .iter()
                .filter(|site| site.sign.is_some())
                .count(),
            usize::from(!court.islands.is_empty())
        );
        if let Some(first) = court.islands.first() {
            assert_eq!(first.sign, Some(first.origin));
        }
        fits += usize::from(!court.islands.is_empty());
        let mut chunks = BTreeMap::new();
        for island in &court.islands {
            signed_headings.insert(campus.inward);
            end |= island.kind == MedicalParkingIslandKind::End;
            outer |= island.kind == MedicalParkingIslandKind::Outer;
            assert!((3..=4).contains(&island.length) && (1..=2).contains(&island.width));
            assert_eq!(island.along[0].abs() + island.along[1].abs(), 1,);
            assert_eq!(island.across[0].abs() + island.across[1].abs(), 1);
            assert_eq!(
                island.along[0] * island.across[0] + island.along[1] * island.across[1],
                0
            );
            assert_eq!(
                island.cells().count(),
                usize::from(island.length * island.width)
            );
            if let Some(sign) = island.sign {
                let [x, y] = island.sign_facing().unwrap();
                assert!(island.contains(sign));
                assert_eq!([x, y], island.across.map(|value| -value));
                assert!(world.parking_pavement_at(Point::new(sign.x + x, sign.y + y)));
            }
            for p in island.cells() {
                assert!(protected.insert(p));
                assert_eq!(world.medical_parking_island_at(p), Some(island));
                let archived = old.tile(p);
                let fitted = world.tile(p);
                assert_eq!(archived.terrain, Terrain::Grass);
                assert!(archived.walkable());
                assert_eq!(fitted.terrain, Terrain::Rock);
                assert_eq!(fitted.feature, None);
                assert_eq!(fitted.elevation, archived.elevation);
                assert!(!fitted.walkable());
                assert!(world.atlas().is_dry_ground(p));
                assert_eq!(
                    world.atlas().sample(p).unwrap().elevation_m,
                    island.elevation_m
                );
                assert!(!world.parking_pavement_at(p));
                assert_eq!(world.building_id_at(p), None);
                assert!(!old.ground_detail_blocks_at(p));
                assert!(world.ground_detail_blocks_at(p));
                let projected = chunks
                    .entry(p.chunk())
                    .or_insert_with(|| world.chunk(p.chunk()));
                assert_eq!(projected.tile(p), Some(world.tile(p)));
                let owners: Vec<_> = world
                    .medical_parking_islands_in_chunk(p.chunk())
                    .filter(|entry| *entry == island)
                    .collect();
                assert_eq!(
                    owners.len(),
                    usize::from(p.chunk() == island.origin.chunk())
                );
            }
            println!(
                "seed {seed}, hospital {:?}, island {island:?}",
                campus.entrance
            );
        }
    }
    assert!(
        fits >= 2,
        "the survey must witness multiple admitted courts"
    );
    assert!(signed_headings.len() >= 2);
    assert!(end && outer);
}

#[test]
fn fitted_court_planting_reserves_the_curb_hardware_and_traffic() {
    let mut headings = BTreeSet::new();
    let mut plants = [0; 3];
    let mut seam = false;
    for seed in [42, 97, 13781] {
        let old = RegionalWorld::with_version(seed, WORKS_RECEIVING_SKIDS_REGION_GENERATOR_VERSION)
            .unwrap();
        let world =
            RegionalWorld::with_version(seed, MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION)
                .unwrap();
        let [before] = old.medical_campuses() else {
            panic!("missing archived hospital on seed {seed}")
        };
        let [campus] = world.medical_campuses() else {
            panic!("missing current hospital on seed {seed}")
        };
        assert_eq!(before.entrance, campus.entrance);
        assert_eq!(before.approaches, campus.approaches);
        let prior = before.parking.as_ref().unwrap();
        let court = campus.parking.as_ref().unwrap();
        assert_eq!(court.bays, prior.bays);
        assert_eq!(court.driveway, prior.driveway);
        assert_eq!(court.walk_to_entrance, prior.walk_to_entrance);
        assert!(court.pavement().eq(prior.pavement()));
        assert_eq!(court.islands.len(), prior.islands.len());
        for (island, archived) in court.islands.iter().zip(&prior.islands) {
            let mut without_plants = island.clone();
            let fitted = without_plants.plants.take().unwrap();
            assert_eq!(without_plants, *archived);
            headings.insert(island.across);
            let reserved = [island.sign, island.guard()];
            let mut remaining: BTreeSet<_> = island
                .cells()
                .filter(|p| !reserved.contains(&Some(*p)))
                .collect();
            let limit = 0.5 - MedicalParkingIsland::CURB_WIDTH_M;
            for plant in fitted {
                assert!(remaining.remove(&plant.at));
                assert!(f32::from(plant.radius_dm) * 0.1 < limit);
                assert!(!world.parking_pavement_at(plant.at));
                assert!(world.ground_detail_blocks_at(plant.at));
                assert_eq!(world.tile(plant.at), old.tile(plant.at));
                assert_eq!(world.medical_parking_island_at(plant.at), Some(island));
                seam |= plant.at.chunk() != island.origin.chunk();
                let family = match plant.kind {
                    ParkPlantKind::Shrub => 0,
                    ParkPlantKind::Flowers => 1,
                    ParkPlantKind::GroundCover => 2,
                    _ => panic!("raised court planting exceeds the intended scale"),
                };
                plants[family] += 1;
            }
            assert!(remaining.is_empty());
        }
    }
    assert!(headings.len() >= 2 && seam);
    assert!(plants.iter().all(|&count| count > 0));
    println!("Plants by height group across the survey: {plants:?}");
}
