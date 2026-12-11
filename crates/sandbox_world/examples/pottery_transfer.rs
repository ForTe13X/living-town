//! Fire a potter's upper-storey greenware in the neighboring grade workshop.
#[allow(dead_code)]
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[path = "common/pottery_street.rs"]
mod pottery_street;
#[allow(dead_code)]
#[path = "../tests/common/pottery_visit.rs"]
mod pottery_visit;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use sandbox_world::{
    Sandbox, WORLD_TICK, WorldSource,
    pottery::FIRE_TICKS,
    stock::ItemKind::{self, Igniter, StonewareMug, Timber, UnfiredMug},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
};
use worldgen::{
    PropSlot,
    regional::{PotteryProgram, PotteryShop},
    storeys::StoreyPosition,
};
type E = Box<dyn Error>;
fn check(out: &Path, w: &Sandbox, name: &str, gate: Option<Value>) -> Result<Value, E> {
    let saved = w.to_json()?;
    assert_eq!(w.restore_json(&saved)?.to_json()?, saved);
    fs::write(out.join(format!("{name}.json")), saved)?;
    let mut stop =
        json!({"name":name,"at":StoreyPosition{point:w.player(),level:w.player_level()}});
    if let Some(g) = gate {
        stop["pottery"] = g;
    }
    Ok(stop)
}
fn count(w: &Sandbox, item: ItemKind) -> u16 {
    w.inventory()
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}
fn at(s: PropSlot, level: i8) -> StoreyPosition {
    StoreyPosition {
        point: s.point,
        level,
    }
}
fn main() -> Result<(), E> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(
        args.next()
            .ok_or("usage: pottery_transfer UPPER-RACKED.json OUT")?,
    );
    let out = PathBuf::from(args.next().ok_or("output directory")?);
    fs::create_dir_all(&out)?;
    let mut w = Sandbox::from_json(&fs::read_to_string(input)?)?;
    let id = w.active_building_plan().ok_or("upper workshop")?.id;
    let WorldSource::Region(r) = w.worldgen() else {
        return Err("region required".into());
    };
    let source = r
        .pottery_shop(id)
        .filter(|s| s.program == PotteryProgram::UpperWet && w.player_level() == s.level)
        .ok_or("upper wet room")?
        .clone();
    let dest = r
        .pottery_shops()
        .filter(|s| {
            s.bank == source.bank && s.program == PotteryProgram::Production && s.kiln.is_some()
        })
        .min_by_key(|s| pottery_street::dist(id, s.building))
        .ok_or("neighboring firing workshop")?
        .clone();
    let top = w.active_interior().ok_or("upper premises")?.clone();
    let upper = top.floor(source.level).unwrap();
    let lower = top.floor(0).unwrap();
    let flight = top.stairs.first().ok_or("paired stairs")?;
    pottery_visit::walk(&mut w, upper, PotteryShop::working_side(source.rack))?;
    let qty = pottery_visit::units(&w, source.rack, source.level, UnfiredMug);
    if count(&w, UnfiredMug) != 0 || qty == 0 {
        return Err("expected a genuinely stocked greenware rack".into());
    }
    check(&out, &w, "upper-rack", None)?;
    assert!(w.take_item(at(source.rack, source.level), UnfiredMug));
    assert_eq!(
        pottery_visit::units(&w, source.rack, source.level, UnfiredMug),
        qty - 1
    );
    let mut stops = vec![check(&out, &w, "upper-green", None)?];
    pottery_visit::walk(&mut w, upper, flight.upper.point)?;
    stops.push(check(&out, &w, "upper-landing", None)?);
    assert_eq!(w.stair_destination(false), Some(flight.lower));
    assert!(w.use_stairs(false));
    stops.push(check(&out, &w, "grade-foot", None)?);
    pottery_visit::walk(&mut w, lower, source.entrance)?;
    stops.push(check(&out, &w, "wet-shop-door", None)?);
    let exterior = source
        .street_to_door
        .iter()
        .rev()
        .nth(1)
        .ok_or("wet store apron")?;
    venue_walk::follow(&mut w, &[*exterior]);
    let route = pottery_street::street_path(&w, dest.entrance)
        .ok_or("sidewalk between two ordinary doors")?;
    let mut surfaces = BTreeMap::<String, usize>::new();
    for p in route.iter().take(route.len() - 1) {
        *surfaces
            .entry(format!("{:?}", w.tile(*p).terrain))
            .or_default() += 1;
    }
    let mid = route.len() / 2;
    venue_walk::follow(&mut w, &route[..mid]);
    stops.push(check(&out, &w, "common-sidewalk", None)?);
    venue_walk::follow(&mut w, &route[mid..]);
    stops.push(check(&out, &w, "kiln-shop-door", None)?);
    assert_eq!(w.active_building_plan().unwrap().id, dest.building);
    let floor = w.active_interior().unwrap().floor(0).unwrap().clone();
    let kiln = dest.kiln.unwrap()[0];
    pottery_visit::walk(&mut w, &floor, PotteryShop::working_side(kiln))?;
    let fuel = pottery_visit::units(&w, kiln, 0, Timber);
    let igniters = pottery_visit::units(&w, kiln, 0, Igniter);
    let start = w.pottery_workshop().unwrap();
    let station = at(kiln, 0);
    let gate = |stage: &str| json!({"station":"kiln","stage":stage});
    stops.push(check(&out, &w, "two-shop-kiln", Some(gate("idle")))?);
    assert!(w.operate_pottery(station));
    assert_eq!(count(&w, UnfiredMug), 0);
    stops.push(check(
        &out,
        &w,
        "transferred-firing",
        Some(json!({"station":"kiln","stage":"firing","operator":"player","action":"start"})),
    )?);
    let mut cold = Sandbox::from_json(&w.to_json()?)?;
    for _ in 0..FIRE_TICKS {
        w.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, cold.to_json()?);
    }
    stops.push(check(
        &out,
        &w,
        "transferred-ready",
        Some(gate("kiln_ready")),
    )?);
    assert!(w.operate_pottery(station));
    stops.push(check(
        &out,
        &w,
        "transferred-fired",
        Some(json!({"station":"kiln","stage":"idle","action":"collect","inventory_mugs":1})),
    )?);
    assert_eq!(count(&w, StonewareMug), 1);
    let end = w.pottery_workshop().unwrap();
    assert_eq!(end.formed, start.formed);
    assert_eq!(end.fired, start.fired + 1);
    assert_eq!(pottery_visit::units(&w, kiln, 0, Timber), fuel - 1);
    assert_eq!(pottery_visit::units(&w, kiln, 0, Igniter), igniters);
    pottery_visit::walk(&mut w, &floor, PotteryShop::working_side(dest.display))?;
    let stock = pottery_visit::units(&w, dest.display, 0, StonewareMug);
    assert!(w.put_item(at(dest.display, 0), StonewareMug));
    assert_eq!(
        pottery_visit::units(&w, dest.display, 0, StonewareMug),
        stock + 1
    );
    assert_eq!(count(&w, StonewareMug), 0);
    stops.push(check(
        &out,
        &w,
        "sales-shelf",
        Some(json!({"action":"return_mug","inventory_mugs":0,"display_units":stock+1})),
    )?);
    check(&out, &w, "transferred-stocked", None)?;
    fs::write(
        out.join("route.json"),
        serde_json::to_string_pretty(
            &json!({"seed":w.seed(),"generator":w.generation_version(),"stops":stops}),
        )?,
    )?;
    fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(
            &json!({"seed":w.seed(),"source":source.building,"destination":dest.building,"rack":at(source.rack,source.level),"source_rack_before":qty,"source_rack_after":qty-1,"upper_stair":flight.upper,"lower_stair":flight.lower,"outdoor_steps":route.len(),"outdoor_terrain":surfaces,"outdoor_path":route,"kiln":station,"destination_formed":[start.formed,end.formed],"destination_fired":[start.fired,end.fired],"timber":[fuel,fuel-1],"igniter":[igniters,igniters],"display":at(dest.display,0),"display_counts":[stock,stock+1],"cold_firing_ticks":FIRE_TICKS}),
        )?,
    )?;
    Ok(())
}
