use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Feature, Point, Terrain,
    regional::{
        MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION, MILL_GALLERY_REGION_GENERATOR_VERSION,
        RegionalWorld, WORKS_PASSAGE_REGION_GENERATOR_VERSION, WorksDistrictKind, WorksSurface,
        WorksTenantKind,
    },
    storeys::FloorCellKind,
};

#[test]
fn mixed_frontage_and_sparse_estates_have_indexed_tenants_and_three_walkable_routes() {
    let world = RegionalWorld::new(170219).unwrap();
    let mut cache = BTreeMap::new();
    let mut kinds = BTreeSet::new();
    let mut dense = 0;
    let mut sparse = 0;
    let mut fenced = 0;
    let mut footprints = BTreeSet::new();
    for district in world.works_districts() {
        let site = world
            .industrial_sites()
            .iter()
            .find(|s| s.id == district.mill)
            .unwrap();
        assert!(site.mill_gallery().is_some());
        assert_eq!(world.tile(district.road).terrain, Terrain::Road);
        assert!(world.atlas().roads().iter().any(|l| world.road_link_covers(
            l.from,
            l.to,
            district.road
        )));
        match district.kind {
            WorksDistrictKind::ArterialBlock => {
                dense += 1;
                assert_eq!(district.tenants.len(), 8);
            }
            WorksDistrictKind::DepotEstate => {
                sparse += 1;
                assert_eq!(district.tenants.len(), 1);
            }
        }
        for a in &district.tenants {
            kinds.insert(a.tenant.kind);
            let plan = a.plan();
            for c in &plan
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(0)
                .unwrap()
                .cells
            {
                let p = c.point;
                assert!(footprints.insert(p));
                let ground = world.tile(p);
                assert_eq!(ground.terrain, Terrain::Floor);
                assert_eq!(
                    ground.feature,
                    match c.kind {
                        FloorCellKind::Door => Some(Feature::Door),
                        FloorCellKind::Wall => Some(Feature::Wall),
                        _ => None,
                    }
                );
                assert_eq!(world.building_id_at(p), Some(plan.id));
                assert_eq!(world.works_tenant_at(p).unwrap().tenant.door, plan.id);
                assert_eq!(world.works_surface_at(p), None);
                let (chunk, ids) = cache.entry(p.chunk()).or_insert_with(|| {
                    (
                        world.chunk(p.chunk()),
                        world
                            .buildings_in_chunk(p.chunk())
                            .into_iter()
                            .map(|v| v.id)
                            .collect::<Vec<_>>(),
                    )
                });
                assert_eq!(chunk.tile(p), Some(ground));
                assert_eq!(ids.iter().filter(|id| **id == plan.id).count(), 1);
            }
            for (route, start, end) in [
                (&a.public_route, district.road, a.tenant.door),
                (&a.service_route, district.road, a.tenant.service_door()),
                (
                    &a.mill_delivery_route,
                    site.loading_door,
                    a.tenant.service_door(),
                ),
            ] {
                assert_eq!(route[0], start);
                assert_eq!(route.last(), Some(&end));
                for pair in route.windows(2) {
                    assert_eq!(
                        pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y),
                        1
                    );
                }
                for &p in &route[1..route.len() - 1] {
                    let tile = world.tile(p);
                    assert!(
                        matches!(tile.terrain, Terrain::Pavement | Terrain::Road)
                            && tile.walkable(),
                        "{p:?} {tile:?}"
                    );
                    assert!(!world.ground_detail_blocks_at(p));
                    assert!(world.works_fence_at(p).is_none());
                }
            }
        }
        let [dx, dy] = site.forward;
        let at = |u: i32| {
            Point::new(
                site.access.x + 5 * dx + u * dy,
                site.access.y + 5 * dy - u * dx,
            )
        };
        if world.works_fence_at(at(-5)).is_some() {
            fenced += 1;
            assert_eq!(district.kind, WorksDistrictKind::ArterialBlock);
            for u in [-8, -7, -6, -5, 6, 7, 8, 9] {
                let p = at(u);
                assert_eq!(world.works_fence_at(p), Some([dy, -dx]));
                assert_eq!(
                    world.works_surface_at(p),
                    Some(WorksSurface::GravelShoulder)
                );
                assert_eq!(world.tile(p).feature, Some(Feature::Wall));
                assert!(!world.tile(p).walkable());
                assert!(world.works_fences_in_chunk(p.chunk()).any(|(q, _)| q == p));
                assert!(
                    world
                        .works_surfaces_in_chunk(p.chunk())
                        .any(|(q, _)| q == p)
                );
                assert_eq!(world.chunk(p.chunk()).tile(p), Some(world.tile(p)));
            }
            for u in -4..=5 {
                let p = at(u);
                assert!(world.works_fence_at(p).is_none());
                assert_eq!(world.tile(p).terrain, Terrain::Road);
                assert!(world.tile(p).walkable());
            }
        }
    }
    assert_eq!((dense, sparse, fenced), (1, 2, 1));
    assert_eq!(
        kinds,
        BTreeSet::from([
            WorksTenantKind::Office,
            WorksTenantKind::Warehouse,
            WorksTenantKind::Retail,
            WorksTenantKind::Service
        ])
    );
}

