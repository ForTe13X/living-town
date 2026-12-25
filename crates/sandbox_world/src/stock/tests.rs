use super::*;
use crate::SaveError;
use serde_json::{Value, json};
use worldgen::regional::GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION;

#[test]
fn a_gallery_guest_bookcase_has_a_single_retrievable_stack() {
    use worldgen::furnishing::lodging::guest_rooms;
    use worldgen::regional::{GALLERY_MOTEL_REGION_GENERATOR_VERSION, RegionalWorld};
    let region = RegionalWorld::with_version(42, GALLERY_MOTEL_REGION_GENERATOR_VERSION).unwrap();
    let (entrance, shelf) = region
        .motels()
        .iter()
        .filter(|m| m.gallery().is_some())
        .find_map(|m| {
            Some((
                m.site.entrance,
                guest_rooms(m.plan(), 1).iter().find_map(|r| r.bookshelf)?,
            ))
        })
        .unwrap();
    let mut world = Sandbox::from_region_at(region, entrance).unwrap();
    let at = StoreyPosition {
        level: 1,
        point: shelf.point,
    };
    let side = adjacent(at)
        .find(|p| {
            world.restore_position(*p) && world.stock_within_reach().iter().any(|b| b.at == at)
        })
        .unwrap();
    let expected = 4 + u16::from(shelf.facing);
    let bin = world
        .stock_on_floor(1)
        .into_iter()
        .find(|b| b.at == at)
        .unwrap();
    assert_eq!(
        bin.stacks,
        [ItemStack {
            item: ItemKind::ReferenceBook,
            quantity: expected
        }]
    );
    for _ in 0..expected {
        assert!(world.take_item(at, ItemKind::ReferenceBook));
    }
    assert!(!world.take_item(at, ItemKind::ReferenceBook));
    let mut cold = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(cold.player(), side.point);
    assert!(cold.put_item(at, ItemKind::ReferenceBook));
    assert!(cold.take_item(at, ItemKind::ReferenceBook));
    assert!(!cold.take_item(at, ItemKind::ReferenceBook));
}

fn adjacent(at: StoreyPosition) -> impl Iterator<Item = StoreyPosition> {
    [(0, -1), (1, 0), (0, 1), (-1, 0)]
        .into_iter()
        .map(move |(dx, dy)| StoreyPosition {
            level: at.level,
            point: Point::new(at.point.x + dx, at.point.y + dy),
        })
}

fn enter(seed: u64, door: Point, level: i8) -> Sandbox {
    let mut w =
        Sandbox::new_region_version(seed, GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION).unwrap();
    let plan = w
        .buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|p| p.id == door)
        .unwrap();
    let floors = plan.resolved_storeys.as_deref().unwrap();
    let floor = floors.floor(level).unwrap();
    let entered = floor
        .cells
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                FloorCellKind::Room(RoomKind::Kitchen | RoomKind::Retail)
            )
        })
        .map(|s| StoreyPosition {
            point: s.point,
            level,
        })
        .any(|pos| w.restore_position(pos));
    assert!(entered);
    w
}

