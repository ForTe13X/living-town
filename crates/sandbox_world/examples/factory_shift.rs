//! Walk the fitted supply line forward; save at the first physical conversion.
use sandbox_world::{
    Sandbox,
    stock::{ItemKind, Shipment},
};
use std::{env, fs, path::PathBuf};
use worldgen::Point;
use worldgen::regional::{FactorySector, SiteKind};

/// Start an observer beside the shipment's actual receiving furniture, on a
/// walkable square accepted by the normal save loader. Keep all inventories,
/// workers, clock, factory edits and shipments from the first-arrival world.
fn receiving_witness(
    world: &Sandbox,
    s: &Shipment,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let mut snapshot: serde_json::Value = serde_json::from_str(&world.to_json()?)?;
    for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        let p = Point::new(s.receiver.point.x + dx, s.receiver.point.y + dy);
        snapshot["player"] = serde_json::to_value(p)?;
        let Ok(mut observed) = world.restore_json(&serde_json::to_string(&snapshot)?) else {
            continue;
        };
        if observed
            .active_building_plan()
            .is_none_or(|b| b.id != s.customer)
        {
            continue;
        }
        let before = observed.stock_within_reach();
        if !observed.take_item(s.receiver, s.item) {
            continue;
        }
        let eaten = if s.item == ItemKind::Preserves {
            assert!(observed.eat_item(s.item));
            true
        } else {
            false
        };
        let restored = observed.restore_json(&observed.to_json()?)?;
        assert_eq!(restored.inventory(), observed.inventory());
        return Ok(
            serde_json::json!({"method":"Receiving observer moved to a loader-validated adjacent tile. All goods and time are from the landed shipment. Pickup and consumption use ordinary player commands.", "player":p,"shipment":s,"shelfUnits":before.iter().find(|b|b.at==s.receiver).unwrap().stacks,"consumed":eaten,"inventory":restored.inventory(),"mealCount":restored.meals_eaten()}),
        );
    }
    Err("No reachable receiving side".into())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let seed = args.next().ok_or("seed")?.parse()?;
    let output = PathBuf::from(args.next().ok_or("output directory")?);
    fs::create_dir_all(&output)?;
    let region = Sandbox::new_region(seed).ok_or("region")?;
    for sector in [
        FactorySector::TextileMill,
        FactorySector::WoodProducts,
        FactorySector::FoodProcessing,
    ] {
        let mut world = region
            .fresh_site_visit(SiteKind::Factory(Some(sector)))
            .ok_or("missing site")?;
        let id = world.active_building_plan().ok_or("building")?.id;
        println!("{} {:?} player {:?}", sector.slug(), id, world.player());
        let mut trace = vec![];
        let mut snapshot = None;
        let mut transit_save = None;
        assert!(
            world
                .active_stock()
                .iter()
                .filter(|b| b.role == worldgen::PropRole::Shelf)
                .all(|b| b.stacks.is_empty())
        );
        world.advance_inhabitants();
        let order = *world
            .produce_in_transit()
            .first()
            .ok_or("no primary source")?;
        println!(
            "{} source {:?} arrives {}",
            sector.slug(),
            order.plot,
            order.due
        );
        let dispatched = world.to_json()?;
        let mut missing_order: serde_json::Value = serde_json::from_str(&dispatched)?;
        missing_order["stock"]["incoming"] = serde_json::json!([]);
        assert!(
            world
                .restore_json(&serde_json::to_string(&missing_order)?)
                .is_err()
        );
        world = world.restore_json(&dispatched)?;
        fs::write(
            output.join(format!("{}-harvest-in-transit.json", sector.slug())),
            &dispatched,
        )?;
        let mut src: serde_json::Value = serde_json::from_str(&dispatched)?;
        src["player"] = serde_json::to_value(order.plot.anchor)?;
        let mut field = world.restore_json(&serde_json::to_string(&src)?)?;
        let remaining = field.plot_remaining(order.plot);
        fs::write(
            output.join(format!("{}-source.json", sector.slug())),
            field.to_json()?,
        )?;
        assert_eq!(remaining, order.plot.capacity - order.quantity);
        for _ in 0..remaining {
            assert!(field.harvest_nearby().is_some());
        }
        assert_eq!(field.harvest_nearby(), None);
        let depleted = field.restore_json(&field.to_json()?)?;
        assert_eq!(depleted.plot_remaining(order.plot), 0);
        fs::write(
            output.join(format!("{}-harvested-source.json", sector.slug())),
            depleted.to_json()?,
        )?;
        for tick in 2..=order.due + 600 {
            let prior = world.production_totals().clone();
            let before = if prior.is_empty() && tick >= order.due {
                Some(world.to_json()?)
            } else {
                None
            };
            world.advance_inhabitants();
            if tick == order.due {
                assert!(world.produce_received().contains(&order));
                assert!(world.production_totals().is_empty());
                fs::write(
                    output.join(format!("{}-harvest-received.json", sector.slug())),
                    world.to_json()?,
                )?;
            }
            if transit_save.is_none() && !world.freight_in_transit().is_empty() {
                transit_save = Some(world.to_json()?);
            }
            if world.production_totals() != &prior {
                if snapshot.is_none() {
                    snapshot = before;
                }
                trace.push(serde_json::json!({"tick":tick,"totals":world.production_totals(),"people":world.inhabitants()}));
            }
        }
        let cargo = transit_save.ok_or_else(|| {
            format!(
                "{} never dispatched: {:?}, receipts {:?}, workers {:?}, racks {:?}",
                sector.slug(),
                world.production_totals(),
                world.produce_received(),
                world.inhabitants(),
                world
                    .active_stock()
                    .into_iter()
                    .filter(|s| s.role == worldgen::PropRole::Shelf)
                    .collect::<Vec<_>>()
            )
        })?;
        let mut fresh = world.restore_json(&cargo)?;
        let first = fresh.freight_in_transit()[0].clone();
        let origin_tick = fresh.inhabitant_tick();
        while fresh.inhabitant_tick() < first.due {
            fresh.advance_inhabitants();
        }
        let received = fresh
            .freight_delivered()
            .get(&first.item)
            .copied()
            .unwrap_or(0);
        if received < u32::from(first.quantity) {
            return Err("scheduled customer did not receive stock".into());
        }
        let landed = Sandbox::from_json(&fresh.to_json()?)?;
        assert_eq!(landed.freight_delivered(), fresh.freight_delivered());
        let witness = receiving_witness(&landed, &first)?;
        fs::write(
            output.join(format!("{}-customer.json", sector.slug())),
            serde_json::to_vec_pretty(&witness)?,
        )?;
        let mut missing: serde_json::Value = serde_json::from_str(&cargo)?;
        missing["stock"]["freight"] = serde_json::json!([]);
        assert!(
            world
                .restore_json(&serde_json::to_string(&missing)?)
                .is_err()
        );
        let mut bad: serde_json::Value = serde_json::from_str(&cargo)?;
        let batches = bad["stock"]["production"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        *batches = serde_json::json!(batches.as_u64().unwrap() + 1);
        assert!(world.restore_json(&serde_json::to_string(&bad)?).is_err());
        fs::write(
            output.join(format!("{}-in-transit.json", sector.slug())),
            cargo,
        )?;
        fs::write(
            output.join(format!("{}-first-arrival.json", sector.slug())),
            fresh.to_json()?,
        )?;
        println!(
            "{} tick {origin_tick} shipment {:?}, received {received} units at {}",
            sector.slug(),
            first,
            first.due
        );
        if let Some(json) = snapshot {
            fs::write(
                output.join(format!("{}-before-work.json", sector.slug())),
                json,
            )?;
        }
        fs::write(
            output.join(format!("{}-trace.json", sector.slug())),
            serde_json::to_vec_pretty(&trace)?,
        )?;
        fs::write(
            output.join(format!("{}-end.json", sector.slug())),
            world.to_json()?,
        )?;
        let reloaded = world.restore_json(&world.to_json()?)?;
        println!(
            "{:?} {} conversions {:?}, {} residents",
            sector,
            reloaded.production_totals().values().sum::<u32>(),
            reloaded.production_totals(),
            reloaded.inhabitants().len()
        );
    }
    Ok(())
}
