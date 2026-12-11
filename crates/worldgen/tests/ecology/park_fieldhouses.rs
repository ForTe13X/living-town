use std::collections::BTreeSet;

use worldgen::{
    CivicSite, Feature, Point, Terrain,
    regional::{
        NeighborhoodPark, PARK_FIELDHOUSE_REGION_GENERATOR_VERSION, ParkFieldhouseAccess,
        ParkFieldhouseSurface, RECREATION_CENTER_REGION_GENERATOR_VERSION, RecreationFixture,
        RegionalWorld, TractParcel, TractParcelKind, TractTile,
    },
    storeys::StoreyPosition,
};

fn shift(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}

fn heading(a: Point, b: Point) -> [i32; 2] {
    [b.x - a.x, b.y - a.y]
}

fn across(heading: [i32; 2]) -> [i32; 2] {
    [heading[1], -heading[0]]
}

fn grade(world: &RegionalWorld, point: Point) -> u16 {
    world.atlas().sample(point).unwrap().elevation_m
}

fn clear_pavement(world: &RegionalWorld, point: Point) {
    let tile = world.tile(point);
    assert_eq!(tile.terrain, Terrain::Pavement, "{point:?}");
    assert!(tile.walkable(), "blocked pavement at {point:?}");
    assert!(!world.ground_detail_blocks_at(point), "detail at {point:?}");
}

fn assert_walk(world: &RegionalWorld, walk: &[Point]) {
    assert!(walk.len() >= 2);
    assert_eq!(walk.iter().collect::<BTreeSet<_>>().len(), walk.len());
    for pair in walk.windows(2) {
        assert_eq!(
            pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y),
            1
        );
        assert!(grade(world, pair[0]).abs_diff(grade(world, pair[1])) <= 1);
    }
}

fn assert_public(
    archived: &RegionalWorld,
    world: &RegionalWorld,
    site: CivicSite,
    access: &ParkFieldhouseAccess,
    park: &NeighborhoodPark,
    parcels: &[TractParcel],
    role: &impl Fn(Point) -> Option<TractTile>,
) {
    assert_eq!(access.public_walk.first(), Some(&access.park_gate));
    assert_eq!(access.public_walk.last(), Some(&site.id));
    assert_eq!(access.sidewalk_mouth, site.access);
    assert!(park.entrances.contains(&access.park_gate));
    assert!(park.entrance_steps().iter().all(Option::is_some));
    assert_walk(world, &access.public_walk);

    let (retained, apron) = access.public_walk.split_at(
        access
            .public_walk
            .iter()
            .position(|&p| p == site.access)
            .unwrap()
            + 1,
    );
    assert_eq!(role(site.access), Some(TractTile::Sidewalk));
    for &point in retained {
        assert!(matches!(
            role(point),
            Some(TractTile::Path | TractTile::Sidewalk)
        ));
        assert_eq!(world.tile(point), archived.tile(point), "{point:?}");
        assert_eq!(world.park_fieldhouse_surface_at(point), None);
        clear_pavement(world, point);
    }
    let porch = shift(site.id, site.forward, -1);
    assert!(apron.len() >= 3);
    assert_eq!(apron[apron.len() - 2], porch);
    for &point in &apron[..apron.len() - 2] {
        assert_eq!(
            world.park_fieldhouse_surface_at(point),
            Some(ParkFieldhouseSurface::Walk)
        );
        assert_eq!(archived.tile(point).terrain, Terrain::Grass);
        clear_pavement(world, point);
    }
    assert_eq!(
        world.park_fieldhouse_surface_at(porch),
        Some(ParkFieldhouseSurface::Terrace)
    );
    clear_pavement(world, porch);

    let home = parcels
        .iter()
        .find(|parcel| parcel.id == access.neighborhood_walk[0])
        .expect("home at the source of the neighborhood walk");
    assert_eq!(home.kind, TractParcelKind::Home);
    assert!(park.frontages.contains(&home.id));
    assert_eq!(access.neighborhood_walk[1], home.approach);
    assert_eq!(world.building_id_at(home.id), Some(home.id));
    assert!(
        park.entrances
            .contains(access.neighborhood_walk.last().unwrap())
    );
    assert_walk(world, &access.neighborhood_walk);
    for &point in &access.neighborhood_walk[1..] {
        assert!(matches!(
            role(point),
            Some(TractTile::Path | TractTile::Sidewalk)
        ));
        assert_eq!(world.tile(point), archived.tile(point), "{point:?}");
        clear_pavement(world, point);
    }
    for &index in &[-2, 2] {
        let post = shift(porch, across(site.forward), index);
        assert_eq!(
            world.park_fieldhouse_surface_at(post),
            Some(ParkFieldhouseSurface::Terrace)
        );
        assert_eq!(world.tile(post).terrain, Terrain::Pavement);
        assert!(
            world.ground_detail_blocks_at(post),
            "missing post at {post:?}"
        );
        assert_eq!(world.building_id_at(post), None);
    }
}