#[test]
fn private_kitchen_stock_survives_visits_and_cold_restore() {
    let door = Point::new(-52345, 100151);
    let mut w = enter(31122026, door, 1);
    assert!(!w.to_json().unwrap().contains("\"stock\""));
    let floor_stock = w.active_stock();
    let target = floor_stock
        .iter()
        .find(|s| s.room == RoomKind::Kitchen && s.stacks[0].item.is_food())
        .unwrap();
    let at = target.at;
    let step = adjacent(at)
        .find(|pos| w.restore_position(*pos) && w.nearby_stock().is_some_and(|s| s.at == at))
        .unwrap();
    let nearby = w.stock_within_reach();
    assert_eq!(nearby.first(), Some(target));
    assert!(
        nearby
            .iter()
            .all(|c| cardinal_neighbors(c.at.point, step.point))
    );
    let item = target.stacks[0];
    assert!(w.take_item(at, item.item));
    assert_eq!(
        w.inventory(),
        vec![ItemStack {
            item: item.item,
            quantity: 1
        }]
    );
    assert!(w.put_item(at, item.item));
    assert_eq!(w.active_stock(), floor_stock);
    assert!(!w.to_json().unwrap().contains("\"stock\""));
    for _ in 0..item.quantity {
        assert!(w.take_item(at, item.item));
    }
    assert!(!w.take_item(at, item.item));
    assert!(!w.take_item(StoreyPosition { level: 0, ..at }, item.item));
    assert!(w.eat_item(item.item));
    assert_eq!(w.meals_eaten(), 1);
    assert!(!w.eat_item(ItemKind::Timber));
    let remaining = w.nearby_stock().unwrap();
    assert!(!remaining.stacks.iter().any(|s| s.item == item.item));
    let observed = w.inventory();
    let state = w.to_json().unwrap();
    let mut restored = Sandbox::from_json(&state).unwrap();
    assert_eq!(restored.player(), step.point);
    assert_eq!(restored.to_json().unwrap(), state);
    assert_eq!(restored.nearby_stock().unwrap(), remaining);
    assert_eq!(restored.inventory(), observed);
    assert!(restored.restore_position(StoreyPosition {
        point: Point::new(-52345, 100154),
        level: 0
    }));
    assert!(restored.active_building_plan().is_none());
    assert!(!restored.take_item(at, item.item));
    assert!(restored.restore_position(step));
    assert_eq!(restored.nearby_stock().unwrap(), remaining);
    for (key, value) in [
        ("meals", json!(999)),
        ("pocket", json!([{"item":"wrench","quantity":100}])),
    ] {
        let mut tampered: Value = serde_json::from_str(&state).unwrap();
        tampered["stock"][key] = value;
        assert!(matches!(
            Sandbox::from_json(&tampered.to_string()),
            Err(SaveError::InvalidStock)
        ));
    }
}

#[test]
fn finite_goods_move_between_real_shop_fixtures() {
    let id = Point::new(45284, -39208);
    let mut w = enter(42, id, 0);
    let bins = w.active_stock();
    let reachable = |w: &mut Sandbox, room| {
        bins.iter()
            .filter(|s| s.room == room)
            .find_map(|s| {
                adjacent(s.at)
                    .find(|&q| w.restore_position(q) && w.stock_from(id, s.at, q).is_some())
                    .map(|q| (s.clone(), q))
            })
            .unwrap()
    };
    let (supply, from) = reachable(&mut w, RoomKind::Storage);
    let (sales, to) = reachable(&mut w, RoomKind::Retail);
    let item = supply.stacks[0].item;
    let qty = |w: &Sandbox, at: StoreyPosition| {
        w.active_stock()
            .iter()
            .find(|s| s.at == at)
            .unwrap()
            .stacks
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity)
    };
    let initial = [qty(&w, supply.at), qty(&w, sales.at)];
    assert!(!w.withdraw_stock(id, supply.at, to, item));
    assert!(w.withdraw_stock(id, supply.at, from, item));
    assert!(w.deposit_stock(id, sales.at, to, item));
    let loaded = Sandbox::from_json(&w.to_json().unwrap()).unwrap();
    assert_eq!(qty(&loaded, supply.at), initial[0] - 1);
    assert_eq!(qty(&loaded, sales.at), initial[1] + 1);
    assert!(loaded.inventory().is_empty());
    let mut invalid: Value = serde_json::from_str(&w.to_json().unwrap()).unwrap();
    invalid["stock"]["changes"][0]["at"]["level"] = json!(100);
    assert!(matches!(
        Sandbox::from_json(&invalid.to_string()),
        Err(SaveError::InvalidStock)
    ));
}

