use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    Feature, Point, RoomKind, Terrain,
    region::SettlementKind,
    regional::{
        RegionalWorld, TRACT_REGION_GENERATOR_VERSION, TractParcelKind, TractTile,
        URBAN_LINK_REGION_GENERATOR_VERSION, UrbanDistrict, UrbanRejection,
    },
    storeys::StoreyPosition,
};

#[test]
fn connected_urban_blocks_preserve_the_existing_network_and_move_each_home_once() {
    let mut block_ranges = BTreeSet::new();
    let mut site_housing_counts = BTreeSet::new();
    let mut tiers = BTreeSet::new();
    for seed in [42, 731, 20_261_117] {
        let old = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION).unwrap();
        let world = RegionalWorld::with_version(seed, URBAN_LINK_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(world.version(), URBAN_LINK_REGION_GENERATOR_VERSION);
        assert!(old.urban_districts().is_empty());
        assert_eq!(old.atlas().roads(), world.atlas().roads());
        assert_eq!(old.county_connections(), world.county_connections());
        assert_eq!(old.settlement_tracts(), world.settlement_tracts());
        assert_eq!(old.employment_estates(), world.employment_estates());
        assert_eq!(old.fringe_sites(), world.fringe_sites());
        assert_eq!(old.civic_sites(), world.civic_sites());

        let mut total = 0;
        for stats in world.urban_fit_statistics() {
            let rejected: usize = UrbanRejection::ALL
                .into_iter()
                .map(|reason| stats.rejected(reason))
                .sum();
            assert_eq!(stats.fitted + rejected, stats.evaluated);
            assert!(stats.evaluated <= stats.candidates);
            assert!(stats.activated <= stats.fitted && stats.fitted <= stats.ground_fitted);
            assert!(stats.activated <= stats.examined_settlements);
            assert!(stats.examined_settlements <= stats.eligible_settlements);
            assert_eq!(
                stats.activated,
                world
                    .urban_districts()
                    .iter()
                    .filter(|s| s.tier == stats.tier)
                    .count()
            );
            total += stats.activated;
        }
        assert_eq!(total, world.urban_districts().len());

        let mut all_donors = BTreeSet::new();
        let mut all_cells = BTreeSet::new();
        for site in world.urban_districts() {
            tiers.insert(site.tier);
            let public = check_street(&old, &world, site);
            let mask: BTreeSet<_> = site.tiles().map(|(point, _)| point).collect();
            assert!(mask.iter().all(|&p| all_cells.insert(p)));
            check_projection(&old, &world, site);
            for block in site.blocks {
                let area = (block.max.x - block.min.x) * (block.max.y - block.min.y);
                block_ranges.insert(if area >= 5_000 { 2 } else { 1 });
                assert!((1_700..=1_900).contains(&area) || (5_000..=6_500).contains(&area));
                for x in block.min.x..block.max.x {
                    for y in block.min.y..block.max.y {
                        assert!(!matches!(
                            site.tile(Point::new(x, y)),
                            None | Some(TractTile::Street | TractTile::Sidewalk)
                        ));
                    }
                }
                let homes = site
                    .parcels
                    .iter()
                    .filter(|parcel| {
                        parcel.kind == TractParcelKind::Home
                            && within(parcel.id, block.min, block.max)
                    })
                    .count();
                assert_eq!(homes, if area >= 5_000 { 3 } else { 2 });
            }
            let mut site_dwellings = 0;
            let mut footprint = BTreeSet::new();
            let mut street_sides = BTreeSet::new();
            for parcel in &site.parcels {
                street_sides.insert(parcel.forward);
                assert!(public.contains(&parcel.approach));
                assert_eq!(site.tile(parcel.approach), Some(TractTile::Path));
                let Some(plan) = parcel.plan() else {
                    assert_eq!(parcel.kind, TractParcelKind::Commons);
                    assert!(parcel.donor.is_none());
                    continue;
                };
                assert_eq!(plan.id, parcel.id);
                let [dx, dy] = parcel.forward;
                assert_eq!(
                    parcel.id,
                    Point::new(parcel.approach.x + dx, parcel.approach.y + dy)
                );
                assert_eq!(site.tile(parcel.id), Some(TractTile::Door));
                let storeys = plan.resolved_storeys.as_ref().unwrap();
                let open = storeys.reachable_cells(
                    StoreyPosition {
                        point: parcel.id,
                        level: 0,
                    },
                    |_| true,
                );
                for floor in &storeys.floors {
                    for cell in &floor.cells {
                        let fixture = floor.props.iter().any(|prop| prop.point == cell.point);
                        assert_eq!(
                            open.contains(&StoreyPosition {
                                point: cell.point,
                                level: floor.level
                            }),
                            cell.kind.walkable() && !fixture,
                            "parcel {:?}, floor {}, cell {cell:?}",
                            parcel.id,
                            floor.level,
                        );
                        if floor.level == 0 {
                            assert_eq!(world.ground_detail_blocks_at(cell.point), fixture);
                        }
                    }
                }
                for &point in &plan.tiles {
                    assert!(within(point, parcel.min, parcel.max));
                    assert!(footprint.insert(point));
                    assert_eq!(world.building_id_at(point), Some(parcel.id));
                }
                if let Some(donor) = parcel.donor {
                    assert_eq!(parcel.kind, TractParcelKind::Home);
                    assert!(parcel.compact_family().is_some());
                    assert!(all_donors.insert(donor));
                    let previous = old
                        .buildings_in_chunk(donor.chunk())
                        .into_iter()
                        .find(|plan| plan.id == donor)
                        .unwrap();
                    assert_eq!(plan.dwellings.len(), 1);
                    assert_eq!(plan.dwellings.len(), previous.dwellings.len());
                    assert_eq!(
                        previous.tiles.into_iter().collect::<BTreeSet<_>>(),
                        parcel.donor_tiles().collect()
                    );
                    assert!(parcel.donor_tiles().all(|point| {
                        world.urban_donor_at(point) == Some(donor)
                            && world.building_id_at(point).is_none()
                            && world.tile(point).terrain == Terrain::Grass
                            && world.tile(point).feature.is_none()
                    }));
                    assert!(
                        world
                            .buildings_in_chunk(donor.chunk())
                            .iter()
                            .all(|p| p.id != donor)
                    );
                    site_dwellings += plan.dwellings.len();
                } else {
                    assert_eq!(parcel.kind, TractParcelKind::Service);
                    assert!(plan.dwellings.is_empty());
                    for kind in [RoomKind::Meeting, RoomKind::Staff, RoomKind::Bath] {
                        assert!(plan.room_tiles.iter().any(|(_, room)| *room == kind));
                    }
                }
            }
            assert_eq!(street_sides.len(), 4);
            site_housing_counts.insert(site_dwellings);
        }
    }
    assert_eq!(block_ranges, BTreeSet::from([1, 2]));
    assert_eq!(site_housing_counts, BTreeSet::from([4, 6]));
    assert_eq!(
        tiers,
        BTreeSet::from([SettlementKind::Regional, SettlementKind::Metro])
    );
}

