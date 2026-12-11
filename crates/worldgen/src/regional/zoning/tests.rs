use super::*;
use crate::{Feature, RoomKind, storeys::FloorCellKind};
use std::collections::{BTreeSet, VecDeque};

#[test]
fn operators_have_open_yards_and_shops_have_walkable_sales_and_stock() {
    let old =
        RegionalWorld::with_version(21911, super::super::PUBLIC_VENUE_REGION_GENERATOR_VERSION)
            .unwrap();
    let world =
        RegionalWorld::with_version(21911, super::super::FRONTAGE_ZONE_REGION_GENERATOR_VERSION)
            .unwrap();
    let town = world
        .atlas
        .settlements()
        .iter()
        .find(|s| s.id == 11)
        .copied()
        .unwrap();
    for (zone, focus, kind) in [
        (
            FrontageZone::Works,
            Point::new(7110, -296547),
            FrontageYardKind::ServiceYard,
        ),
        (
            FrontageZone::HighStreet,
            Point::new(5936, -297769),
            FrontageYardKind::ShopCourt,
        ),
    ] {
        assert_eq!(old.frontage_zone_at(focus), None);
        assert_eq!(world.frontage_zone_at(focus), Some(zone));
        let min = Point::new(focus.x - 125, focus.y - 125);
        let max = Point::new(focus.x + 126, focus.y + 126);
        let original = old.district_frontages(town, min, max);
        let lots = world.district_frontages(town, min, max);
        let surviving: BTreeSet<_> = lots.iter().map(|lot| lot.door).collect();
        let site = original
            .iter()
            .filter(|lot| !surviving.contains(&lot.door))
            .find_map(|lot| world.frontage_yard_at(lot.door).filter(|s| s.kind == kind))
            .unwrap();
        assert_eq!(world.building_id_at(site.entrance), None);
        assert_eq!(world.building_id_at(site.operator), Some(site.operator));
        assert_eq!(old.building_id_at(site.entrance), Some(site.entrance));
        assert_eq!(old.frontage_yard_at(site.entrance), None);
        let chunks = BTreeSet::from([
            site.min.chunk(),
            Point::new(site.max.x - 1, site.max.y - 1).chunk(),
            site.curb.chunk(),
        ]);
        for chunk in chunks {
            let yards = world.frontage_yards_in_chunk(chunk);
            assert!(
                yards
                    .windows(2)
                    .all(|pair| pair[0].entrance < pair[1].entrance)
            );
            assert!(yards.contains(&site));
            assert!(old.frontage_yards_in_chunk(chunk).is_empty());
        }
        assert_eq!(world.tile(site.entrance).terrain, Terrain::Pavement);
        assert_eq!(
            world.chunk(site.entrance.chunk()).tile(site.entrance),
            Some(world.tile(site.entrance))
        );
        for y in site.entrance.y.min(site.street.y)..=site.entrance.y.max(site.street.y) {
            let p = Point::new(site.entrance.x, y);
            assert!(world.tile(p).walkable() && !world.ground_detail_blocks_at(p));
        }
        for x in site.operator.x.min(site.street.x)..=site.operator.x.max(site.street.x) {
            assert_eq!(
                world.tile(Point::new(x, site.street.y)).terrain,
                Terrain::Road
            );
        }
        assert_eq!(world.tile(site.operator).feature, Some(Feature::Door));
        if kind != FrontageYardKind::ShopCourt {
            continue;
        }
        let shop = lots
            .iter()
            .filter(|b| b.contains_retail && !b.contains_dwellings)
            .filter_map(|b| {
                world
                    .buildings_in_chunk(b.door.chunk())
                    .into_iter()
                    .find(|p| p.id == b.door)
            })
            .find(|p| {
                p.resolved_storeys.is_some()
                    && p.room_tiles.iter().any(|(_, r)| *r == RoomKind::Bath)
            })
            .unwrap();
        assert_eq!(shop.kind, BuildingKind::Shop);
        assert_eq!(shop.storeys, 1);
        assert!(shop.dwellings.is_empty());
        let structure = shop.resolved_storeys.as_ref().unwrap();
        let floor = structure.floor(0).unwrap();
        assert!(structure.stairs.is_empty());
        let mut visited = BTreeSet::from([shop.door]);
        let mut queue = VecDeque::from([shop.door]);
        while let Some(p) = queue.pop_front() {
            for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let q = Point::new(p.x + dx, p.y + dy);
                if floor.cell(q).is_some_and(FloorCellKind::walkable)
                    && !shop.props.iter().any(|s| s.point == q)
                    && visited.insert(q)
                {
                    queue.push_back(q);
                }
            }
        }
        assert!(visited.contains(&shop.supply));
        for room in [RoomKind::Retail, RoomKind::Storage, RoomKind::Bath] {
            assert!(
                visited
                    .iter()
                    .any(|&p| floor.cell(p) == Some(FloorCellKind::Room(room)))
            );
        }
        for prop in &shop.props {
            assert!(world.ground_detail_blocks_at(prop.point));
        }
    }
}
