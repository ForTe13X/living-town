#[allow(unused_imports)]
use crate::common::venue_walk;
use sandbox_world::{
    Sandbox,
    stock::{ItemKind, StockContainer},
};
use worldgen::{
    PropRole, RoomKind,
    regional::{COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION, SiteKind},
    storeys::FloorPlan,
};
fn approach(w: &mut Sandbox, floor: &FloorPlan, c: &StockContainer) {
    let stand = venue_walk::adjacent(c.at.point)[usize::from(c.facing)];
    venue_walk::walk(w, floor, stand);
}
#[test]
fn receiving_shelves_and_linen_keep_their_own_goods_through_withdrawal_and_reload() {
    use ItemKind::*;
    let base = Sandbox::new_region(97).unwrap();
    for site in [SiteKind::Hospital, SiteKind::Clinic] {
        let mut world = base.fresh_site_visit(site).unwrap();
        let floor = world.active_interior().unwrap().floor(0).unwrap().clone();
        let bins = world.active_stock();
        let stores: Vec<_> = bins
            .iter()
            .filter(|c| c.room == RoomKind::Storage)
            .collect();
        assert!(!stores.is_empty());
        for c in &stores {
            let items = world.clinical_reserve_items(c.at).unwrap();
            assert!(c.stacks.iter().all(|s| items.contains(&s.item)));
        }
        let medical = stores
            .iter()
            .find(|c| {
                c.role == PropRole::Shelf
                    && c.stacks
                        .iter()
                        .any(|s| matches!(s.item, Bandage | Antiseptic))
            })
            .unwrap();
        let medical_item = medical
            .stacks
            .iter()
            .find(|s| matches!(s.item, Bandage | Antiseptic))
            .unwrap()
            .item;
        let staff = bins
            .iter()
            .find(|c| c.room == RoomKind::Staff && c.stacks.iter().any(|s| s.item.is_food()))
            .unwrap();
        assert!(world.clinical_reserve_items(staff.at).is_none());
        let meal = staff.stacks.iter().find(|s| s.item.is_food()).unwrap().item;
        approach(&mut world, &floor, staff);
        assert!(world.take_item(staff.at, meal));
        approach(&mut world, &floor, medical);
        assert!(!world.put_item(medical.at, meal));
        assert!(world.take_item(medical.at, medical_item));
        if site == SiteKind::Hospital {
            let linen = stores
                .iter()
                .find(|c| world.clinical_reserve_items(c.at) == Some(&[Soap, Cloth][..]))
                .unwrap();
            approach(&mut world, &floor, linen);
            assert!(!world.put_item(linen.at, medical_item));
            assert!(world.take_item(linen.at, Cloth));
            assert!(world.put_item(linen.at, Cloth));
        }
        let saved = world.to_json().unwrap();
        let mut replay = Sandbox::from_json(&saved).unwrap();
        assert_eq!(replay.to_json().unwrap(), saved);
        assert_eq!(replay.active_stock(), world.active_stock());
        approach(&mut replay, &floor, medical);
        assert!(replay.put_item(medical.at, medical_item));
        approach(&mut replay, &floor, staff);
        assert!(replay.put_item(staff.at, meal));
        assert_eq!(replay.active_stock(), bins);
    }
}
#[test]
fn aide_returns_the_carried_unit_when_the_clinic_store_door_is_closed() {
    use worldgen::storeys::FloorCellKind;
    let mut world = Sandbox::new_site_visit(42, SiteKind::Clinic).unwrap();
    let floor = world.active_interior().unwrap().floor(0).unwrap().clone();
    let start = world.player();
    let doors: Vec<_> = floor
        .cells
        .iter()
        .filter(|c| c.kind == FloorCellKind::Door)
        .map(|c| c.point)
        .collect();
    let shelf = world
        .active_stock()
        .into_iter()
        .find(|s| s.room == RoomKind::Storage && s.role == PropRole::Shelf)
        .unwrap();
    let room = floor.room_region(shelf.at.point, |_| true);
    let door = *doors
        .iter()
        .find(|d| venue_walk::adjacent(**d).iter().any(|p| room.contains(p)))
        .unwrap();
    for &d in &doors {
        venue_walk::walk(&mut world, &floor, d);
    }
    let standing = venue_walk::adjacent(door)
        .into_iter()
        .find(|p| floor.cell(*p) == Some(FloorCellKind::Room(RoomKind::Circulation)))
        .unwrap();
    venue_walk::walk(&mut world, &floor, start);
    let mut parcel = None;
    for _ in 0..192 {
        world.advance_inhabitants();
        if let Some(aide) = world.inhabitants().into_iter().find(|a| {
            a.occupation == "Medical supply aide"
                && a.carrying.is_some()
                && room.contains(&a.at.point)
        }) {
            parcel = Some((aide.id, aide.carrying.unwrap(), aide.deliveries));
            break;
        }
    }
    let (id, item, prior) = parcel.expect("aide reached the receiving shelf");
    venue_walk::walk(&mut world, &floor, standing);
    assert_eq!(
        world.interact(door),
        sandbox_world::ActionResult::DoorClosed
    );
    let units = |world: &Sandbox| {
        world
            .active_stock()
            .iter()
            .filter(|c| room.contains(&c.at.point))
            .flat_map(|c| &c.stacks)
            .filter(|s| s.item == item)
            .map(|s| u32::from(s.quantity))
            .sum::<u32>()
    };
    let before = units(&world);
    let mut replay = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    for _ in 0..40 {
        world.advance_inhabitants();
        replay.advance_inhabitants();
        assert_eq!(world.inhabitants(), replay.inhabitants());
        let aide = world
            .inhabitants()
            .into_iter()
            .find(|a| a.id == id)
            .unwrap();
        if aide.carrying.is_none() {
            assert_eq!(aide.deliveries, prior);
            assert_eq!(units(&world), before + 1);
            assert_eq!(world.active_stock(), replay.active_stock());
            return;
        }
    }
    panic!("unreturned parcel after closing the medical store");
}

#[test]
fn archived_clinic_keeps_grocery_shelf_and_delta_baseline() {
    use ItemKind::*;
    let region = worldgen::regional::RegionalWorld::with_version(
        42,
        COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    let start = region.spawn();
    let base = Sandbox::from_region_at(region, start).unwrap();
    let mut world = base.fresh_site_visit(SiteKind::Clinic).unwrap();
    let bins = world.active_stock();
    let bin = bins
        .iter()
        .find(|c| c.at.point == worldgen::Point::new(76503, -232345))
        .unwrap();
    assert_eq!(
        bin.stacks
            .iter()
            .map(|s| (s.item, s.quantity))
            .collect::<Vec<_>>(),
        [(Bread, 2), (Beans, 3), (Tea, 1)]
    );
    assert!(world.clinical_reserve_items(bin.at).is_none());
    let floor = world.active_interior().unwrap().floor(0).unwrap().clone();
    approach(&mut world, &floor, bin);
    assert!(world.take_item(bin.at, Bread));
    let save = world.to_json().unwrap();
    let mut replay = Sandbox::from_json(&save).unwrap();
    assert_eq!(replay.to_json().unwrap(), save);
    assert_eq!(world.active_stock(), replay.active_stock());
    assert!(replay.put_item(bin.at, Bread));
    assert_eq!(replay.active_stock(), bins);
}
