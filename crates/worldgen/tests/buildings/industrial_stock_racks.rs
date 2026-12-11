use std::collections::BTreeMap;
use worldgen::{
    BuildingPlan, Point, PropRole,
    regional::{
        FACTORY_WORKCELL_REGION_GENERATOR_VERSION, IndustrialRackKind, RegionalWorld,
        WorksWarehouseZone,
    },
};

const FACING: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn offset(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    if let Some(works) = world.works_tenant_at(id).filter(|a| a.tenant.door == id) {
        return works.plan().clone();
    }
    world
        .industrial_site_at(id)
        .filter(|site| site.id == id)
        .expect("ordinary process factory")
        .plan()
}

#[test]
fn industrial_racks_reuse_signed_storage_without_changing_floor_or_collision() {
    use IndustrialRackKind::{Bulk, Food, Receiving, Textile, Timber};

    for (seed, witnesses) in [
        (
            57241,
            &[
                (Point::new(100877, 291558), Bulk, 2),
                (Point::new(100864, 291527), Timber, 0),
                (Point::new(35793, -214991), Food, 0),
            ][..],
        ),
        (
            170219,
            &[
                (Point::new(113654, 105467), Bulk, 2),
                (Point::new(18992, 263983), Bulk, 1),
            ][..],
        ),
        (21013, &[(Point::new(46310, -205280), Textile, 0)][..]),
    ] {
        let archived =
            RegionalWorld::with_version(seed, FACTORY_WORKCELL_REGION_GENERATOR_VERSION).unwrap();
        let world = RegionalWorld::with_version(seed, 123).unwrap();
        for &(id, expected, dock_count) in witnesses {
            let old = building(&archived, id);
            let plan = building(&world, id);
            assert_eq!(
                (plan.id, plan.door, plan.supply),
                (old.id, old.door, old.supply)
            );
            assert_eq!(plan.tiles, old.tiles);
            assert_eq!(plan.room_tiles, old.room_tiles);
            assert_eq!(plan.props, old.props);

            let before = old.resolved_storeys.as_ref().unwrap();
            let after = plan.resolved_storeys.as_ref().unwrap();
            assert_eq!(after.stairs, before.stairs);
            assert_eq!(after.floors, before.floors);
            let floor = after.floor(0).unwrap();
            assert!(
                archived
                    .industrial_stock_racks(&old, before.floor(0).unwrap())
                    .is_empty()
            );
            for upper in after.floors.iter().filter(|f| f.level != 0) {
                assert!(world.industrial_stock_racks(&plan, upper).is_empty());
            }

            let works = world.works_tenant_at(id).filter(|a| a.tenant.door == id);
            let dock_contacts: BTreeMap<_, _> = works
                .into_iter()
                .flat_map(|address| address.receiving_routes())
                .map(|route| (route.receiver, route.bay.expect("signed shutter").contact))
                .collect();
            assert_eq!(dock_contacts.len(), dock_count);
            let racks = world.industrial_stock_racks(&plan, floor);
            let at: BTreeMap<_, _> = racks.iter().map(|rack| (rack.slot.point, rack)).collect();
            assert_eq!(at.len(), racks.len());
            assert!(
                racks.iter().any(|rack| rack.kind == expected),
                "{seed} {id:?}"
            );
            for (point, contact) in &dock_contacts {
                let rack = at.get(point).expect("fitted signed dock rack");
                assert!(rack.dock);
                assert_eq!(rack.kind, Receiving);
                assert_eq!(rack.stand, *contact);
            }

            for rack in &racks {
                let p = rack.slot.point;
                let (dx, dy) = FACING[usize::from(rack.slot.facing)];
                assert_eq!(rack.slot.role, PropRole::Shelf);
                assert!(floor.props.contains(&rack.slot));
                assert_eq!(rack.stand, offset(p, (dx, dy)));
                assert!(floor.cell(rack.stand).is_some_and(|cell| cell.walkable()));
                assert!(!floor.props.iter().any(|slot| slot.point == rack.stand));
                assert!(floor.edge_between(p, rack.stand).is_none());
                for region in [&archived, &world] {
                    assert!(region.ground_detail_blocks_at(p));
                    assert!(!region.ground_detail_blocks_at(rack.stand));
                }

                assert_eq!(rack.dock, dock_contacts.contains_key(&p));
                if let Some(address) = works {
                    let zone = address.warehouse_layout().unwrap().zone_at(p);
                    let applicable = match (rack.dock, zone) {
                        (true, _) | (false, Some(WorksWarehouseZone::Receiving)) => Receiving,
                        (false, Some(WorksWarehouseZone::BulkStorage)) => Bulk,
                        other => panic!("unexpected warehouse rack at {p:?}: {other:?}"),
                    };
                    assert_eq!(rack.kind, applicable);
                } else {
                    assert_eq!(rack.kind, expected);
                }

                for (side, (tx, ty)) in [(dy, -dx), (-dy, dx)].into_iter().enumerate() {
                    if !rack.joins[side] {
                        continue;
                    }
                    let q = offset(p, (tx, ty));
                    let neighbor = at.get(&q).expect("joined rack bay on signed tangent");
                    assert!(neighbor.joins[1 - side]);
                    assert_eq!(neighbor.slot.facing, rack.slot.facing);
                    assert_eq!(neighbor.kind, rack.kind);
                    assert!(floor.edge_between(p, q).is_none());
                }
            }
            if expected == Bulk {
                assert!(
                    racks.iter().any(|rack| rack.joins == [true, true]),
                    "{seed} {id:?} should fit a run of at least three bays"
                );
            }
            if expected == Textile {
                let finished = at[&Point::new(46293, -205277)];
                assert_eq!(finished.stand, Point::new(46293, -205278));
                assert_eq!(
                    floor.cell(finished.stand),
                    Some(worldgen::storeys::FloorCellKind::Room(
                        worldgen::RoomKind::Circulation
                    ))
                );
            }
        }
    }

    for kind in [Receiving, Bulk, Timber, Textile, Food] {
        let decks = kind.deck_heights_mm();
        assert!(!decks.is_empty());
        assert!(decks[0] > 0 && decks.windows(2).all(|pair| pair[0] < pair[1]));
    }
    assert!(Receiving.deck_heights_mm().last() < Bulk.deck_heights_mm().last());
}
