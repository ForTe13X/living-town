use super::{
    indoor_walk::{path_to, paths},
    venue_walk::{adjacent, follow},
};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    pottery::{PotteryOperator, PotteryStage},
    stock::ItemKind,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
};
use worldgen::{
    Point, PropSlot,
    regional::{PotteryProgram, PotteryShop, RegionalWorld},
    storeys::{FloorPlan, StoreyPosition},
};
type E = Box<dyn Error>;
fn at(p: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point: p, level }
}
fn on(w: &Sandbox) -> StoreyPosition {
    at(w.player(), w.player_level())
}
fn side(s: PropSlot) -> Point {
    PotteryShop::working_side(s)
}
fn dist(p: Point, q: Point) -> u32 {
    p.x.abs_diff(q.x) + p.y.abs_diff(q.y)
}
pub fn units(w: &Sandbox, s: PropSlot, level: i8, item: ItemKind) -> u16 {
    w.stock_on_floor(level)
        .into_iter()
        .find(|b| b.at.point == s.point)
        .and_then(|b| b.stacks.into_iter().find(|i| i.item == item))
        .map_or(0, |i| i.quantity)
}
pub fn walk(w: &mut Sandbox, f: &FloorPlan, p: Point) -> Result<(), E> {
    for _ in 0..80 {
        let m = paths(w, f);
        if m.contains_key(&p) {
            follow(w, &path_to(&m, p));
            return Ok(());
        }
        w.advance_time(WORLD_TICK);
    }
    Err(format!("no foot route from {:?} to {p:?}", on(w)).into())
}
pub(crate) struct CrewTraffic {
    stands: BTreeSet<Point>,
    aisle: BTreeSet<Point>,
}
pub(crate) fn crew_traffic(w: &Sandbox) -> Result<CrewTraffic, E> {
    let stands = w
        .pottery_crew_stands()
        .into_iter()
        .map(|at| at.point)
        .collect();
    let mut shift = w.restore_json(&w.to_json()?)?;
    let mut aisle = BTreeSet::new();
    for _ in 0..120 {
        shift.advance_time(WORLD_TICK);
        aisle.extend(
            shift
                .inhabitants()
                .into_iter()
                .filter(|p| p.at.level == shift.player_level())
                .map(|p| p.at.point),
        );
    }
    Ok(CrewTraffic { stands, aisle })
}
pub(crate) fn safe_view(
    w: &Sandbox,
    f: &FloorPlan,
    s: &PotteryShop,
    near: Point,
    traffic: &CrewTraffic,
) -> Result<Point, E> {
    let occupied: BTreeSet<_> = f.props.iter().map(|p| p.point).collect();
    let targets: BTreeSet<_> = s
        .wheels
        .iter()
        .map(|w| w[0])
        .chain(s.kiln.map(|k| k[0]))
        .chain([s.sink, s.clay, s.rack])
        .chain(s.bench.iter().copied())
        .filter(|_| f.level == s.level)
        .chain((f.level == 0).then_some(s.checkout))
        .chain(
            s.wares
                .iter()
                .chain(&s.reserve)
                .chain(s.entrance_tables.iter().flatten())
                .copied()
                .filter(|_| f.level == 0),
        )
        .map(side)
        .collect();
    let mut choices: Vec<_> = paths(w, f)
        .keys()
        .copied()
        .filter(|p| {
            !targets.contains(p)
                && !traffic.stands.contains(p)
                && f.cell(*p)
                    .is_some_and(|k| matches!(k, worldgen::storeys::FloorCellKind::Room(_)))
        })
        .collect();
    choices.sort_by_key(|p| {
        (
            f.cell(*p) != f.cell(near),
            traffic.aisle.contains(p),
            // Give a person retrieving a vessel space to pass the visitor during checkout.
            dist(*p, side(s.checkout)) <= 1 && f.level == 0,
            dist(*p, near).abs_diff(2),
            dist(*p, near),
            *p,
        )
    });
    for p in choices {
        let start = *targets.first().ok_or("no fixture approaches")?;
        let mut seen = BTreeSet::from([start]);
        let mut q = VecDeque::from([start]);
        while let Some(v) = q.pop_front() {
            for n in adjacent(v) {
                if n != p
                    && !occupied.contains(&n)
                    && f.cell(n).is_some_and(|c| c.walkable())
                    && f.edge_between(v, n).is_none_or(|e| {
                        matches!(e.kind, worldgen::storeys::FloorEdgeKind::Door { .. })
                    })
                    && seen.insert(n)
                {
                    q.push_back(n);
                }
            }
        }
        if targets.is_subset(&seen) {
            return Ok(p);
        }
    }
    Err("need non-blocking workshop observer".into())
}
pub struct Visit {
    pub world: Sandbox,
    pub shop: PotteryShop,
    pub saves: BTreeMap<String, String>,
    pub routes: BTreeMap<String, Value>,
    pub report: Value,
}
fn stop(
    w: &Sandbox,
    k: &str,
    saves: &mut BTreeMap<String, String>,
    stops: &mut Vec<Value>,
) -> Result<(), E> {
    saves.insert(k.into(), w.to_json()?);
    stops.push(json!({"name":k,"at":on(w)}));
    Ok(())
}
fn frame(w: &Sandbox, s: &PotteryShop) -> Value {
    use ItemKind::*;
    json!({"tick":w.inhabitant_tick(),"workshop":w.pottery_workshop(),"people":w.inhabitants(),"clay":units(w,s.clay,s.level,Clay),
        "water":units(w,s.sink,s.level,WaterMeasure),"rack":units(w,s.rack,s.level,UnfiredMug),
        "fuel":s.kiln.map(|k|units(w,k[0],s.level,Timber)),"igniters":s.kiln.map(|k|units(w,k[0],s.level,Igniter)),
        "display":units(w,s.display,0,StonewareMug),"inventory":w.inventory()})
}
fn route(seed: u64, stops: Vec<Value>) -> Value {
    json!({"generator":63,"seed":seed,"stops":stops})
}
fn gated(name: &str, w: &Sandbox, gate: Value) -> Value {
    json!({"name":name,"at":on(w),"pottery":gate})
}
pub fn visit(seed: u64, program: PotteryProgram, address: Option<Point>) -> Result<Visit, E> {
    use ItemKind::*;
    let r = RegionalWorld::with_version(seed, 63).ok_or("v63")?;
    let s = r
        .pottery_shops()
        .find(|s| s.program == program && address.is_none_or(|p| p == s.building))
        .ok_or("no fitted pottery shop")?
        .clone();
    let b = r
        .buildings_in_chunk(s.building.chunk())
        .into_iter()
        .find(|b| b.id == s.building)
        .ok_or("building")?;
    let storeys = b.resolved_storeys.as_ref().unwrap();
    let f = storeys.floor(s.level).unwrap();
    let mut w = Sandbox::from_region_at(r, s.street_to_door[0]).ok_or("ordinary street")?;
    let (mut saves, mut routes) = (BTreeMap::new(), BTreeMap::new());
    let mut stops = vec![];
    stop(&w, "street", &mut saves, &mut stops)?;
    follow(&mut w, &s.street_to_door[1..]);
    stop(&w, "entrance", &mut saves, &mut stops)?;
    let grade = storeys.floor(0).unwrap();
    let grade_idle = crew_traffic(&w)?;
    let retail_view = safe_view(&w, grade, &s, s.display.point, &grade_idle)?;
    walk(&mut w, grade, retail_view)?;
    stop(&w, "retail-display", &mut saves, &mut stops)?;
    let mut retail = w.restore_json(&w.to_json()?)?;
    let mut detail = vec![json!({"name":"retail-display","at":on(&retail)})];
    for (name, fixture) in [
        ("checkout", Some(s.checkout)),
        ("retail-island", s.retail_island.first().copied()),
        ("stockroom", s.reserve.first().copied()),
    ] {
        if let Some(fixture) = fixture {
            let view = safe_view(&retail, grade, &s, fixture.point, &grade_idle)?;
            walk(&mut retail, grade, view)?;
            stop(&retail, name, &mut saves, &mut detail)?;
        }
    }
    routes.insert("retail-route".into(), route(seed, detail));
    if s.level == 1 {
        let flight = storeys.stairs.first().ok_or("physical upper stairs")?;
        walk(&mut w, grade, flight.lower.point)?;
        stop(&w, "stair-foot", &mut saves, &mut stops)?;
        assert_eq!(w.stair_destination(true), Some(flight.upper));
        assert!(w.use_stairs(true));
        stop(&w, "stair-landing", &mut saves, &mut stops)?;
    }
    let idle = if s.level == 0 {
        grade_idle
    } else {
        crew_traffic(&w)?
    };
    for (n, slot) in [
        ("wheel-side", s.wheels[0][0]),
        ("sink", s.sink),
        ("workbench", s.bench[0]),
        ("rack", s.rack),
    ] {
        let view = safe_view(&w, f, &s, slot.point, &idle)?;
        walk(&mut w, f, view)?;
        stop(&w, n, &mut saves, &mut stops)?;
    }
    if let Some(pair) = s.kiln {
        let view = safe_view(&w, f, &s, pair[0].point, &idle)?;
        walk(&mut w, f, view)?;
        stop(&w, "kiln-side", &mut saves, &mut stops)?;
    }
    let view = safe_view(&w, f, &s, s.wheels[0][0].point, &idle)?;
    walk(&mut w, f, view)?;
    stop(&w, "before-work", &mut saves, &mut stops)?;
    routes.insert("route".into(), route(seed, stops));
    let before = w.to_json()?;
    let mut machine_stops = vec![gated(
        "workshop-idle",
        &w,
        json!({"stage":"idle","formed":0,"fired":0}),
    )];
    let mut events = vec![frame(&w, &s)];
    let mut next = 0;
    let checks = [
        ("forming", json!({"stage":"forming","operator":"resident"})),
        (
            "wheel-ready",
            json!({"stage":"wheel_ready","operator":"resident"}),
        ),
        (
            "carrying-green",
            json!({"carrying":"unfired_mug","rack_units":0}),
        ),
        ("racked", json!({"rack_units":1})),
        (
            "firing",
            json!({"station":"kiln","stage":"firing","operator":"resident"}),
        ),
        ("kiln-ready", json!({"station":"kiln","stage":"kiln_ready"})),
        (
            "carrying-fired",
            json!({"carrying":"stoneware_mug","fired":1}),
        ),
        ("on-display", json!({"display_units":1,"fired":1})),
    ];
    let goal = if s.kiln.is_some() { checks.len() } else { 4 };
    for _ in 0..420 {
        w.advance_time(WORLD_TICK);
        let state = w.pottery_workshop().unwrap();
        let person = w
            .inhabitants()
            .into_iter()
            .find(|p| p.occupation == "Potter")
            .ok_or("missing named operator")?;
        let rack = units(&w, s.rack, s.level, UnfiredMug);
        let display = units(&w, s.display, 0, StonewareMug);
        let ok = match next {
            0 => state.wheels[0].stage == PotteryStage::Forming,
            1 => state.wheels[0].stage == PotteryStage::WheelReady,
            2 => person.carrying == Some(UnfiredMug) && rack == 0,
            3 => rack == 1,
            4 => state.kiln.is_some_and(|m| m.stage == PotteryStage::Firing),
            5 => state
                .kiln
                .is_some_and(|m| m.stage == PotteryStage::KilnReady),
            6 => person.carrying == Some(StonewareMug),
            7 => display == 1,
            _ => false,
        };
        if ok {
            let (name, gate) = &checks[next];
            let saved = w.to_json()?;
            let cold = w.restore_json(&saved)?;
            assert_eq!(saved, cold.to_json()?);
            saves.insert(name.to_string(), saved);
            machine_stops.push(gated(name, &w, gate.clone()));
            events.push(frame(&w, &s));
            next += 1;
            if next == goal {
                break;
            }
        }
    }
    if next != goal {
        return Err(format!(
            "incomplete pottery shift {next}/{goal} at {view:?}: {}",
            frame(&w, &s)
        )
        .into());
    }
    routes.insert("production-route".into(), route(seed, machine_stops));
    let mut replay = w.restore_json(&w.to_json()?)?;
    for _ in 0..24 {
        w.advance_time(WORLD_TICK);
        replay.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, replay.to_json()?);
    }
    let mut receipt = Value::Null;
    if let Some(ready) = saves.get("on-display") {
        let mut buyer = w.restore_json(ready)?;
        walk(&mut buyer, grade, side(s.display))?;
        let n = units(&buyer, s.display, 0, StonewareMug);
        saves.insert("customer-shelf".into(), buyer.to_json()?);
        assert!(buyer.take_item(at(s.display.point, 0), StonewareMug));
        assert_eq!(units(&buyer, s.display, 0, StonewareMug), n - 1);
        let packed = buyer.to_json()?;
        assert_eq!(buyer.restore_json(&packed)?.to_json()?, packed);
        saves.insert("customer-mug".into(), packed);
        receipt = json!({"source":"resident_made_display","fixture":at(s.display.point,0),"player":on(&buyer),"before":n,"after":n-1,"inventory":buyer.inventory()});
    }
    let mut books = Value::Null;
    if let Some(shelf) = s
        .wares
        .iter()
        .find(|slot| units(&w, **slot, 0, ReferenceBook) > 0)
    {
        let mut browser = w.restore_json(&before)?;
        walk(&mut browser, grade, side(*shelf))?;
        let n = units(&browser, *shelf, 0, ReferenceBook);
        let site = at(shelf.point, 0);
        let full = browser.to_json()?;
        saves.insert("bookshelf".into(), full.clone());
        for _ in 0..n {
            assert!(browser.take_item(site, ReferenceBook));
        }
        assert!(!browser.take_item(site, ReferenceBook));
        let empty = browser.to_json()?;
        saves.insert("books-borrowed".into(), empty.clone());
        browser = browser.restore_json(&empty)?;
        for _ in 0..n {
            assert!(browser.put_item(site, ReferenceBook));
        }
        assert_eq!(browser.to_json()?, full);
        saves.insert("books-returned".into(), full);
        books = json!({"fixture":site,"before":n,"after_borrow":0,"after_return":n});
    }
    let mut manual = w.restore_json(&before)?;
    walk(&mut manual, f, side(s.clay))?;
    assert!(manual.take_item(at(s.clay.point, s.level), Clay));
    walk(&mut manual, f, side(s.sink))?;
    for _ in 0..3 {
        assert!(manual.take_item(at(s.sink.point, s.level), WaterMeasure));
    }
    let n = s.wheels.len() - 1;
    let wheel = s.wheels[n][0];
    let station = at(wheel.point, s.level);
    walk(&mut manual, f, side(wheel))?;
    assert!(manual.operate_pottery(station));
    manual.advance_time(WORLD_TICK);
    let away = adjacent(side(wheel))
        .into_iter()
        .find(|p| {
            manual.can_step_between(manual.player(), *p)
                && !s.wheels.iter().any(|other| side(other[0]) == *p)
        })
        .ok_or("wheel departure")?;
    let held = manual.pottery_machine(station).unwrap().remaining;
    walk(&mut manual, f, away)?;
    manual.advance_time(WORLD_TICK * 2);
    assert_eq!(manual.pottery_machine(station).unwrap().remaining, held);
    assert!(!manual.cancel_pottery(station));
    walk(&mut manual, f, side(wheel))?;
    assert!(manual.cancel_pottery(station));
    assert!(!manual.cancel_pottery(station));
    let mut player_stops = vec![gated(
        "player-at-wheel",
        &manual,
        json!({"wheel":n,"stage":"idle"}),
    )];
    saves.insert("before-player".into(), manual.to_json()?);
    assert!(manual.operate_pottery(station));
    assert!(!manual.operate_pottery(station));
    player_stops.push(gated(
        "player-forming",
        &manual,
        json!({"wheel":n,"stage":"forming","operator":"player","action":"start"}),
    ));
    let work = manual.to_json()?;
    manual = manual.restore_json(&work)?;
    assert_eq!(work, manual.to_json()?);
    saves.insert("player-forming".into(), work);
    for _ in 0..sandbox_world::pottery::FORM_TICKS {
        manual.advance_time(WORLD_TICK);
    }
    assert_eq!(
        manual.pottery_machine(station).unwrap().operator,
        Some(PotteryOperator::Player)
    );
    player_stops.push(gated(
        "player-wheel-ready",
        &manual,
        json!({"wheel":n,"stage":"wheel_ready","operator":"player"}),
    ));
    assert!(manual.operate_pottery(station));
    player_stops.push(gated(
        "player-green",
        &manual,
        json!({"wheel":n,"stage":"idle","action":"collect"}),
    ));
    routes.insert("player-wheel-route".into(), route(seed, player_stops));
    if let Some(k) = s.kiln {
        walk(&mut manual, f, side(k[0]))?;
        let ka = at(k[0].point, s.level);
        assert!(manual.take_item(ka, Igniter));
        assert!(manual.put_item(ka, Igniter));
        let init = units(&manual, k[0], s.level, Timber);
        saves.insert("before-player-kiln".into(), manual.to_json()?);
        let mut stages = vec![gated(
            "player-at-kiln",
            &manual,
            json!({"station":"kiln","stage":"idle"}),
        )];
        assert!(manual.operate_pottery(ka));
        assert!(!manual.cancel_pottery(ka));
        stages.push(gated(
            "player-firing",
            &manual,
            json!({"station":"kiln","stage":"firing","operator":"player","action":"start"}),
        ));
        assert_eq!(units(&manual, k[0], s.level, Timber), init - 1);
        assert_eq!(units(&manual, k[0], s.level, Igniter), 1);
        manual.advance_time(WORLD_TICK * u32::from(sandbox_world::pottery::FIRE_TICKS));
        stages.push(gated(
            "player-kiln-ready",
            &manual,
            json!({"station":"kiln","stage":"kiln_ready","operator":"player"}),
        ));
        assert!(manual.operate_pottery(ka));
        stages.push(gated(
            "player-finished",
            &manual,
            json!({"station":"kiln","stage":"idle","action":"collect","inventory_mugs":1}),
        ));
        saves.insert("player-finished".into(), manual.to_json()?);
        routes.insert("player-kiln-route".into(), route(seed, stages));
        assert_eq!(
            manual.restore_json(&manual.to_json()?)?.to_json()?,
            manual.to_json()?
        );
    }
    let report = json!({"seed":seed,"building":s.building,"program":format!("{:?}",s.program),"level":s.level,"observer":at(view,s.level),"replay_ticks":24,"events":events,"player":frame(&manual,&s),"retail_pickup":receipt,"bookshelf":books});
    Ok(Visit {
        world: w,
        shop: s,
        saves,
        routes,
        report,
    })
}
