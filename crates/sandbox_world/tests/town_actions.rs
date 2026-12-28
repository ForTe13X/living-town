//! Real generated shops, real door traversal and stock custody.
#[path = "common/venue_walk.rs"]
mod venue_walk;

use sandbox_world::{Sandbox, economy::accounts::AccountId, stock::ItemKind};
use worldgen::{
    RoomKind,
    regional::{COMPOUND_GROCERY_REGION_GENERATOR_VERSION, RegionalWorld},
};

fn bread_on_display(world: &Sandbox) -> u32 {
    world
        .active_stock()
        .iter()
        .filter(|bin| bin.room == RoomKind::Retail)
        .flat_map(|bin| &bin.stacks)
        .filter(|s| s.item == ItemKind::Bread)
        .map(|s| u32::from(s.quantity))
        .sum()
}

fn carried_bread(world: &Sandbox) -> u32 {
    world
        .inventory()
        .iter()
        .filter(|s| s.item == ItemKind::Bread)
        .map(|s| u32::from(s.quantity))
        .sum()
}

fn current_region(seed: u64) -> RegionalWorld {
    let version = worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION;
    let mut features = worldgen::regional::WorldFeatures::for_version(version);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.megaprojects = true;
    eprintln!(
        "current region: seed={seed}, v{version}, feature key {:x}",
        features.features_tag()
    );
    RegionalWorld::load_or_build_cached_features(seed, version, features)
        .expect("current regional world")
}

pub(crate) fn approach_counter(
    seed: u64,
    current: bool,
) -> (Sandbox, worldgen::storeys::FloorPlan) {
    let begin = std::time::Instant::now();
    let region = if current {
        current_region(seed)
    } else {
        RegionalWorld::load_or_build_cached(seed, COMPOUND_GROCERY_REGION_GENERATOR_VERSION)
            .expect("regional seed")
    };
    eprintln!("region constructed in {:?}", begin.elapsed());
    let (building, grocery) = region
        .highstreet_compounds()
        .chain(region.tract_compounds())
        .find_map(|site| {
            let shop = site.produce.entrance;
            let building = region
                .buildings_in_chunk(shop.chunk())
                .into_iter()
                .find(|b| b.id == shop)?;
            let grocery = region
                .compound_grocery(&building, building.resolved_storeys.as_ref()?.floor(0)?)?;
            Some((building, grocery))
        })
        .expect("generated compound grocery");
    eprintln!("grocery generated in {:?}", begin.elapsed());
    let floor = building
        .resolved_storeys
        .as_ref()
        .expect("storeys")
        .floor(0)
        .expect("ground");
    let mut world = Sandbox::from_region_at(region, grocery.receiving_route[0]).expect("access");
    eprintln!("arrived at receiving route in {:?}", begin.elapsed());
    venue_walk::follow(&mut world, &grocery.receiving_route[1..]);
    for bin in world.active_stock().into_iter().filter(|bin| {
        bin.room == RoomKind::Retail
            && bin
                .stacks
                .iter()
                .any(|s| s.item == ItemKind::Bread && s.quantity > 0)
    }) {
        for stand in venue_walk::adjacent(bin.at.point) {
            if venue_walk::route(&world, floor, stand).is_none() {
                continue;
            }
            venue_walk::walk(&mut world, floor, stand);
            if world.stock_within_reach().iter().any(|s| s.at == bin.at) {
                return (world, floor.clone());
            }
        }
    }
    panic!(
        "no accessible bread at {seed}, {} displayed",
        bread_on_display(&world)
    );
}

#[test]
fn counter_purchase_seed_42() {
    assert_purchase(42, false);
}

#[test]
fn counter_purchase_seed_388() {
    assert_purchase(388, false);
}

