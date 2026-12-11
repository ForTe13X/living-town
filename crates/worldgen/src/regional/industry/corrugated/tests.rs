use std::collections::BTreeSet;

use super::*;
use crate::{
    PropRole, RoomKind,
    regional::CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, StoreyPosition},
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[test]
fn corrugated_converters_preserve_industrial_approaches_and_fitted_factory_stock() {
    let mut tiers = Vec::new();
    for seed in [42, 81] {
        let world = RegionalWorld::new(seed).unwrap();
        let links: Vec<_> = world.corrugated_links().collect();
        assert!(
            !links.is_empty(),
            "seed {seed} admits a normal packaging supply"
        );
        for link in &links {
            eprintln!(
                "seed {seed}: {:?} converter {:?} to preserves {:?}, signed freight {} m",
                link.tier,
                link.converter,
                link.factory,
                link.truck_route.len() - 1,
            );
        }
        let archived =
            RegionalWorld::with_version(seed, CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION)
                .unwrap();
        assert!(archived.corrugated_links().next().is_none());
        assert_eq!(world.construction_pairs(), archived.construction_pairs());
        assert_eq!(world.oilseed_presses(), archived.oilseed_presses());
        assert_eq!(
            world.machine_shop_freights().collect::<Vec<_>>(),
            archived.machine_shop_freights().collect::<Vec<_>>(),
        );

        let mut seen = BTreeSet::new();
        for link in links {
            tiers.push(link.tier);
            assert!(seen.insert(link.converter));
            assert!(seen.insert(link.factory));
            assert_eq!(world.corrugated_link(link.converter), Some(link));
            assert_eq!(world.corrugated_link(link.factory), Some(link));
            let source = world.industrial_site_at(link.converter).unwrap();
            let sink = world.industrial_site_at(link.factory).unwrap();
            assert_eq!(source.kind, IndustryKind::Warehouse);
            assert_eq!(source.factory, None);
            assert!(source.stockist_steel_contacts().is_none());
            assert_eq!(sink.factory, Some(FactorySector::FoodProcessing));
            assert_eq!(link.line_inward, source.forward);

            assert_eq!(
                link.truck_route.len(),
                link.truck_route.iter().collect::<BTreeSet<_>>().len()
            );
            let source_park = link.truck_route[0];
            let sink_park = *link.truck_route.last().unwrap();
            for (park, site) in [(source_park, source), (sink_park, sink)] {
                assert_eq!(distance(park, site.loading_door), 4);
                assert_eq!(site.tile(park), Some(IndustryTile::Yard));
            }
            let grade = |p| world.atlas().sample(p).unwrap().elevation_m;
            assert!(link.truck_route.windows(2).all(|pair| {
                distance(pair[0], pair[1]) == 1 && grade(pair[0]).abs_diff(grade(pair[1])) <= 1
            }));
            assert!(link.truck_route.iter().all(|&p| {
                let cell = world.tile(p);
                cell == archived.tile(p)
                    && matches!(cell.terrain, Terrain::Road | Terrain::Pavement)
                    && cell.feature.is_none()
                    && world.atlas().is_dry_ground(p)
            }));
            assert!(
                link.truck_route.contains(&source.access)
                    && link.truck_route.contains(&sink.access)
            );

            let position = |point| StoreyPosition { point, level: 0 };
            for (site, stations) in [
                (
                    source,
                    &[link.intake, link.line, link.trim, link.dispatch][..],
                ),
                (sink, &[link.receiver, link.packing][..]),
            ] {
                let plan = site.plan();
                let original = archived.industrial_site_at(site.id).unwrap();
                let old_plan = original.plan();
                assert_eq!(plan.tiles, old_plan.tiles);
                assert_eq!(plan.door, old_plan.door);
                assert_eq!(site.loading_door, original.loading_door);
                assert_eq!(site.stockroom_door, original.stockroom_door);
                assert_eq!(site.access, original.access);
                assert_eq!(site.apron, original.apron);
                assert_eq!((site.min, site.max), (original.min, original.max));
                let storeys = plan.resolved_storeys.as_deref().unwrap();
                let floor = storeys.floor(0).unwrap();
                for door in [site.id, site.loading_door, site.stockroom_door] {
                    let reachable = storeys.reachable_cells(position(door), |_| true);
                    for station in stations {
                        assert!(reachable.contains(&position(station.stand)));
                        assert!(world.ground_detail_blocks_at(station.point));
                        assert!(!world.ground_detail_blocks_at(station.stand));
                        assert_eq!(
                            floor
                                .props
                                .iter()
                                .find(|p| p.point == station.point)
                                .map(|p| p.role),
                            Some(PropRole::MachineFrame),
                        );
                    }
                }
                assert!(site.tiles().zip(original.tiles()).all(|((p, a), (q, b))| {
                    p == q && std::mem::discriminant(&a) == std::mem::discriminant(&b)
                }));
                if site.id == sink.id {
                    assert_eq!(
                        site.machines().collect::<Vec<_>>(),
                        original.machines().collect::<Vec<_>>()
                    );
                    assert_eq!(
                        site.workcells().collect::<Vec<_>>(),
                        original.workcells().collect::<Vec<_>>()
                    );
                    assert_eq!(plan.room_tiles, old_plan.room_tiles);
                    assert!(old_plan.props.iter().all(|old| floor.props.contains(old)));
                    assert_eq!(
                        floor.cell(link.preserves),
                        Some(FloorCellKind::Room(RoomKind::Storage))
                    );
                    assert!(
                        old_plan
                            .props
                            .iter()
                            .any(|p| p.point == link.preserves && p.role == PropRole::Shelf)
                    );
                    assert_eq!(distance(link.preserves, link.packing.stand), 1);
                    assert_ne!(link.preserves, link.packing.point);
                    assert_ne!(link.preserves, link.receiver.point);
                }
            }
            let m = link.line.point;
            let [dx, dy] = link.line_inward;
            for z in -2..=3 {
                for x in -1..=1 {
                    let p = Point::new(m.x + dy * x + dx * z, m.y - dx * x + dy * z);
                    assert!(world.ground_detail_blocks_at(p));
                    assert_eq!(source.tile(p), Some(IndustryTile::Room(RoomKind::Workshop)));
                }
            }
            assert_eq!(link.line.stand, Point::new(m.x + dy * 2, m.y - dx * 2));
        }
        for &site in world.industrial_sites() {
            if !seen.contains(&site.id) {
                assert_eq!(archived.industrial_site_at(site.id), Some(site));
            }
        }
    }
    assert!(tiers.contains(&CorrugatedTier::Compact));
    assert!(tiers.contains(&CorrugatedTier::Extended));
}
