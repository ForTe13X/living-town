use super::{
    pottery_visit::{crew_traffic, safe_view, walk},
    venue_walk::follow,
};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    inhabitants::Resident,
    stock::{ItemKind, ItemStack, StockContainer},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, error::Error};
use worldgen::{
    Point, PropSlot,
    regional::{PotteryProgram, PotteryShop, RegionalWorld},
    storeys::{FloorPlan, StoreyPosition},
};

type E = Box<dyn Error>;
pub struct ShopVisit {
    pub saves: BTreeMap<String, String>,
    pub routes: BTreeMap<String, Value>,
    pub report: Value,
}

fn signed(p: Point) -> StoreyPosition {
    StoreyPosition { point: p, level: 0 }
}
fn case(w: &Sandbox, s: PropSlot) -> StockContainer {
    w.active_stock()
        .into_iter()
        .find(|b| b.at == signed(s.point))
        .expect("registered merchandise")
}
fn count(items: &[ItemStack], item: ItemKind) -> u16 {
    items
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}
fn total(b: &StockContainer) -> u16 {
    b.stacks.iter().map(|i| i.quantity).sum()
}
fn position(w: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: w.player(),
        level: w.player_level(),
    }
}
fn stop(w: &Sandbox, name: &str) -> Value {
    json!({"name":name,"at":position(w)})
}
fn gated(w: &Sandbox, name: &str, check: Value) -> Value {
    json!({"name":name,"at":position(w),"shop_stock":check})
}
fn gate(w: &Sandbox, s: PropSlot, item: ItemKind) -> Value {
    let b = case(w, s);
    json!({"at":b.at,"item":item,"item_units":count(&b.stacks,item),"carried":count(&w.inventory(),item),"total":total(&b)})
}
fn route(w: &Sandbox, stops: Vec<Value>) -> Value {
    json!({"seed":w.seed(),"generator":w.generation_version(),"stops":stops})
}
fn state(w: &Sandbox, s: PropSlot) -> Value {
    let b = case(w, s);
    json!({"at":b.at,"capacity":b.capacity(),"role":format!("{:?}",b.role),"facing":b.facing,"stacks":b.stacks,"total":total(&b),"inventory":w.inventory(),"observer":position(w),"tick":w.inhabitant_tick()})
}
fn person(w: &Sandbox) -> Option<Resident> {
    w.inhabitants()
        .into_iter()
        .find(|p| p.occupation == "Pottery customer")
}
fn surfaces<'a>(s: &'a PotteryShop) -> impl Iterator<Item = PropSlot> + 'a {
    s.wares
        .iter()
        .chain(s.entrance_tables.iter().flatten())
        .copied()
}

fn customer_receipt(w: &mut Sandbox, s: &PotteryShop, out: &mut ShopVisit) -> Result<Value, E> {
    let original = w.to_json()?;
    let base: BTreeMap<_, _> = surfaces(s)
        .map(|slot| (slot.point, case(w, slot)))
        .collect();
    let mut source = None;
    let mut records = Vec::new();
    let mut stops = Vec::new();
    out.saves.insert("before-customer".into(), original.clone());
    for _ in 0..180 {
        w.advance_time(WORLD_TICK);
        let Some(actor) = person(w) else { continue };
        let Some(item) = actor.carrying else { continue };
        if source.is_none() {
            let here = surfaces(s)
                .find(|&slot| {
                    count(&base[&slot.point].stacks, item) == count(&case(w, slot).stacks, item) + 1
                })
                .ok_or("no debited customer shelf")?;
            assert_eq!(actor.at, signed(PotteryShop::working_side(here)));
            let start = w.restore_json(&original)?;
            stops.push(gated(&start, "shop-ready", gate(&start, here, item)));
            source = Some((here, item, actor.id));
        }
        let (here, paid, id) = source.unwrap();
        assert_eq!((item, actor.id), (paid, id));
        let name = if records.is_empty() {
            "customer-carrying"
        } else if actor.deliveries == 1 {
            "customer-paid"
        } else {
            continue;
        };
        if name == "customer-paid" {
            assert_eq!(actor.at, signed(PotteryShop::working_side(s.checkout)));
        }
        let mut check = gate(w, here, item);
        check["customer_carrying"] = json!(item);
        check["customer_deliveries"] = json!(actor.deliveries);
        stops.push(gated(w, name, check));
        let saved = w.to_json()?;
        assert_eq!(w.restore_json(&saved)?.to_json()?, saved);
        out.saves.insert(name.into(), saved);
        records.push(json!({"name":name,"person":actor,"fixture":state(w,here)}));
        if name == "customer-paid" {
            out.routes.insert("customer-route".into(), route(w, stops));
            return Ok(
                json!({"item":item,"source":signed(here.point),"source_before":base[&here.point].stacks,"checkout":signed(s.checkout.point),"events":records}),
            );
        }
    }
    Err(format!(
        "customer did not reach checkout from {:?} (last {:?})",
        position(w),
        person(w)
    )
    .into())
}