#[test]
fn current_region_purchase_42() {
    assert_purchase(42, true);
}
#[test]
fn current_region_purchase_573114() {
    assert_purchase(573114, true);
}
// Serialize the expensive region constructors even under a parallel test harness.
static REGION: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn assert_purchase(seed: u64, current: bool) {
    verify_purchase(seed, current, |_, _| {});
}

pub(crate) fn verify_purchase(seed: u64, current: bool, mut observe: impl FnMut(&str, &Sandbox)) {
    let _guard = REGION
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut world, floor) = approach_counter(seed, current);
    let shop = world.active_building_plan().expect("inside").id;
    let business = AccountId::Business(shop);
    let shelf = bread_on_display(&world);
    let pocket = carried_bread(&world);
    assert!(world.buy_nearby_bread().is_err(), "empty wallet");
    assert_eq!(bread_on_display(&world), shelf);
    assert_eq!(carried_bread(&world), pocket);
    assert!(world.gameplay_loop().ledger.is_empty());
    world.economy_mut().ensure_player_account(12000);
    let balance = world.economy().accounts.balance(business);
    let total = world.economy().accounts.sum_all_balances();
    let prior_revision = world.stock_revision();
    let wrong_floor = worldgen::storeys::StoreyPosition {
        point: world.player(),
        level: world.player_level() + 1,
    };
    assert!(world.buy_displayed_bread(Some(wrong_floor)).is_err());
    assert_eq!(world.player_cents(), 12000);
    assert_eq!(world.economy().accounts.balance(business), balance);
    assert_eq!(
        world.stock_revision(),
        prior_revision,
        "no stock edit on refused sale"
    );
    let counter = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| {
            bin.room == RoomKind::Retail && bin.stacks.iter().any(|s| s.item == ItemKind::Bread)
        })
        .expect("display");
    let revision = world.stock_revision();
    let cost = if current {
        world
            .buy_displayed_bread(Some(counter.at))
            .expect("inventory purchase")
            .1
    } else {
        world.buy_nearby_bread().expect("purchase")
    };
    assert_ne!(world.stock_revision(), revision);
    let purchased = world.stock_revision();
    assert!(world.can_put_item(counter.at, ItemKind::Bread));
    assert!(!world.can_put_item(wrong_floor, ItemKind::Bread));
    assert!(!world.put_item(wrong_floor, ItemKind::Bread));
    assert_eq!(
        world.stock_revision(),
        purchased,
        "a preview or rejected return changed inventory"
    );
    eprintln!(
        "seed={seed} v{} shop={shop:?} shelf={:?} loaves={shelf} now={} price={cost}",
        world.generation_version(),
        counter.at,
        bread_on_display(&world)
    );
    assert!(cost > 0);
    let scene = world.scenery_snapshot();
    assert!(std::ptr::eq(scene.worldgen(), world.worldgen()));
    assert_eq!(scene.player(), world.player());
    assert_eq!(scene.open_storey_doors(), world.open_storey_doors());
    assert_eq!(
        scene.pinned_legacy_building(),
        world.pinned_legacy_building()
    );
    assert_eq!(
        scene.player_cents(),
        0,
        "background geometry has no player account"
    );
    observe("purchase", &world);
    let bytes = world.to_binary_serial().expect("save");
    let quick = world.restore_matching_binary(&bytes).expect("quick load");
    let cold = (seed == 42 && !current).then(|| {
        let cache = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/cache");
        Sandbox::from_binary_cached(&bytes, &cache).expect("cold load")
    });
    for w in [&world, &quick].into_iter().chain(cold.iter()) {
        assert_eq!(w.player_cents(), 12000 - cost);
        assert_eq!(w.economy().accounts.balance(business), balance + cost);
        assert_eq!(w.economy().accounts.sum_all_balances(), total);
        assert_eq!(bread_on_display(w), shelf - 1);
        assert_eq!(carried_bread(w), pocket + 1);
        assert_eq!(w.gameplay_loop().trades_executed, 1);
        assert_eq!(
            w.gameplay_loop().ledger.last().expect("record").cents_delta,
            -cost
        );
    }
    let count = u32::from(
        counter
            .stacks
            .iter()
            .find(|s| s.item == ItemKind::Bread)
            .expect("loaves")
            .quantity,
    );
    let mut exhausted = world.restore_matching_binary(&bytes).expect("shelf state");
    for _ in 1..count {
        let (chosen, paid) = exhausted
            .buy_displayed_bread(Some(counter.at))
            .expect("remaining stock");
        assert_eq!(chosen.at, counter.at);
        assert_eq!(paid, cost);
    }
    assert_eq!(bread_on_display(&exhausted), shelf - count);
    assert_eq!(carried_bread(&exhausted), pocket + count);
    assert_eq!(exhausted.player_cents(), 12000 - i64::from(count) * cost);
    assert_eq!(
        exhausted.economy().accounts.balance(business),
        balance + i64::from(count) * cost
    );
    let empty = exhausted.to_binary_serial().expect("last unit");
    assert!(exhausted.buy_displayed_bread(Some(counter.at)).is_err());
    assert_eq!(exhausted.to_binary_serial().expect("repeat refused"), empty);
    let resumed = world
        .restore_matching_binary(&empty)
        .expect("empty fixture");
    assert_eq!(bread_on_display(&resumed), shelf - count);
    eprintln!(
        "depleted selected shelf={count} other shelf loaves={} duplicate sale refused",
        shelf - count
    );
    // Keep the constructed roadblock fixture separate from the ordinary encounter.
    if current {
        let fed = share_with_neighbor(quick, &floor);
        observe("share", &fed);
        if count > 1 {
            let answered = share_with_neighbor(exhausted, &floor);
            if seed == 573114 {
                assert!(
                    answered.bread_neighbors().iter().any(|r| r.hunger >= 10),
                    "retain a hungry alternative beside the person who is now full"
                );
            }
            observe("refusal", &answered);
        } else {
            assert_ne!(seed, 573114, "fixture must still exercise a second offer");
        }
    }
    assert!(world.reopen_nearby_delivery().is_err());
    if !world.economy().grocery_sites.contains(&shop) {
        world.economy_mut().grocery_sites.push(shop);
    }
    world.economy_mut().block_grocery_truck(shop, true);
    world.gameplay_loop_mut().supply_shock_active = true;
    let bulk = world.economy().spoilage.site_qty(shop, ItemKind::Bread);
    world.reopen_nearby_delivery().expect("blocked route");
    assert_eq!(
        world.economy().spoilage.site_qty(shop, ItemKind::Bread),
        bulk
    );
    assert_eq!(bread_on_display(&world), shelf - 1);
    assert_eq!(world.player_cents(), 12000 - cost);
    let after = world.to_binary_serial().expect("route opened");
    assert!(world.reopen_nearby_delivery().is_err());
    assert_eq!(world.to_binary_serial().expect("repeat"), after);
}