#[test]
fn archived_hosts_keep_their_short_drive_and_other_industries_keep_their_program() {
    let seed = 191;
    let old = RegionalWorld::with_version(seed, MILL_GALLERY_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::new(seed).unwrap();
    assert!(old.works_districts().is_empty());
    let hosts: BTreeMap<_, _> = old
        .industrial_sites()
        .iter()
        .map(|s| (s.access, s))
        .collect();
    let mut moved = 0;
    for site in new.industrial_sites() {
        let prior = hosts[&site.access];
        if prior.id == site.id {
            assert_eq!(
                (
                    prior.id,
                    prior.access,
                    prior.apron,
                    prior.loading_door,
                    prior.stockroom_door,
                    prior.min,
                    prior.max,
                    prior.forward,
                    prior.kind,
                    prior.mill_gallery().is_some(),
                ),
                (
                    site.id,
                    site.access,
                    site.apron,
                    site.loading_door,
                    site.stockroom_door,
                    site.min,
                    site.max,
                    site.forward,
                    site.kind,
                    site.mill_gallery().is_some(),
                )
            );
            assert!(
                prior.factory == site.factory
                    || (prior.factory.is_none()
                        && site.factory == Some(worldgen::regional::FactorySector::Metalworking))
            );
            assert_eq!(prior.plan().tiles, site.plan().tiles);
        } else {
            assert!(prior.mill_gallery().is_some() && site.mill_gallery().is_some());
            assert_eq!(prior.factory, site.factory);
            assert_eq!(prior.forward, site.forward);
            assert_eq!(prior.plan().room_tiles.len(), site.plan().room_tiles.len());
            assert_eq!(
                prior.machines().map(|m| m.kind).collect::<Vec<_>>(),
                site.machines().map(|m| m.kind).collect::<Vec<_>>()
            );
            moved += 1;
        }
    }
    assert_eq!(moved, 3);
    for d in new.works_districts() {
        for a in &d.tenants {
            assert!(old.works_tenant_at(a.tenant.door).is_none());
            assert!(
                !old.buildings_in_chunk(a.tenant.door.chunk())
                    .iter()
                    .any(|p| p.id == a.tenant.door)
            );
        }
    }
}

#[test]
fn industrial_passages_fit_finished_frontages_without_taking_freight_space() {
    let mut headings = BTreeSet::new();
    let mut seams = 0;
    let mut passed = 0;
    for seed in [170219, 57241, 76423] {
        let archived =
            RegionalWorld::with_version(seed, MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, WORKS_PASSAGE_REGION_GENERATOR_VERSION).unwrap();
        let mut chunks = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (district, previous) in world
            .works_districts()
            .iter()
            .zip(archived.works_districts())
        {
            assert!(previous.passages.is_empty());
            assert_eq!(
                (district.mill, district.road),
                (previous.mill, previous.road)
            );
            assert_eq!(district.tenants.len(), previous.tenants.len());
            if district.kind == WorksDistrictKind::DepotEstate {
                assert!(district.passages.is_empty());
            }
            let mut protected = BTreeSet::new();
            for (address, prior) in district.tenants.iter().zip(&previous.tenants) {
                assert_eq!(address.tenant, prior.tenant);
                assert_eq!(address.loading_bay(), prior.loading_bay());
                assert!(address.plan().resolved_storeys == prior.plan().resolved_storeys);
                assert!(address.plan().props == prior.plan().props);
                assert_eq!(address.public_route, prior.public_route);
                assert_eq!(address.service_route, prior.service_route);
                assert_eq!(address.mill_delivery_route, prior.mill_delivery_route);
                protected.extend(&address.public_route);
                protected.extend(&address.service_route);
                protected.extend(&address.mill_delivery_route);
                if let Some(bay) = address.loading_bay() {
                    protected.extend(bay.approaches);
                    protected.extend(bay.staging);
                }
            }
            for passage in &district.passages {
                headings.insert(passage.inward);
                passed += 1;
                for (landing, role) in [
                    (passage.public_landing, WorksSurface::Footway),
                    (passage.service_landing(), WorksSurface::ServiceLane),
                ] {
                    for col in 0..i32::from(passage.width) {
                        let [x, y] = passage.along;
                        let p = Point::new(landing.x + x * col, landing.y + y * col);
                        assert_eq!(archived.works_surface_at(p), Some(role));
                        assert_eq!(world.works_surface_at(p), Some(role));
                        assert!(world.tile(p).walkable() && !world.ground_detail_blocks_at(p));
                    }
                }
                for p in passage.cells() {
                    assert!(seen.insert(p) && !protected.contains(&p));
                    assert!(archived.works_surface_at(p).is_none());
                    assert!(matches!(
                        archived.tile(p).terrain,
                        Terrain::Grass | Terrain::Field
                    ));
                    assert_eq!(
                        world.works_surface_at(p),
                        Some(WorksSurface::PedestrianPassage)
                    );
                    assert_eq!(world.works_passage_at(p), Some(passage));
                    assert_eq!(world.tile(p).terrain, Terrain::Pavement);
                    assert!(!world.ground_detail_blocks_at(p));
                    let chunk = chunks
                        .entry(p.chunk())
                        .or_insert_with(|| world.chunk(p.chunk()));
                    assert_eq!(chunk.tile(p), Some(world.tile(p)));
                    assert_eq!(
                        world
                            .works_surfaces_in_chunk(p.chunk())
                            .filter(|&(at, _)| at == p)
                            .count(),
                        1
                    );
                }
                seams += usize::from(
                    passage.public_landing.chunk() != passage.service_landing().chunk(),
                );
                println!(
                    "seed {seed}, mill {:?}, {passage:?}, service {:?}",
                    district.mill,
                    passage.service_landing()
                );
            }
        }
        assert_eq!(
            world.works_districts().len(),
            archived.works_districts().len()
        );
    }
    assert!(passed >= 3 && headings.len() >= 2 && seams > 0);
    println!(
        "{passed} fitted passages, {} signed directions, {seams} chunk seams",
        headings.len()
    );
}