fn check_projection(old: &RegionalWorld, new: &RegionalWorld, site: &UrbanDistrict) {
    let mut chunks = BTreeMap::new();
    let mut crop = 0;
    for (point, role) in site.tiles() {
        let prior = old.tile(point);
        assert!(matches!(prior.terrain, Terrain::Grass | Terrain::Field));
        assert!(prior.feature.is_none());
        assert!(old.atlas().is_dry_ground(point));
        crop += usize::from(prior.terrain == Terrain::Field);
        let coord = point.chunk();
        let (chunk, plans) = chunks.entry(coord).or_insert_with(|| {
            assert!(new.urban_districts_in_chunk(coord).contains(&site));
            (new.chunk(coord), new.buildings_in_chunk(coord))
        });
        assert_eq!(new.urban_district_at(point).map(|s| s.id), Some(site.id));
        assert_eq!(new.urban_district_tile_at(point), Some(role));
        let replacement = new.tile(point);
        assert_eq!(chunk.tile(point), Some(replacement));
        assert_eq!(prior.elevation, replacement.elevation);
        let ground = match role {
            TractTile::Street => (Terrain::Road, None),
            TractTile::Sidewalk | TractTile::Path => (Terrain::Pavement, None),
            TractTile::Lawn | TractTile::Meadow => (Terrain::Grass, None),
            TractTile::Planting => (Terrain::Grass, Some(Feature::Wall)),
            TractTile::ParkBench { .. } | TractTile::PavilionPost => {
                (Terrain::Pavement, Some(Feature::Wall))
            }
            TractTile::Room(_) => (Terrain::Floor, None),
            TractTile::Wall => (Terrain::Floor, Some(Feature::Wall)),
            TractTile::Door => (Terrain::Floor, Some(Feature::Door)),
        };
        assert_eq!((replacement.terrain, replacement.feature), ground);
        assert_eq!(
            new.building_id_at(point),
            plans
                .iter()
                .find(|plan| plan.tiles.contains(&point))
                .map(|plan| plan.id)
        );
    }
    assert_eq!(site.converted_crop_m2, crop);
    assert!(crop <= 8_000);
}