fn assert_shop_identities(world: &sandbox_world::Sandbox) {
    use sandbox_world::agents::{AgentController, AgentId};
    let agents = world.agent_store();
    let player = AgentId(0);
    assert_eq!(
        agents.controller(player),
        Some(AgentController::InputController)
    );
    assert_eq!(agents.get_warm(player).unwrap().stable_id, 0);
    let nearby = world.nearby_interactable_npcs(1);
    let neighbors = world.bread_neighbors();
    assert!(!neighbors.is_empty());
    for person in neighbors {
        let agent = agents
            .slot_for_stable_id(person.id)
            .expect("addressable resident");
        assert_ne!(agent, player);
        assert_eq!(agents.controller(agent), Some(AgentController::Autonomous));
        let warm = agents.get_warm(agent).unwrap();
        assert_eq!(
            (warm.stable_id, warm.hunger, warm.meals),
            (person.id, person.hunger, person.meals)
        );
        assert_eq!(world.agent_position(agent), person.at);
        assert_eq!(world.agent_needs(agent).hunger, person.hunger);
        assert!(nearby.iter().any(|(id, _, _)| *id == agent));
        let menu = world
            .interaction_menu_for(agent)
            .expect("shop conversation");
        assert_eq!(menu.npc_stable_id, person.id);
        assert_eq!(menu.npc_name, person.name);
    }
}

