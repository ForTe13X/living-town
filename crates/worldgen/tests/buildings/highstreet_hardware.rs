use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingPlan, Feature, Point, Terrain,
    regional::{
        HIGHSTREET_HARDWARE_REGION_GENERATOR_VERSION as VERSION, RegionalWorld, TractShopKind,
    },
};

fn building(world: &RegionalWorld, entrance: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(entrance.chunk())
        .into_iter()
        .find(|plan| plan.id == entrance)
        .expect("compound member")
}

#[test]
fn highstreet_hardware_fits_staging_and_preserves_three_independent_addresses() {
    let mut accepted = BTreeSet::new();
    for seed in [42, 731, 20261117, 99173] {
        let archived = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        let prior: BTreeMap<_, _> = archived
            .highstreet_compounds()
            .map(|site| (site.id, site))
            .collect();
        assert_eq!(prior.len(), current.highstreet_compounds().count());
        assert!(
            current
                .tract_compounds()
                .all(|site| site.hardware.is_none())
        );
        let mut retained_side_receiving = false;
        for site in current.highstreet_compounds() {
            let mut same_geometry = site.clone();
            same_geometry.hardware = None;
            assert_eq!(&same_geometry, prior[&site.id]);
            assert_eq!(
                site.shop_kind(site.produce.entrance),
                Some(TractShopKind::Produce)
            );
            assert_eq!(site.shop_kind(site.lobby), None);
            let shop = site.stationery;
            let Some(hardware) = &site.hardware else {
                assert_eq!(
                    site.shop_kind(shop.entrance),
                    Some(TractShopKind::Stationery)
                );
                retained_side_receiving |= site.side_receiving.is_some();
                continue;
            };

            accepted.insert(seed);
            let access = site.side_receiving.as_ref().unwrap();
            let [_, inward] = site.forward;
            let frontages = site.highstreet_frontage.unwrap().parcels.unwrap();
            let second = frontages.addresses[2];
            assert!(!site.is_compact() && second.max.x - second.min.x >= 8);
            assert_eq!(
                current.tract_shop_kind(shop.entrance),
                Some(TractShopKind::Hardware)
            );
            assert_eq!(
                archived.tract_shop_kind(shop.entrance),
                Some(TractShopKind::Stationery)
            );
            // Signed grade, storeys, doors and all fixture addresses survive the use selection.
            for address in frontages.addresses {
                assert_eq!(
                    building(&current, address.entrance),
                    building(&archived, address.entrance)
                );
            }

            let route = &hardware.receiving_route;
            assert_eq!(route.first(), Some(&access.sidewalk));
            assert!(route.contains(&access.apron));
            assert!(route.contains(&shop.receiving));
            assert_eq!(route.last(), Some(&shop.stock_side));
            assert_eq!(current.tile(shop.receiving).feature, Some(Feature::Door));
            for pair in route.windows(2) {
                assert_eq!(distance(pair[0], pair[1]), 1);
                assert!(
                    current
                        .tile(pair[0])
                        .elevation
                        .abs_diff(current.tile(pair[1]).elevation)
                        <= 1
                );
            }
            let threshold = route.iter().position(|&p| p == shop.receiving).unwrap();
            for &p in &route[..threshold] {
                assert_eq!(current.tile(p).terrain, Terrain::Pavement);
                assert!(!current.ground_detail_blocks_at(p));
            }
            let interior = building(&current, shop.entrance);
            let floor = interior
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(0)
                .unwrap();
            for &p in &route[threshold + 1..] {
                assert!(floor.cell(p).is_some_and(|c| c.walkable()));
                assert!(floor.props.iter().all(|fixture| fixture.point != p));
            }
            assert!(route[..threshold].contains(&hardware.loading_approach));

            let min = hardware.loading_min;
            let max = hardware.loading_max;
            assert_eq!((max.x - min.x, max.y - min.y), (2, 2));
            assert!(second.min.x < min.x && max.x < second.max.x);
            let pad: Vec<_> = (min.x..max.x)
                .flat_map(|x| (min.y..max.y).map(move |y| Point::new(x, y)))
                .collect();
            assert!(
                pad.iter()
                    .any(|&p| distance(p, hardware.loading_approach) == 1)
            );
            for p in pad {
                assert!(site.receiving_apron.binary_search(&p).is_ok());
                assert_eq!(current.tile(p), archived.tile(p));
                assert!(!route.contains(&p));
                assert!(!access.paved(p));
                for door in [shop.receiving, site.produce.receiving] {
                    assert!(
                        p.x.abs_diff(door.x) > 1 || !(1..=3).contains(&((p.y - door.y) * inward))
                    );
                }
            }
        }
        assert!(
            retained_side_receiving,
            "seed {seed} retains independent stationery sites"
        );
    }
    assert!(accepted.len() >= 2, "fits sampled across {accepted:?}");
}

fn distance(from: Point, to: Point) -> u32 {
    from.x.abs_diff(to.x) + from.y.abs_diff(to.y)
}