#[test]
fn papers_linen_tools_and_food_follow_the_room_and_shop() {
    use ItemKind::*;
    let assortment = |room, kind, specialty| {
        SupplyList {
            works: None,
            venue: None,
            tract_shop: None,
            reserve: None,
            program: if kind == BuildingKind::Shop {
                InteriorUse::Retail
            } else {
                InteriorUse::General
            },
            specialty,
            legacy: None,
        }
        .assortment(room)
    };
    let kitchen = assortment(RoomKind::Kitchen, BuildingKind::House, ShopGoods::Books);
    assert!(kitchen.iter().all(|i| i.is_food()));
    let workshop = assortment(RoomKind::Workshop, BuildingKind::Workshop, ShopGoods::Books);
    assert!(workshop.contains(&Timber) && workshop.contains(&Wrench) && workshop.contains(&Nails));
    for draw in [
        ShopGoods::Groceries,
        ShopGoods::Books,
        ShopGoods::Clothing,
        ShopGoods::Hardware,
    ] {
        let shelf = assortment(RoomKind::Retail, BuildingKind::Shop, draw);
        assert_eq!(
            shelf,
            assortment(RoomKind::Storage, BuildingKind::Shop, draw)
        );
        match draw {
            ShopGoods::Books => assert_eq!(shelf, &[Notebook, Pencil]),
            ShopGoods::Clothing => assert_eq!(shelf, &[Cloth, Spool]),
            ShopGoods::Groceries => assert!(shelf.iter().all(|i| i.is_food())),
            ShopGoods::Hardware => assert_eq!(shelf, &[Wrench, Nails, Timber, Pencil]),
        }
    }
}

#[test]
fn expedition_outpost_stock_can_be_collected_saved_and_emplaced() {
    let mut w = Sandbox::new(731);
    let id = w.first_outpost();
    let b = w
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap();
    let found = b
        .room_tiles
        .iter()
        .map(|(p, _)| StoreyPosition {
            point: *p,
            level: 0,
        })
        .any(|stand| w.restore_position(stand) && w.nearby_stock().is_some());
    assert!(found);
    let bin = w.nearby_stock().unwrap();
    assert!(w.take_item(bin.at, bin.stacks[0].item));
    let save = w.to_json().unwrap();
    let mut missing: Value = serde_json::from_str(&save).unwrap();
    missing["stock"]["pocket"] = json!([]);
    assert!(matches!(
        Sandbox::from_json(&missing.to_string()),
        Err(SaveError::InvalidStock)
    ));
    let mut w = Sandbox::from_json(&save).unwrap();
    assert!(w.put_item(bin.at, bin.stacks[0].item));
    assert!(!w.to_json().unwrap().contains("\"stock\""));
}
#[test]
fn a_player_meal_and_a_shopkeepers_meal_preserve_the_kind_of_food_carried() {
    let building = Point::new(73542, -187609);
    let mut world = enter(42, building, 0);
    let target = world
        .active_stock()
        .into_iter()
        .find(|c| c.at.point == Point::new(73531, -187621) && c.room == RoomKind::Retail)
        .unwrap();
    assert!(world.restore_position(StoreyPosition {
        point: Point::new(73531, -187622),
        level: 0
    }));
    assert!(world.take_item(target.at, ItemKind::Bread));
    assert!(world.take_item(target.at, ItemKind::Apple));
    assert!(world.eat_item(ItemKind::Bread));
    world.advance_inhabitants();
    assert_eq!(world.inhabitants().iter().map(|p| p.meals).sum::<u32>(), 1);
    let original = world.to_json().unwrap();
    let loaded = Sandbox::from_json(&original).unwrap();
    assert_eq!(world.inventory(), loaded.inventory());
    let mut changed: Value = serde_json::from_str(&original).unwrap();
    assert_eq!(changed["stock"]["consumed"], json!({"bread":1,"beans":1}));
    changed["stock"]["pocket"][0]["item"] = json!("bread");
    assert!(matches!(
        Sandbox::from_json(&changed.to_string()),
        Err(SaveError::InvalidStock)
    ));
}