fn share_with_neighbor(mut world: Sandbox, floor: &worldgen::storeys::FloorPlan) -> Sandbox {
    let initial = carried_bread(&world);
    let mut target = None;
    for _ in 0..24 {
        world.advance_inhabitants();
        target = world
            .inhabitants()
            .into_iter()
            .filter(|r| r.at.level == world.player_level() && r.hunger >= 10)
            .find_map(|r| {
                venue_walk::adjacent(r.at.point)
                    .into_iter()
                    .filter(|&beside| {
                        world.can_step_between(beside, r.at.point) || world.is_walkable(beside)
                    })
                    .find_map(|beside| {
                        venue_walk::route(&world, floor, beside).map(|path| (r.clone(), path))
                    })
            });
        if target.is_some() {
            break;
        }
    }
    let (resident, steps) = target.expect("reachable hungry person on the shop floor");
    venue_walk::follow(&mut world, &steps);
    assert_shop_identities(&world);
    let player = sandbox_world::agents::AgentId(0);
    let player_needs = world.agent_needs(player);
    let before = world.inhabitants();
    let name = if initial == 1 {
        world.share_carried_bread().expect("share by hand")
    } else {
        let (speaker, reply) = world
            .offer_carried_bread(Some(resident.id))
            .expect("addressed offer");
        assert_eq!(reply, sandbox_world::inhabitants::MealReply::Accepted);
        assert_eq!(speaker.id, resident.id);
        speaker.name
    };
    eprintln!(
        "resident={} approached={} name={name} steps={}",
        resident.id,
        resident.name,
        steps.len()
    );
    assert_eq!(carried_bread(&world), initial - 1);
    assert_shop_identities(&world);
    assert_eq!(world.agent_needs(player), player_needs);
    assert_eq!(
        world
            .agent_store()
            .get_warm(player)
            .unwrap()
            .carrying_item(),
        (initial > 1).then_some(ItemKind::Bread)
    );
    let after = world.inhabitants();
    let recipient = after
        .iter()
        .find(|r| {
            before
                .iter()
                .any(|p| p.id == r.id && r.meals == p.meals + 1)
        })
        .expect("meal received");
    assert_eq!(recipient.hunger, 0);
    assert_eq!(recipient.name, name);
    assert_eq!(world.gameplay_loop().meals_shared, 1);
    let bytes = world.to_binary_serial().expect("after sharing");
    if initial == 1 {
        assert!(world.share_carried_bread().is_err());
        assert_eq!(world.to_binary_serial().expect("empty bag"), bytes);
    } else {
        assert_addressed_refusal(&mut world, recipient.id);
    }
    let restored = world
        .restore_matching_binary(&bytes)
        .expect("restore after meal");
    assert!(
        restored
            .inhabitants()
            .iter()
            .any(|r| r.id == recipient.id && r.meals == recipient.meals && r.hunger == 0)
    );
    assert_eq!(restored.gameplay_loop().meals_shared, 1);
    assert_shop_identities(&restored);
    world
}