fn check_street(old: &RegionalWorld, new: &RegionalWorld, site: &UrbanDistrict) -> BTreeSet<Point> {
    assert_ne!(site.accesses[0], site.accesses[1]);
    let circuit = site.street_loop();
    let centerline: BTreeSet<_> = site.street_centerline().into_iter().collect();
    assert_eq!(circuit.first(), circuit.last());
    assert_eq!(
        circuit.iter().copied().collect::<BTreeSet<_>>().len() + 1,
        circuit.len()
    );
    assert!(circuit.len() > 300);
    assert!(centerline.len() > circuit.len() + 70);
    assert!(circuit.iter().all(|&p| centerline.contains(&p)));
    assert!(cardinal_path(&circuit));
    assert!(
        centerline
            .iter()
            .all(|&p| new.tile(p).terrain == Terrain::Road)
    );
    let mut corners = BTreeSet::new();
    for (i, access) in site.accesses.into_iter().enumerate() {
        let approach = site.road_approach(i).unwrap();
        assert_eq!(approach.last(), Some(&access));
        assert!(cardinal_path(approach));
        assert!(approach.iter().all(|&point| {
            let prior = old.tile(point);
            matches!(prior.terrain, Terrain::Road | Terrain::Bridge)
                && new.tile(point) == prior
                && new.urban_district_at(point).is_none()
        }));
        let link = site.road_connection(i).unwrap();
        assert!(adjacent(access).contains(&link[0]));
        assert!(cardinal_path(&link));
        assert!(link.iter().all(|p| centerline.contains(p)));
        let corner = *link.last().unwrap();
        assert!(circuit.contains(&corner));
        assert!(corners.insert(corner));
        assert!(link[..link.len() - 1].iter().all(|p| !circuit.contains(p)));
    }
    let public = reachable(site.accesses[0], |p| {
        matches!(
            site.tile(p),
            Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
        )
    });
    assert!(centerline.iter().all(|point| public.contains(point)));
    for (point, role) in site.tiles() {
        if matches!(
            role,
            TractTile::Street | TractTile::Sidewalk | TractTile::Path
        ) {
            assert!(public.contains(&point), "isolated {role:?} cell {point:?}");
        }
    }
    for block in site.blocks {
        let road = |point| site.tile(point) == Some(TractTile::Street);
        for x in block.min.x..block.max.x {
            assert!(road(Point::new(x, block.min.y - 3)));
            assert!(road(Point::new(x, block.max.y + 2)));
        }
        for y in block.min.y..block.max.y {
            assert!(road(Point::new(block.min.x - 3, y)));
            assert!(road(Point::new(block.max.x + 2, y)));
        }
    }
    public
}

fn reachable(start: Point, allowed: impl Fn(Point) -> bool) -> BTreeSet<Point> {
    let mut visited = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        for point in adjacent(point) {
            if allowed(point) && visited.insert(point) {
                queue.push_back(point);
            }
        }
    }
    visited
}

fn cardinal_path(path: &[Point]) -> bool {
    path.windows(2)
        .all(|pair| adjacent(pair[0]).contains(&pair[1]))
}

fn adjacent(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn within(point: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}
