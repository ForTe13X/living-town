use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    Point, RoomKind, Terrain,
    region::SettlementKind,
    regional::{
        COMPACT_TRADE_REGION_GENERATOR_VERSION, RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

#[test]
fn compact_nodes_keep_primary_sites_and_fit_public_private_and_goods_access() {
    let mut signed = BTreeSet::new();
    let mut fitted = 0;
    for seed in [42, 99_173] {
        let archived =
            RegionalWorld::with_version(seed, RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, COMPACT_TRADE_REGION_GENERATOR_VERSION).unwrap();
        let previous: BTreeMap<_, _> = archived.highstreet_compounds().map(|c| (c.id, c)).collect();
        for (id, &old) in &previous {
            assert_eq!(world.compound_for_building(*id), Some(old));
        }
        for compound in world
            .highstreet_compounds()
            .filter(|site| site.is_compact())
        {
            assert!(!previous.contains_key(&compound.id));
            let frontage = compound.highstreet_frontage.unwrap();
            let parcels = frontage.parcels.unwrap();
            let first_x = parcels
                .addresses
                .iter()
                .map(|a| a.min.x)
                .chain(compound.service_lane.iter().map(|p| p.x))
                .min()
                .unwrap();
            let end_x = parcels
                .addresses
                .iter()
                .map(|a| a.max.x)
                .chain(compound.service_lane.iter().map(|p| p.x + 1))
                .max()
                .unwrap();
            assert!((20..=21).contains(&(end_x - first_x)));
            assert!(first_x >= parcels.sources.iter().map(|p| p.left).min().unwrap());
            assert!(end_x <= parcels.sources.iter().map(|p| p.right).max().unwrap());
            let town = world
                .atlas()
                .sample(compound.id)
                .unwrap()
                .settlement
                .unwrap();
            if let Some(primary) = previous.values().find(|other| {
                world
                    .atlas()
                    .sample(other.id)
                    .unwrap()
                    .settlement
                    .unwrap()
                    .id
                    == town.id
            }) {
                assert!(matches!(
                    town.kind,
                    SettlementKind::Metro | SettlementKind::Regional
                ));
                let main = primary.highstreet_frontage.unwrap();
                assert_eq!(main.street.y, frontage.street.y);
                let primary_block = main.parcels.unwrap().sources[0].block;
                assert!(primary_block.x.abs_diff(parcels.sources[0].block.x) >= 2);
                for x in main.street.x.min(frontage.street.x)..=main.street.x.max(frontage.street.x)
                {
                    assert!(matches!(
                        world.tile(Point::new(x, main.street.y)).terrain,
                        Terrain::Road | Terrain::Bridge
                    ));
                }
            }
            let plan = |id: Point| {
                world
                    .buildings_in_chunk(id.chunk())
                    .into_iter()
                    .find(|p| p.id == id)
                    .unwrap()
            };
            for shop in [compound.produce, compound.stationery] {
                let building = plan(shop.entrance);
                let storeys = building.resolved_storeys.as_ref().unwrap();
                let at = |point| StoreyPosition { level: 0, point };
                let reached = storeys.reachable_cells(at(shop.entrance), |_| true);
                assert!(
                    [shop.receiving, shop.counter_side, shop.stock_side]
                        .iter()
                        .all(|&p| reached.contains(&at(p)))
                );
                let [dx, dy] = compound.forward;
                let rear = Point::new(shop.receiving.x + dx, shop.receiving.y + dy);
                assert!(compound.receiving_apron.contains(&rear));
                assert!(world.tile(rear).walkable());
            }
            let lobby = plan(compound.lobby);
            assert_eq!(lobby.dwellings.len(), 2);
            let storeys = lobby.resolved_storeys.as_ref().unwrap();
            assert_eq!(storeys.stairs.len(), 2);
            let reached = storeys.reachable_cells(
                StoreyPosition {
                    level: 0,
                    point: compound.lobby,
                },
                |_| true,
            );
            for unit in lobby.dwellings {
                assert!(reached.contains(&unit.entrance));
                let level = unit.entrance.level;
                for kind in [
                    RoomKind::Living,
                    RoomKind::Bath,
                    RoomKind::Kitchen,
                    RoomKind::Rest,
                ] {
                    assert!(unit.cells.iter().any(|&point| {
                        reached.contains(&StoreyPosition { level, point })
                            && storeys.floor(level).unwrap().cell(point)
                                == Some(FloorCellKind::Room(kind))
                    }));
                }
            }
            let [first, second] = compound.parking_bays;
            assert_ne!(first, second);
            for bay in [first, second] {
                assert!(
                    world
                        .parking_bays_in_chunk(bay.chunk())
                        .iter()
                        .any(|b| b.site == compound.id && b.center == bay)
                );
            }
            signed.insert(compound.forward);
            fitted += 1;
        }
    }
    assert!(fitted >= 12);
    assert_eq!(signed, BTreeSet::from([[0, -1], [0, 1]]));
    eprintln!("{fitted} compact nodes across the two seeds");
}