fn choose_case(w: &Sandbox, slots: &[PropSlot]) -> Option<PropSlot> {
    slots
        .iter()
        .copied()
        .filter_map(|p| {
            let b = case(w, p);
            (total(&b) >= 2).then_some((
                (
                    matches!(p.facing, 1 | 2),
                    b.stacks.len(),
                    total(&b),
                    std::cmp::Reverse(p.point),
                ),
                p,
            ))
        })
        .max_by_key(|(k, _)| *k)
        .map(|(_, p)| p)
}
fn snapshot(out: &mut ShopVisit, w: &Sandbox, name: &str) -> Result<(), E> {
    let saved = w.to_json()?;
    assert_eq!(w.restore_json(&saved)?.to_json()?, saved);
    out.saves.insert(name.into(), saved);
    Ok(())
}
fn verify_replay(w: &Sandbox, saved: &str) -> Result<(), E> {
    let mut warm = w.restore_json(saved)?;
    let mut cold = Sandbox::from_json(saved)?;
    for _ in 0..24 {
        warm.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(warm.to_json()?, cold.to_json()?);
    }
    Ok(())
}
fn stock_cycle(
    origin: &Sandbox,
    f: &FloorPlan,
    slot: PropSlot,
    label: &str,
    out: &mut ShopVisit,
) -> Result<Value, E> {
    let mut w = origin.restore_json(&origin.to_json()?)?;
    walk(&mut w, f, PotteryShop::working_side(slot))?;
    let b = case(&w, slot);
    assert!(w.stock_within_reach().iter().any(|s| s.at == b.at));
    let begin = w.to_json()?;
    let first = format!("{label}-stocked");
    out.saves.insert(first.clone(), begin.clone());
    let mut stops = vec![gated(&w, &first, gate(&w, slot, b.stacks[0].item))];
    let mut events = vec![json!({"name":first,"state":state(&w,slot)})];
    let mut picks = vec![];
    for layer in 0..b.stacks.iter().map(|s| s.quantity).max().unwrap() {
        picks.extend(
            b.stacks
                .iter()
                .filter(|s| s.quantity > layer)
                .map(|s| s.item),
        );
    }
    let n = picks.len();
    for (i, &item) in picks.iter().enumerate() {
        let previous = case(&w, slot);
        let bag = count(&w.inventory(), item);
        let revision = w.stock_revision();
        assert!(w.take_item(b.at, item));
        assert_eq!(
            count(&case(&w, slot).stacks, item) + 1,
            count(&previous.stacks, item)
        );
        assert_eq!(count(&w.inventory(), item), bag + 1);
        assert_ne!(w.stock_revision(), revision);
        let name = if i + 1 == n {
            format!("{label}-empty")
        } else if i + 1 == n / 2 {
            format!("{label}-partial")
        } else {
            format!("{label}-take-{}", i + 1)
        };
        let mut check = gate(&w, slot, item);
        check["action"] = json!("take");
        stops.push(gated(&w, &name, check));
        events.push(json!({"name":name,"state":state(&w,slot)}));
        if i + 1 == n || i + 1 == n / 2 {
            snapshot(out, &w, &name)?;
        }
    }
    assert!(case(&w, slot).stacks.is_empty());
    let empty = w.to_json()?;
    assert!(!w.take_item(b.at, picks[0]));
    assert_eq!(w.to_json()?, empty);
    w = Sandbox::from_json(&empty)?;
    assert_eq!(w.to_json()?, empty);
    assert!(case(&w, slot).stacks.is_empty());
    for (i, &item) in picks.iter().rev().enumerate() {
        let bag = count(&w.inventory(), item);
        assert!(w.put_item(b.at, item));
        assert_eq!(count(&w.inventory(), item) + 1, bag);
        let name = if i + 1 == n {
            format!("{label}-restored")
        } else {
            format!("{label}-return-{}", i + 1)
        };
        let mut check = gate(&w, slot, item);
        check["action"] = json!("return");
        stops.push(gated(&w, &name, check));
        events.push(json!({"name":name,"state":state(&w,slot)}));
    }
    let restored = w.to_json()?;
    assert_eq!(restored, begin);
    out.saves.insert(format!("{label}-restored"), restored);
    out.routes
        .insert(format!("{label}-route"), route(&w, stops));
    Ok(
        json!({"bin":b.at,"working_side":position(&w),"capacity":b.capacity(),"events":events,"identical_full_saves":true,"fresh_cold_empty":true}),
    )
}