#[test]
fn apartment_sales_and_backroom_share_their_specialty_and_legacy_food_survives_reload() {
    use worldgen::regional::{RETAIL_REGION_GENERATOR_VERSION, RegionalWorld};
    let seed = 114;
    let region = RegionalWorld::with_version(seed, RETAIL_REGION_GENERATOR_VERSION).unwrap();
    let center = region.spawn().chunk();
    let site = (-8..=8)
        .flat_map(|y| (-8..=8).map(move |x| worldgen::ChunkCoord::new(center.x + x, center.y + y)))
        .flat_map(|c| region.buildings_in_chunk(c))
        .find(|b| {
            b.storefront.is_some()
                && b.kind == BuildingKind::Apartment
                && ShopGoods::at(seed, b.id) != ShopGoods::Groceries
        })
        .unwrap();
    let point = site
        .room_tiles
        .iter()
        .filter(|(_, r)| *r == RoomKind::Retail)
        .map(|&(p, _)| p)
        .find(|&p| !site.props.iter().any(|q| q.point == p))
        .unwrap();
    let mut world = Sandbox::from_region_at(region, point).unwrap();
    let current = world.active_stock();
    assert_eq!(world.retail_specialty(), Some(ShopGoods::at(seed, site.id)));
    for room in [RoomKind::Retail, RoomKind::Storage] {
        let rows: Vec<_> = current
            .iter()
            .filter(|c| c.room == room)
            .flat_map(|c| &c.stacks)
            .collect();
        assert!(!rows.is_empty(), "{room:?}");
        assert!(rows.iter().all(|s| {
            supply_items(InteriorUse::Retail.supplies(room, ShopGoods::at(seed, site.id)))
                .contains(&s.item)
        }));
    }

    // Construct the exact unversioned inventory schema issued by the first
    // stock release: an apartment grocery delta even in a clothing/book district.
    world.stock.recipe = RecipeVersion::Initial;
    world.interior.as_mut().unwrap().stock_floors.take();
    assert_eq!(world.retail_specialty(), Some(ShopGoods::Groceries));
    let old = world.active_stock();
    let bin = old
        .iter()
        .find(|c| c.room == RoomKind::Retail && c.stacks.iter().all(|s| s.item.is_food()))
        .unwrap();
    let food = bin.stacks[0].item;
    let stand = adjacent(bin.at)
        .find(|&p| world.restore_position(p) && world.take_item(bin.at, food))
        .unwrap();
    let save = world.to_json().unwrap();
    assert!(!save.contains("\"recipe\""));
    let mut restored = Sandbox::from_json(&save).unwrap();
    assert_eq!(restored.to_json().unwrap(), save);
    assert_eq!(restored.retail_specialty(), Some(ShopGoods::Groceries));
    assert_eq!(restored.player(), stand.point);
    assert!(restored.put_item(bin.at, food));
    assert_eq!(restored.active_stock(), old);
    // Returning the last edited unit must not silently switch the recipe at
    // the next load; inactive historical worlds still use their initial food.
    let restored = Sandbox::from_json(&restored.to_json().unwrap()).unwrap();
    assert_eq!(restored.active_stock(), old);
}

#[test]
fn window_stock_matches_occupied_shelf_after_a_take_and_cold_restore() {
    let door = Point::new(114631, 84423);
    let shelf = Point::new(114626, 84420);
    let street = Point::new(door.x, door.y + 1);
    let mut world = Sandbox::new_region_at_version(17, 46, street).unwrap();
    let plan = world
        .buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|p| p.id == door)
        .unwrap();
    let storeys = worldgen::storeys::plan_building(&plan);
    let floor = storeys.floor(0).unwrap();
    let private = floor
        .props
        .iter()
        .find(|s| floor.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Storage)))
        .unwrap()
        .point;
    let visible = [shelf, private].into_iter().collect();
    let before = world.to_json().unwrap();
    let initial = world.retail_stock_in_view(&plan, floor, &visible);
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].at.point, shelf);
    assert_eq!(world.to_json().unwrap(), before);
    let item = initial[0].stacks[0].item;
    assert!(
        adjacent(initial[0].at)
            .any(|at| world.restore_position(at) && world.take_item(initial[0].at, item))
    );
    let occupied = world
        .active_stock()
        .into_iter()
        .find(|bin| bin.at.point == shelf)
        .unwrap();
    assert_ne!(initial[0], occupied);
    assert!(world.restore_position(StoreyPosition {
        point: street,
        level: 0
    }));
    let resumed = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert!(resumed.active_building_plan().is_none());
    assert_eq!(
        resumed.retail_stock_in_view(&plan, floor, &visible),
        [occupied]
    );
}

