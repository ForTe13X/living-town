use std::collections::BTreeSet;

use worldgen::{
    IndustryTile, Point, Terrain,
    regional::{
        CIVIC_FORECOURT_REGION_GENERATOR_VERSION, FACTORY_YARD_REGION_GENERATOR_VERSION,
        FactorySector, FactoryYardRole, RegionalWorld,
    },
};

#[test]
fn generated_factory_aprons_keep_distinct_receiving_and_personnel_approaches() {
    for (seed, id, sector) in [
        (
            170219,
            Point::new(113667, 105496),
            FactorySector::WoodProducts,
        ),
        (
            57241,
            Point::new(35793, -214991),
            FactorySector::FoodProcessing,
        ),
        (
            21013,
            Point::new(46310, -205280),
            FactorySector::TextileMill,
        ),
    ] {
        let before = RegionalWorld::with_version(seed, CIVIC_FORECOURT_REGION_GENERATOR_VERSION)
            .expect("archived world");
        let after = RegionalWorld::with_version(seed, FACTORY_YARD_REGION_GENERATOR_VERSION)
            .expect("current world");
        assert_eq!(before.factory_yards().count(), 0);
        assert_eq!(before.industrial_sites(), after.industrial_sites());
        assert_eq!(
            before.works_districts().len(),
            after.works_districts().len()
        );
        assert!(
            before
                .catalogued_parking_bays()
                .eq(after.catalogued_parking_bays())
        );
        let mut protected = BTreeSet::new();
        let mut freight = BTreeSet::new();
        for (old, district) in before.works_districts().iter().zip(after.works_districts()) {
            assert_eq!(old.mill, district.mill);
            assert_eq!(old.tenants.len(), district.tenants.len());
            for (old, tenant) in old.tenants.iter().zip(&district.tenants) {
                assert_eq!(old.plan(), tenant.plan());
                assert_eq!(old.public_route, tenant.public_route);
                assert_eq!(old.service_route, tenant.service_route);
                assert_eq!(old.mill_delivery_route, tenant.mill_delivery_route);
                protected.extend(tenant.public_route.iter().copied());
                freight.extend(tenant.service_route.iter().copied());
                for receiving in tenant.receiving_routes() {
                    freight.extend(receiving.route.iter().copied());
                    if let Some(bay) = receiving.bay {
                        protected.extend(bay.approaches);
                        protected.extend(bay.staging);
                    }
                }
            }
        }
        protected.extend(freight.iter().copied());
        let yard = after
            .factory_yards()
            .find(|yard| yard.site.id == id)
            .expect("fitted yard");
        assert_eq!(yard.site.factory, Some(sector));
        let [dx, dy] = yard.site.forward;
        let anchor = yard.site.loading_door;
        let at = |side: i32, depth: i32| {
            Point::new(
                anchor.x + side * dy + depth * dx,
                anchor.y - side * dx + depth * dy,
            )
        };
        let expected: BTreeSet<_> = (-5..=-1)
            .flat_map(|depth| [-1, 0, 1].map(|side| at(side, depth)))
            .collect();
        assert_eq!(
            yard.loading.iter().copied().collect::<BTreeSet<_>>(),
            expected
        );
        assert_eq!(yard.staff.last(), Some(&Point::new(id.x - dx, id.y - dy)));
        assert!(
            yard.staff
                .windows(2)
                .all(|pair| pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1)
        );
        assert_eq!(
            yard.crossings.iter().copied().collect::<BTreeSet<_>>(),
            yard.staff
                .iter()
                .copied()
                .filter(|point| freight.contains(point))
                .collect()
        );
        let mut cells = BTreeSet::new();
        for (&point, role) in yard
            .loading
            .iter()
            .map(|p| (p, FactoryYardRole::Loading))
            .chain(yard.staff.iter().map(|p| {
                (
                    p,
                    if yard.crossings.contains(p) {
                        FactoryYardRole::Crossing
                    } else {
                        FactoryYardRole::Staff
                    },
                )
            }))
            .chain(
                yard.staging
                    .iter()
                    .flatten()
                    .map(|p| (p, FactoryYardRole::Staging)),
            )
        {
            assert!(cells.insert(point));
            assert_eq!(yard.site.tile(point), Some(IndustryTile::Yard));
            assert_eq!(before.tile(point), after.tile(point));
            assert_eq!(after.tile(point).terrain, Terrain::Pavement);
            assert!(after.tile(point).walkable());
            assert!(!after.ground_detail_blocks_at(point));
            assert!(!before.parking_pavement_at(point));
            assert_eq!(after.factory_yard_at(point), Some((yard, role)));
            assert!(role != FactoryYardRole::Staging || !protected.contains(&point));
        }
        let chunks: BTreeSet<_> = cells.iter().map(|p| p.chunk()).collect();
        for coord in chunks.into_iter().rev() {
            let chunk = after.chunk(coord);
            for &point in cells.iter().filter(|p| p.chunk() == coord) {
                assert_eq!(chunk.tile(point), Some(after.tile(point)));
            }
        }
    }
}
