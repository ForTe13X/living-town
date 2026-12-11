use super::*;
use crate::{
    Terrain, region::LandUse, regional::POSTAL_COLLECTION_REGION_GENERATOR_VERSION,
    storeys::StoreyPosition,
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[test]
fn oilseed_parcels_fit_ordinary_county_access_and_preserve_earlier_layouts() {
    let mut compact = 0;
    let mut expanded = 0;
    let mut populated_seeds = 0;
    for seed in [42, 7, 81] {
        let world = RegionalWorld::new(seed).expect("latest generator remains valid");
        let prior = RegionalWorld::with_version(seed, POSTAL_COLLECTION_REGION_GENERATOR_VERSION)
            .expect("previous generator remains valid");
        assert!(prior.oilseed_presses().is_empty());
        assert_eq!(world.feed_mills(), prior.feed_mills());
        assert_eq!(world.livestock_farms(), prior.livestock_farms());
        populated_seeds += usize::from(!world.oilseed_presses().is_empty());
        let mut mills = BTreeSet::new();
        for site in world.oilseed_presses() {
            eprintln!(
                "seed {seed}: {:?} press {:?}, mill {:?}, raw {}, crop {}, road {}",
                site.tier,
                site.id,
                site.mill,
                site.raw.capacity,
                site.crop.len(),
                site.delivery_route.len(),
            );
            assert!(mills.insert(site.mill));
            let mill = world.feed_mill(site.mill).unwrap();
            assert_eq!(world.oilseed_press(site.id), Some(site));
            assert_eq!(world.oilseed_for_mill(site.mill), Some(site));
            assert_eq!(site.delivery_route.first(), Some(&site.exit));
            assert_eq!(site.delivery_route.last(), Some(&mill.entrance));
            assert_eq!(site.truck_route.first(), Some(&site.entrance));
            assert_eq!(site.truck_route.last(), Some(&site.exit));
            assert_ne!(site.entrance, site.exit);
            assert_eq!(site.staff_route.last(), site.operating_route.first());

            for &point in &site.delivery_route {
                assert!(world.atlas().county_road(point));
                assert!(world.oilseed_at(point).is_none());
                assert_eq!(world.tile(point), prior.tile(point));
                assert_eq!(world.tile(point).terrain, Terrain::Road);
            }
            for route in [
                &site.delivery_route,
                &site.truck_route,
                &site.staff_route,
                &site.operating_route,
                &site.receiving_route,
                &site.dispatch_route,
            ] {
                let grade = |point| world.atlas().sample(point).unwrap().elevation_m;
                assert!(route.windows(2).all(|pair| {
                    distance(pair[0], pair[1]) == 1 && grade(pair[0]).abs_diff(grade(pair[1])) <= 1
                }));
            }

            let truck_index = |point| site.truck_route.iter().position(|&p| p == point).unwrap();
            assert!(truck_index(site.receiving_truck) < truck_index(site.dispatch_truck));
            let aprons = [
                (site.receiving_route[0], site.receiving_truck),
                (*site.dispatch_route.last().unwrap(), site.dispatch_truck),
            ];
            for (walk, truck) in aprons {
                assert_eq!(distance(walk, truck), 3);
                assert_eq!(world.oilseed_at(walk), Some((site, OilseedTile::Staff)));
                assert_eq!(world.oilseed_at(truck), Some((site, OilseedTile::Vehicle)));
            }
            assert!(
                site.staff_route
                    .iter()
                    .skip(1)
                    .all(|p| !site.truck_route.contains(p))
            );
            assert_eq!(site.receiving_route.last(), Some(&site.raw.stand));
            assert_eq!(site.dispatch_route.first(), Some(&site.meal.stand));

            let position = |point| StoreyPosition { point, level: 0 };
            let storeys = site.building.resolved_storeys.as_deref().unwrap();
            let reachable = storeys.reachable_cells(position(site.id), |_| true);
            for door in [site.id, site.receiving_door, site.dispatch_door] {
                assert_eq!(world.oilseed_at(door), Some((site, OilseedTile::Door)));
                assert!(reachable.contains(&position(door)));
                assert_eq!(world.building_id_at(door), Some(site.id));
            }
            assert!(
                world
                    .buildings_in_chunk(site.id.chunk())
                    .contains(&site.building)
            );
            assert!(
                world
                    .oilseed_in_chunk(site.id.chunk())
                    .any(|candidate| candidate.id == site.id)
            );
            for station in [site.raw, site.press, site.meal, site.oil] {
                assert!(world.ground_detail_blocks_at(station.point));
                assert_eq!(world.building_id_at(station.point), Some(site.id));
                assert!(reachable.contains(&position(station.stand)));
                assert!(!world.ground_detail_blocks_at(station.stand));
                assert!(site.operating_route.contains(&station.stand));
            }
            let [dx, dy] = site.inward;
            for y in -1..=0 {
                for x in -1..=1 {
                    let p = Point::new(
                        site.press.point.x + dy * x + dx * y,
                        site.press.point.y - dx * x + dy * y,
                    );
                    assert_eq!(
                        world.oilseed_at(p),
                        Some((site, OilseedTile::Fixture(RoomKind::Workshop)))
                    );
                    assert!(world.ground_detail_blocks_at(p));
                }
            }
            let shell =
                (site.min.x.abs_diff(site.max.x) + 1) * (site.min.y.abs_diff(site.max.y) + 1);
            let (cells, height, crop_size, meal, oil) = match site.tier {
                OilseedTier::Compact => {
                    compact += 1;
                    (11 * 25, 5, 32, 9, 3)
                }
                OilseedTier::Expanded => {
                    expanded += 1;
                    (15 * 33, 7, 50, 18, 6)
                }
            };
            assert_eq!(shell, cells);
            assert_eq!(site.height, height);
            assert_eq!(site.crop.len(), crop_size);
            assert_eq!(usize::from(site.raw.capacity), 4 * (crop_size / 5));
            assert_eq!((site.meal.capacity, site.oil.capacity), (meal, oil));
            for &point in &site.crop {
                assert_eq!(world.oilseed_at(point), Some((site, OilseedTile::Crop)));
                assert_eq!(world.tile(point).terrain, Terrain::Field);
                assert_eq!(
                    world.atlas().sample(point).unwrap().land_use,
                    LandUse::Cropland
                );
                assert!(prior.oilseed_at(point).is_none());
                assert!(world.building_id_at(point).is_none());
            }
        }
    }
    assert!(compact > 0 && expanded > 0 && populated_seeds >= 2);
}