#[test]
fn recipe_version_enables_daily_life_for_v300_and_v400_preserving_legacy_versions() {
    assert_eq!(
        RecipeVersion::for_version(worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION),
        RecipeVersion::DailyLife
    );
    assert_eq!(
        RecipeVersion::for_version(worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION),
        RecipeVersion::DailyLife
    );
    assert_eq!(
        RecipeVersion::for_version(worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION),
        RecipeVersion::ClinicalStores
    );
}

#[test]
fn v400_bookshop_shop_goods_matches_at_version_and_preserves_v215() {
    use worldgen::regional::{
        PCG_V3_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION, RegionalWorld, ShopGoods,
    };

    // 1. v215 preserves legacy `ShopGoods::at` identically when `tract_shop_kind` is None.
    let v215_region = RegionalWorld::with_version(42, REGION_GENERATOR_VERSION).unwrap();
    let v215_spawn = v215_region.spawn();
    let v215_world = Sandbox::from_region_at(v215_region, v215_spawn).unwrap();
    let probe = Point::new(-120, 480);
    if v215_world.tract_shop_kind(probe).is_none() {
        assert_eq!(v215_world.shop_goods_at(probe), ShopGoods::at(42, probe));
        assert_eq!(
            v215_world.shop_goods_at(probe),
            ShopGoods::at_version(42, probe, REGION_GENERATOR_VERSION)
        );
    }

    // 2. v400 unifies `Sandbox::shop_goods_at` and `floor_stock` with `ShopGoods::at_version`
    //    and `RegionalWorld::retail_sales_shelves` (eliminating Bookshop "FRESH" shelf mismatch!).
    let seed = 42u64;
    let v400_region = RegionalWorld::with_version(seed, PCG_V3_REGION_GENERATOR_VERSION).unwrap();
    let center = v400_region.spawn().chunk();
    let bookshop = (-10..=10)
        .flat_map(|y| {
            (-10..=10).map(move |x| worldgen::ChunkCoord::new(center.x + x, center.y + y))
        })
        .flat_map(|c| v400_region.buildings_in_chunk(c))
        .find(|b| {
            b.kind == BuildingKind::Shop
                && v400_region.tract_shop_kind(b.id).is_none()
                && ShopGoods::at_version(seed, b.id, PCG_V3_REGION_GENERATOR_VERSION)
                    == ShopGoods::Books
        });
    let spawn = v400_region.spawn();
    let v400_world = Sandbox::from_region_at(v400_region, spawn).unwrap();

    // Direct coordinate check on negative coordinates where legacy `at` and `at_version` differ.
    let mut diverged_checked = false;
    for x in -200..200 {
        let pt = Point::new(x * 13, -x * 7 - 5);
        if v400_world.tract_shop_kind(pt).is_none() {
            let expected = ShopGoods::at_version(seed, pt, PCG_V3_REGION_GENERATOR_VERSION);
            assert_eq!(v400_world.shop_goods_at(pt), expected);
            if expected != ShopGoods::at(seed, pt) {
                diverged_checked = true;
            }
        }
    }
    assert!(
        diverged_checked,
        "must verify at least one building where v400 `at_version` differs from legacy `at`"
    );

    // If a v400 Bookshop exists near spawn, verify retail shelves match `ShopGoods::Books` 1:1.
    if let Some(plan) = bookshop {
        assert_eq!(v400_world.shop_goods_at(plan.id), ShopGoods::Books);
        let storeys = worldgen::storeys::plan_building(&plan);
        if let crate::WorldSource::Region(r) = v400_world.worldgen()
            && let Some(grade) = storeys.floor(0)
            && let Some(sales) = r.retail_sales_shelves(&plan, grade)
        {
            assert_eq!(sales.goods, ShopGoods::Books);
            assert_eq!(v400_world.shop_goods_at(plan.id), sales.goods);
        }
    }
}
