use super::*;
use crate::{Feature, PropRole, RoomKind, storeys::FloorCellKind};
use std::collections::{BTreeSet, VecDeque};

#[test]
fn opposing_side_street_homes_have_independent_walkable_furnished_addresses() {
    let old = RegionalWorld::with_version(
        97147,
        crate::regional::FRONTAGE_ZONE_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    let current =
        RegionalWorld::with_version(97147, crate::regional::SIDE_STREET_REGION_GENERATOR_VERSION)
            .unwrap();
    let town = current
        .atlas
        .settlements()
        .iter()
        .find(|s| s.id == 36)
        .copied()
        .unwrap();
    let district = current.district(town);
    let mut examples = [None, None];
    for b in district.blocks_near_center(680) {
        let Some(cottages) = current
            .side_streets
            .as_ref()
            .unwrap()
            .cottages(&current, district, b, town)
        else {
            continue;
        };
        for &lot in cottages.iter() {
            let outside = lot.outward_from_door(1);
            examples[usize::from(outside.x > lot.door.x)].get_or_insert(lot);
        }
        if examples.iter().all(Option::is_some) {
            break;
        }
    }
    for lot in examples.map(Option::unwrap) {
        let door = lot.door;
        assert_eq!(old.building_id_at(door), None);
        assert_eq!(current.building_id_at(door), Some(door));
        assert_eq!(current.tile(door).feature, Some(Feature::Door));
        assert_eq!(
            current.chunk(door.chunk()).tile(door),
            Some(current.tile(door))
        );
        let plan = current
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|p| p.door == door)
            .unwrap();
        assert_eq!(plan.kind, BuildingKind::House);
        assert_eq!(plan.storeys, 1);
        assert_eq!(plan.dwellings.len(), 1);
        assert!(plan.props.iter().any(|s| s.role == PropRole::Cot));
        assert!(plan.props.iter().any(|s| s.role == PropRole::Counter));
        for &p in &plan.tiles {
            assert_eq!(old.building_id_at(p), None);
            assert!(old.frontage_yard_at(p).is_none());
        }
        let outside = lot.outward_from_door(1);
        assert_eq!(outside.y, door.y);
        assert_ne!(outside.x, door.x);
        let mut pavement = false;
        let mut road = false;
        for step in 1..=24 {
            let p = lot.outward_from_door(step);
            let t = current.tile(p);
            assert!(t.walkable() && !current.ground_detail_blocks_at(p));
            assert_eq!(old.tile(p), t);
            pavement |= t.terrain == Terrain::Pavement;
            if t.terrain == Terrain::Road {
                road = true;
                break;
            }
        }
        assert!(pavement && road);
        let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let mut seen = BTreeSet::from([door]);
        let mut queue = VecDeque::from([door]);
        while let Some(p) = queue.pop_front() {
            for q in [
                Point::new(p.x + 1, p.y),
                Point::new(p.x - 1, p.y),
                Point::new(p.x, p.y + 1),
                Point::new(p.x, p.y - 1),
            ] {
                if floor.cell(q).is_some_and(FloorCellKind::walkable)
                    && !plan.props.iter().any(|s| s.point == q)
                    && seen.insert(q)
                {
                    queue.push_back(q);
                }
            }
        }
        assert!(seen.contains(&plan.supply));
        for r in [
            RoomKind::Rest,
            RoomKind::Living,
            RoomKind::Kitchen,
            RoomKind::Bath,
        ] {
            assert!(
                seen.iter()
                    .any(|&p| floor.cell(p) == Some(FloorCellKind::Room(r))),
                "{r:?}"
            );
        }
        for slot in &plan.props {
            assert!(current.ground_detail_blocks_at(slot.point));
        }
    }
    let mut standalone = None;
    let mut retained = None;
    for b in district.blocks_near_center(680) {
        for lot in old.frontage_lots_in(district, b, town, b.rect.min, b.rect.max) {
            let Some(access) = lot.shop_access() else {
                continue;
            };
            if old.shop_access_at(lot.door).is_none() {
                continue;
            }
            if commercial_floor(
                current.side_streets.as_ref().unwrap(),
                current.seed,
                district,
                lot,
            ) != lot
            {
                standalone.get_or_insert(lot.door);
            } else if access.has_shared_gallery()
                || access.kind != crate::regional::ShopAccessKind::FrontLobby
            {
                retained.get_or_insert(lot.door);
            }
        }
        if standalone.is_some() && retained.is_some() {
            break;
        }
    }
    let door = standalone.unwrap();
    assert_eq!(
        old.frontage_yards_in_chunk(door.chunk()),
        current.frontage_yards_in_chunk(door.chunk())
    );
    let before = old
        .buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|p| p.door == door)
        .unwrap();
    let after = current
        .buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|p| p.door == door)
        .unwrap();
    assert_eq!(before.kind, after.kind);
    assert_eq!(after.kind, BuildingKind::Shop);
    assert_eq!(before.dwellings.len(), 1);
    assert_eq!(after.storeys, 1);
    assert!(after.dwellings.is_empty());
    assert_eq!(before.tiles, after.tiles);
    assert_eq!(current.building_id_at(door), Some(door));
    assert_eq!(current.tile(door).feature, Some(Feature::Door));
    assert!(current.shop_access_at(door).is_none());
    let retained = retained.unwrap();
    assert_eq!(
        old.shop_access_at(retained),
        current.shop_access_at(retained)
    );
}