fn assert_rear(
    archived: &RegionalWorld,
    world: &RegionalWorld,
    site: CivicSite,
    access: &ParkFieldhouseAccess,
    road: [u32; 2],
    role: &impl Fn(Point) -> Option<TractTile>,
) {
    let path = &access.rear_walk;
    assert_eq!(path.first(), Some(&site.staff_entrance));
    assert_eq!(path[1], shift(site.staff_entrance, site.forward, 1));
    assert_eq!(path.last(), Some(&access.street_edge));
    assert!(path.len() <= 25);
    assert_walk(world, path);

    let paving: BTreeSet<_> = access.service_paving.iter().copied().collect();
    let crossing: BTreeSet<_> = access.retained_crossing.iter().copied().collect();
    assert!(!paving.is_empty());
    assert!(matches!(crossing.len(), 3 | 6));
    assert_eq!(paving.len(), access.service_paving.len());
    assert_eq!(crossing.len(), access.retained_crossing.len());
    assert!(paving.is_disjoint(&crossing));
    assert!(
        access
            .public_walk
            .iter()
            .all(|point| !paving.contains(point))
    );

    for &point in &paving {
        assert_eq!(archived.tile(point).terrain, Terrain::Grass, "{point:?}");
        assert!(archived.neighborhood_park_at(point).is_none());
        assert_eq!(archived.building_id_at(point), None);
        assert_eq!(world.building_id_at(point), None);
        assert!(!world.parking_pavement_at(point));
        assert_eq!(
            world.park_fieldhouse_surface_at(point),
            Some(ParkFieldhouseSurface::Service)
        );
        clear_pavement(world, point);
    }
    for &point in &crossing {
        assert_eq!(role(point), Some(TractTile::Sidewalk));
        assert_eq!(world.tile(point), archived.tile(point), "{point:?}");
        assert_eq!(world.park_fieldhouse_surface_at(point), None);
        clear_pavement(world, point);
    }

    let street_forward = heading(path[path.len() - 2], access.street_edge);
    let street = [-1, 0, 1].map(|x| shift(access.street_edge, across(street_forward), x));
    for point in street {
        assert_eq!(world.tile(point).terrain, Terrain::Road, "{point:?}");
        assert_eq!(world.tile(point), archived.tile(point), "{point:?}");
        assert_eq!(world.park_fieldhouse_surface_at(point), None);
        assert!(
            role(point) == Some(TractTile::Street)
                || world.road_link_covers(road[0], road[1], point)
        );
    }
    let mut turns = 0;
    for triple in path.windows(3) {
        let point = triple[1];
        let inbound = heading(triple[0], point);
        let outbound = heading(point, triple[2]);
        let band = [-1, 0, 1].map(|x| shift(point, across(inbound), x));
        if crossing.contains(&point) {
            assert_eq!(inbound, street_forward);
            assert_eq!(outbound, street_forward);
            assert!(band.iter().all(|p| crossing.contains(p)));
        } else {
            assert!(band.iter().all(|p| paving.contains(p)));
            assert!(world.neighborhood_park_at(point).is_none());
            if inbound != outbound {
                turns += 1;
                for x in -1..=1 {
                    for y in -1..=1 {
                        assert!(paving.contains(&Point::new(point.x + x, point.y + y)));
                    }
                }
            }
        }
    }
    assert!(turns <= 1);
    let grade_cells: BTreeSet<_> = paving
        .into_iter()
        .chain(crossing)
        .chain(street)
        .chain([site.staff_entrance])
        .collect();
    let elevations = grade_cells.iter().map(|&point| grade(world, point));
    assert!(elevations.clone().max().unwrap() - elevations.min().unwrap() <= 2);
    for &point in &grade_cells {
        for direction in [[1, 0], [0, 1]] {
            let neighbor = shift(point, direction, 1);
            if grade_cells.contains(&neighbor) {
                assert!(grade(world, point).abs_diff(grade(world, neighbor)) <= 1);
            }
        }
    }
}