/// Deliberately reproduce the old first-site slot collision in a copy.
/// The site and the actual player's stock still hold authoritative values.
fn check_legacy_site_repair(world: &Sandbox, id: u64, bytes: &[u8]) {
    use sandbox_world::agents::AgentId;
    let mut old = world.restore_matching_binary(bytes).expect("fixture copy");
    let player = AgentId(0);
    let slot = old.agents.slot_for_stable_id(id).unwrap();
    let mut k = *old.agents.get_kinematic(slot).unwrap();
    let mut w = *old.agents.get_warm(slot).unwrap();
    let dna = old.agents.dna_of(slot).unwrap();
    k.pos_x = old.player().x;
    k.pos_y = old.player().y;
    w.hunger = 65;
    w.meals = 0;
    w.set_carrying(Some(ItemKind::Bread));
    assert!(old.agents.despawn(slot));
    assert!(old.agents.despawn(player));
    assert_eq!(old.agents.spawn(k, w).unwrap(), player);
    old.agents.set_dna(player, dna);
    old.agents.add_bag_item(player, ItemKind::Bandage, 1);
    let broken = old.to_binary_serial().expect("old layout");
    let fixed = world.restore_matching_binary(&broken).expect("repair");
    assert_shop_identities(&fixed);
    let moved = fixed.agents.slot_for_stable_id(id).unwrap();
    assert_eq!(fixed.agents.dna_of(moved), Some(dna));
    assert_eq!(fixed.agents.bag_of(moved)[0].item, ItemKind::Bandage);
    assert!(fixed.agents.bag_of(player).is_empty());
    assert_eq!(fixed.player_cents(), world.player_cents());
    assert_eq!(carried_bread(&fixed), carried_bread(world));
    let repaired = fixed.to_binary_serial().unwrap();
    let again = world.restore_matching_binary(&repaired).unwrap();
    assert_eq!(again.agents.slot_for_stable_id(id), Some(moved));
    assert_eq!(again.to_binary_serial().unwrap(), repaired);
}

/// Repeat an offer to the *same* person with real stock still in the bag.
/// A failed retry with an empty bag does not exercise a refusal.
fn assert_addressed_refusal(world: &mut Sandbox, id: u64) {
    use sandbox_world::inhabitants::MealReply;
    let neighbors = world.bread_neighbors();
    assert!(neighbors.iter().any(|r| r.id == id && r.hunger == 0));
    let held = carried_bread(world);
    assert!(held > 0);
    let unchanged = world.to_binary_serial().expect("after first meal");
    check_legacy_site_repair(world, id, &unchanged);
    let missing = (0..=neighbors.len() as u64)
        .find(|candidate| neighbors.iter().all(|r| r.id != *candidate))
        .unwrap();
    assert!(world.offer_carried_bread(Some(missing)).is_err());
    assert_eq!(world.to_binary_serial().unwrap(), unchanged);
    let (speaker, reply) = world.offer_carried_bread(Some(id)).expect("an answer");
    assert_eq!(speaker.id, id);
    assert_eq!(reply, MealReply::Full);
    assert_eq!(carried_bread(world), held);
    assert_eq!(world.to_binary_serial().unwrap(), unchanged);
    let mut restored = world.restore_matching_binary(&unchanged).expect("reload");
    let before = restored.to_binary_serial().unwrap();
    let (same, again) = restored
        .offer_carried_bread(Some(id))
        .expect("after reload");
    assert_eq!((same.id, again), (id, MealReply::Full));
    assert_eq!(restored.to_binary_serial().unwrap(), before);
    eprintln!(
        "seed={} speaker={} full, retained={} other hungry neighbors={}",
        world.seed(),
        id,
        held,
        neighbors
            .iter()
            .filter(|r| r.id != id && r.hunger >= 10)
            .count()
    );
}

#[test]
fn no_shop_or_recipient_means_no_trade_restock_tip_or_reward() {
    for seed in [42, 388] {
        let mut world = Sandbox::new(seed);
        world.economy_mut().ensure_player_account(12000);
        let before = world.to_binary_serial().expect("before");
        assert!(world.buy_nearby_bread().is_err());
        assert!(world.share_carried_bread().is_err());
        assert_eq!(world.nearby_blocked_grocer(), None);
        assert_eq!(world.to_binary_serial().expect("after"), before);
    }
}
