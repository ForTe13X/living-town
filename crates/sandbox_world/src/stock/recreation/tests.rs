use super::*;
use crate::{Sandbox, SaveError};
use serde_json::{Value, json};
use worldgen::{PropRole, RoomKind, regional::RegionalWorld, storeys::plan_building};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn visit(world: &mut Sandbox, owner: Point, equipment: RecreationFacility) {
    let at = grade(equipment.ball_cart);
    let building = world
        .buildings_in_chunk(owner.chunk())
        .into_iter()
        .find(|building| building.id == owner)
        .unwrap();
    let fitted = plan_building(&building);
    let floor = fitted.floor(0).unwrap();
    let slot = floor
        .props
        .iter()
        .find(|slot| slot.point == at.point)
        .unwrap();
    let (dx, dy) = SIDES[usize::from(slot.facing)];
    let stand = grade(Point::new(at.point.x + dx, at.point.y + dy));
    assert_eq!(stand.point, equipment.cart_contact);
    assert!(world.restore_position(stand));
    assert_eq!(world.active_building_plan().unwrap().id, owner);

    let capacity = match equipment.tier {
        RecreationTier::Compact => 6,
        RecreationTier::Deep => 8,
    };
    let balls = ItemKind::Basketball;
    let bin = world.nearby_stock().unwrap();
    assert_eq!(bin.at, at);
    assert_eq!(bin.room, RoomKind::Storage);
    assert_eq!(bin.role, PropRole::Shelf);
    assert_eq!(bin.capacity(), capacity);
    assert_eq!(
        bin.stacks,
        [ItemStack {
            item: balls,
            quantity: capacity
        }]
    );
    assert!(!world.deposit_stock(owner, at, stand, balls));

    assert!(world.take_item(at, balls));
    assert!(!world.deposit_stock(owner, at, stand, ItemKind::Notebook));
    let mut tried_from_elsewhere = false;
    for center in [at.point, stand.point] {
        for (dx, dy) in SIDES {
            let other = grade(Point::new(center.x + dx, center.y + dy));
            if other == stand || !world.restore_position(other) {
                continue;
            }
            tried_from_elsewhere = true;
            assert!(!world.stock_within_reach().iter().any(|bin| bin.at == at));
            assert!(!world.take_item(at, balls));
            assert!(!world.put_item(at, balls));
        }
    }
    assert!(tried_from_elsewhere);
    assert!(world.restore_position(stand));

    let snapshot = world.to_json().unwrap();
    let mut edited: Value = serde_json::from_str(&snapshot).unwrap();
    let cart = edited["stock"]["changes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|bin| bin["at"] == json!(at))
        .unwrap();
    cart["quantities"]["notebook"] = 1.into();
    assert!(matches!(
        world.restore_json(&edited.to_string()),
        Err(SaveError::InvalidStock)
    ));

    let mut loaded = world.restore_json(&snapshot).unwrap();
    assert_eq!(loaded.to_json().unwrap(), snapshot);
    assert_eq!(
        loaded.nearby_stock().unwrap().stacks[0].quantity,
        capacity - 1
    );
    assert_eq!(
        loaded.inventory(),
        [ItemStack {
            item: balls,
            quantity: 1
        }]
    );
    for _ in 1..capacity {
        assert!(loaded.take_item(at, balls));
    }
    assert!(loaded.nearby_stock().unwrap().stacks.is_empty());
    assert!(!loaded.take_item(at, balls));
    for _ in 0..capacity {
        assert!(loaded.put_item(at, balls));
    }
    assert_eq!(loaded.nearby_stock().unwrap(), bin);
    assert!(loaded.inventory().is_empty());
    *world = loaded;
}

#[test]
fn recreation_cart_checks_reach_type_and_capacity_across_a_save() {
    let mut compact = false;
    let mut deep = false;
    for seed in [42, 731, 20261117] {
        let region =
            RegionalWorld::with_version(seed, RECREATION_CENTER_REGION_GENERATOR_VERSION).unwrap();
        let mut sites = Vec::new();
        for site in region.civic_sites() {
            let Some(facility) = site.recreation() else {
                continue;
            };
            let seen = match facility.tier {
                RecreationTier::Compact => &mut compact,
                RecreationTier::Deep => &mut deep,
            };
            if !std::mem::replace(seen, true) {
                sites.push((site.id, facility));
            }
        }
        if !sites.is_empty() {
            let spawn = region.spawn();
            let mut world = Sandbox::from_region_at(region, spawn).unwrap();
            for (owner, recreation) in sites {
                visit(&mut world, owner, recreation);
            }
        }
        if compact && deep {
            return;
        }
    }
    panic!("ordinary regional seeds should fit both recreation facility tiers");
}