pub fn visit(
    seed: u64,
    version: u32,
    program: PotteryProgram,
    address: Option<Point>,
) -> Result<ShopVisit, E> {
    let region = RegionalWorld::with_version(seed, version).ok_or("unknown region version")?;
    let shop = region
        .pottery_shops()
        .find(|s| s.program == program && address.is_none_or(|p| p == s.building))
        .ok_or("no registered pottery program")?
        .clone();
    let mut w = Sandbox::from_region_at(region, shop.street_to_door[0]).ok_or("missing street")?;
    let mut out = ShopVisit {
        saves: BTreeMap::new(),
        routes: BTreeMap::new(),
        report: Value::Null,
    };
    let mut stops = vec![stop(&w, "street")];
    snapshot(&mut out, &w, "street")?;
    follow(&mut w, &shop.street_to_door[1..]);
    stops.push(stop(&w, "entrance"));
    let f = w
        .active_interior()
        .ok_or("grade")?
        .floor(0)
        .unwrap()
        .clone();
    let crew = crew_traffic(&w)?;
    let high: Vec<_> = shop
        .wares
        .iter()
        .filter(|s| !shop.retail_island.contains(s))
        .copied()
        .collect();
    let tables: Vec<_> = shop.entrance_tables.iter().flatten().copied().collect();
    let groups = [
        ("tall", high.as_slice()),
        ("island", shop.retail_island.as_slice()),
        ("table", tables.as_slice()),
    ];
    let baseline: Vec<_> = surfaces(&shop).map(|s| state(&w, s)).collect();
    for (name, group) in groups {
        if let Some(slot) = choose_case(&w, group) {
            let target = safe_view(&w, &f, &shop, slot.point, &crew)?;
            walk(&mut w, &f, target)?;
            let key = format!("{name}-view");
            stops.push(stop(&w, &key));
            snapshot(&mut out, &w, &key)?;
        }
    }
    let view = safe_view(&w, &f, &shop, shop.checkout.point, &crew)?;
    walk(&mut w, &f, view)?;
    stops.push(stop(&w, "checkout-view"));
    snapshot(&mut out, &w, "checkout-view")?;
    out.routes.insert("street-route".into(), route(&w, stops));
    let customer = customer_receipt(&mut w, &shop, &mut out)?;
    verify_replay(&w, &out.saves["customer-carrying"])?;
    w.advance_time(WORLD_TICK * 280);
    let mut cycles = BTreeMap::new();
    for (name, group) in groups {
        if let Some(slot) = choose_case(&w, group) {
            cycles.insert(name, stock_cycle(&w, &f, slot, name, &mut out)?);
        }
    }
    let after: Vec<_> = surfaces(&shop).map(|s| state(&w, s)).collect();
    out.report = json!({"seed":seed,"generator":version,"program":format!("{program:?}"),"building":shop.building,"street":shop.street_to_door,"initial_sale_stock":baseline,"settled_sale_stock":after,"crew_stands":w.pottery_crew_stands(),"customer":customer,"cycles":cycles,"cold_replay_ticks":24,"fitted_capacity":shop.fitted_sales_displays});
    Ok(out)
}