fn assert_building(archived: &RegionalWorld, world: &RegionalWorld, site: CivicSite) {
    for (point, kind) in site.tiles().filter(|(_, kind)| kind.is_building()) {
        assert_eq!(
            world.building_id_at(point),
            Some(site.id),
            "{kind:?} at {point:?}"
        );
        assert!(
            world
                .civic_site_at(point)
                .is_some_and(CivicSite::is_park_fieldhouse)
        );
        assert_eq!(archived.building_id_at(point), None);
        assert!(archived.neighborhood_park_at(point).is_none());
    }
    for door in [site.id, site.staff_entrance] {
        assert_eq!(world.tile(door).feature, Some(Feature::Door));
    }
    let plan = world
        .buildings_in_chunk(site.id.chunk())
        .into_iter()
        .find(|plan| plan.id == site.id)
        .expect("park fieldhouse in the normal building index");
    assert_eq!(plan.door, site.id);
    let storeys = plan.resolved_storeys.as_deref().unwrap();
    let facility = site.recreation().unwrap();
    assert_eq!(
        site.recreation_fixture_at(facility.ball_cart),
        Some(RecreationFixture::BallCart)
    );
    assert_eq!(world.building_id_at(facility.cart_contact), Some(site.id));
    assert!(world.ground_detail_blocks_at(facility.ball_cart));
    assert!(!world.ground_detail_blocks_at(facility.cart_contact));
    let at = |point| StoreyPosition { point, level: 0 };
    let from_staff = storeys.reachable_cells(at(site.staff_entrance), |pos| {
        pos == at(site.staff_entrance)
    });
    assert!(from_staff.contains(&at(facility.cart_contact)));
    assert!(!from_staff.contains(&at(site.id)));
}

fn assert_preserved(archived: &RegionalWorld, world: &RegionalWorld) {
    assert_eq!(archived.park_fieldhouses().count(), 0);
    let retained = world
        .civic_sites()
        .iter()
        .copied()
        .filter(|site| !site.is_park_fieldhouse())
        .collect::<Vec<_>>();
    assert_eq!(retained.as_slice(), archived.civic_sites());
    let local_roads = world.settlement_tracts() == archived.settlement_tracts()
        && world.urban_districts() == archived.urban_districts();
    assert!(local_roads, "an existing tract or district record changed");
}

#[test]
fn ordinary_park_fieldhouses_link_existing_homes_and_separate_rear_access() {
    for seed in [42, 731] {
        let archived =
            RegionalWorld::with_version(seed, RECREATION_CENTER_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, PARK_FIELDHOUSE_REGION_GENERATOR_VERSION).unwrap();
        assert_preserved(&archived, &world);

        let fieldhouses: Vec<_> = world.park_fieldhouses().collect();
        assert!(
            !fieldhouses.is_empty(),
            "no fitted fieldhouse for seed {seed}"
        );
        for access in fieldhouses {
            let site = world.civic_site_at(access.building).unwrap();
            assert!(site.is_park_fieldhouse());
            assert_eq!(world.park_fieldhouse_access(site.id), Some(access));
            let urban = world
                .urban_districts()
                .iter()
                .find(|district| district.id == access.district);
            let tract = world
                .settlement_tracts()
                .iter()
                .find(|tract| tract.id == access.district);
            let (park, parcels, road) = if let Some(district) = urban {
                (
                    district.parks().find(|park| park.center == access.park),
                    &district.parcels,
                    district.road,
                )
            } else {
                let tract = tract.expect("park fieldhouse district");
                (
                    tract
                        .park
                        .as_ref()
                        .filter(|park| park.center == access.park),
                    &tract.parcels,
                    tract.road,
                )
            };
            let park = park.expect("fieldhouse faces an existing park");
            let role = |p| {
                urban
                    .and_then(|district| district.tile(p))
                    .or_else(|| tract.and_then(|tract| tract.tile(p)))
            };

            assert_public(&archived, &world, site, access, park, parcels, &role);
            assert_rear(&archived, &world, site, access, road, &role);
            assert_building(&archived, &world, site);
            for (point, _) in park.tiles() {
                assert_eq!(
                    world.tile(point),
                    archived.tile(point),
                    "park surface changed at {point:?}"
                );
                assert_eq!(world.park_fieldhouse_surface_at(point), None);
            }
            for parcel in parcels {
                for point in parcel.donor_tiles().chain([parcel.id, parcel.approach]) {
                    assert_eq!(
                        world.building_id_at(point),
                        archived.building_id_at(point),
                        "parcel owner at {point:?}"
                    );
                    assert_eq!(
                        world.tile(point),
                        archived.tile(point),
                        "parcel surface at {point:?}"
                    );
                }
            }
        }
    }
}
