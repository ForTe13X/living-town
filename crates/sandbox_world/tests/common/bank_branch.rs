use super::{
    indoor_walk::{path_to, paths},
    venue_walk::{adjacent, follow},
};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    bank::{BankCustomer, BankPhase, slip_counter},
    stock::ItemKind,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
};
use worldgen::{
    Point, PropSlot, RoomKind,
    regional::{BANK_BRANCH_REGION_GENERATOR_VERSION, BankBranch, BankProgram, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

type E = Box<dyn Error>;
fn at(point: Point, z: i8) -> StoreyPosition {
    StoreyPosition { point, level: z }
}
fn front(s: PropSlot) -> Point {
    adjacent(s.point)[s.facing as usize]
}
fn dist(p: Point, q: Point) -> u32 {
    p.x.abs_diff(q.x) + p.y.abs_diff(q.y)
}
pub fn stock(w: &Sandbox, point: Point, item: ItemKind) -> u16 {
    w.active_stock()
        .iter()
        .find(|s| s.at.point == point)
        .unwrap()
        .stacks
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}
pub fn pocket(w: &Sandbox, item: ItemKind) -> u16 {
    w.inventory()
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}
pub fn walk(w: &mut Sandbox, f: &FloorPlan, p: Point) -> Result<(), E> {
    for _ in 0..50 {
        let m = paths(w, f);
        if m.contains_key(&p) {
            follow(w, &path_to(&m, p));
            return Ok(());
        }
        w.advance_time(WORLD_TICK);
    }
    Err(format!("no bank passage {:?} to {p:?}", w.player()).into())
}
fn reachable(
    f: &FloorPlan,
    branch: &BankBranch,
    from: Point,
    goal: Point,
    obstacle: Point,
) -> bool {
    let blocked: BTreeSet<_> = f.props.iter().map(|s| s.point).chain([obstacle]).collect();
    let mut seen = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        if p == goal {
            return true;
        }
        for q in adjacent(p) {
            if !blocked.contains(&q)
                && f.cell(q).is_some_and(FloorCellKind::walkable)
                && f.edge_between(p, q).is_none()
                && !branch.queue_blocks(p, q)
                && seen.insert(q)
            {
                queue.push_back(q);
            }
        }
    }
    false
}
fn viewing(w: &Sandbox, b: &BankBranch, f: &FloorPlan) -> Option<Point> {
    let m = paths(w, f);
    let forms = front(slip_counter(b));
    let chair = b
        .waiting_sofa
        .as_ref()
        .and_then(|s| s.seats.first().map(|p| adjacent(*p)[s.facing as usize]))
        .or_else(|| b.waiting.first().map(|s| front(*s)))?;
    m.keys()
        .copied()
        .filter(|&p| {
            f.cell(p) == Some(FloorCellKind::Room(RoomKind::Service))
                && ![b.customer, b.clerk, forms, chair].contains(&p)
        })
        .filter(|&p| reachable(f, b, chair, forms, p) && reachable(f, b, forms, b.customer, p))
        .min_by_key(|&p| (dist(p, b.customer).abs_diff(2), dist(p, chair), p))
}
pub struct Visit {
    pub world: Sandbox,
    pub branch: BankBranch,
    pub saves: BTreeMap<String, String>,
    pub routes: BTreeMap<String, Value>,
    pub report: Value,
}
fn stop(
    name: &str,
    w: &Sandbox,
    saves: &mut BTreeMap<String, String>,
    stops: &mut Vec<Value>,
) -> Result<(), E> {
    saves.insert(name.into(), w.to_json()?);
    stops.push(json!({"name":name,"at":at(w.player(),w.player_level())}));
    Ok(())
}
fn service_stop(
    name: &str,
    pos: StoreyPosition,
    phase: BankPhase,
    customer: &str,
    n: u32,
    action: Option<&str>,
) -> Value {
    let mut state = json!({"phase":phase,"customer":customer,"completed":n});
    if let Some(action) = action {
        state["action"] = json!(action);
    }
    json!({"name":name,"at":pos,"bank_service":state})
}
fn ledger(w: &Sandbox, b: &BankBranch) -> Value {
    let clerk = w.bank_service().unwrap().teller;
    let people = w.inhabitants();
    json!({"tick":w.inhabitant_tick(),"service":w.bank_service(),"teller":people.iter().find(|p|p.id==clerk),
      "customer":people.iter().find(|p|p.bank_counter.is_some()&&p.id!=clerk),
      "drawer_rolls":stock(w,b.teller.point,ItemKind::CoinRoll),"drawer_slips":stock(w,b.teller.point,ItemKind::DepositSlip),
      "forms":stock(w,slip_counter(b).point,ItemKind::DepositSlip),"pocket":w.inventory()})
}
pub fn visit(seed: u64, program: Option<BankProgram>, address: Option<Point>) -> Result<Visit, E> {
    let version = BANK_BRANCH_REGION_GENERATOR_VERSION;
    let r = RegionalWorld::with_version(seed, version).ok_or("v62 region")?;
    let b = r
        .bank_branches()
        .find(|b| program.is_none_or(|p| b.program == p) && address.is_none_or(|p| p == b.building))
        .cloned()
        .ok_or("no eligible bank with a connected paved path to a road")?;
    let approach = b.street_to_door.clone();
    let building = r
        .public_venues()
        .find(|p| p.id == b.building)
        .unwrap()
        .clone();
    let f = building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(b.level)
        .unwrap();
    let mut saves = BTreeMap::new();
    let mut routes = BTreeMap::new();
    let mut stops = vec![];
    let mut w = Sandbox::from_region_at(r, approach[0]).ok_or("bank street")?;
    stop("street", &w, &mut saves, &mut stops)?;
    follow(&mut w, &approach[1..]);
    stop("entrance", &w, &mut saves, &mut stops)?;
    if let Some(s) = b.waiting.first() {
        let seat = front(*s);
        let map = paths(&w, f);
        let view = adjacent(seat)
            .into_iter()
            .filter(|p| map.contains_key(p) && *p != b.customer && *p != b.clerk)
            .min_by_key(|p| (dist(*p, b.entrance), *p))
            .ok_or("open public side of waiting chair")?;
        walk(&mut w, f, view)?;
        stop("waiting", &w, &mut saves, &mut stops)?;
    }
    if let Some(rail) = b.queue_rails.get(4) {
        let face = front(*rail);
        walk(&mut w, f, rail.point)?;
        assert!(!w.step(face.x - rail.point.x, face.y - rail.point.y));
        walk(&mut w, f, face)?;
        assert!(!w.step(rail.point.x - face.x, rail.point.y - face.y));
        stop("queue-aisle", &w, &mut saves, &mut stops)?;
    }
    if let Some(g) = &b.waiting_sofa {
        let cushion = g.seats[1];
        walk(&mut w, f, adjacent(cushion)[g.facing as usize])?;
        assert!(!w.is_walkable(cushion));
        stop("waiting-sofa", &w, &mut saves, &mut stops)?;
        walk(&mut w, f, front(b.public_counter[5]))?;
        stop("writing-island", &w, &mut saves, &mut stops)?;
    }
    let form = slip_counter(&b);
    let sign = |p| at(p, b.level);
    walk(&mut w, f, front(form))?;
    stop("forms", &w, &mut saves, &mut stops)?;
    walk(&mut w, f, b.customer)?;
    stop("teller", &w, &mut saves, &mut stops)?;
    if let Some(s) = b.terminal {
        walk(&mut w, f, front(s))?;
        stop("terminal", &w, &mut saves, &mut stops)?;
    }
    let mut book = Value::Null;
    if let Some(o) = &b.office {
        walk(&mut w, f, front(o.visitor_table[0]))?;
        stop("visitor-table", &w, &mut saves, &mut stops)?;
        assert_eq!(stock(&w, o.visitor_table[0].point, ItemKind::Notebook), 1);
        assert_eq!(stock(&w, o.visitor_table[0].point, ItemKind::Pencil), 1);
        walk(&mut w, f, o.door)?;
        stop("office-door", &w, &mut saves, &mut stops)?;
        walk(&mut w, f, front(o.desk[1]))?;
        stop("writing-desk", &w, &mut saves, &mut stops)?;
        walk(&mut w, f, front(o.secondary_desk[0]))?;
        stop("second-desk", &w, &mut saves, &mut stops)?;
        let records = o.records[0];
        walk(&mut w, f, front(records))?;
        assert_eq!(stock(&w, records.point, ItemKind::Notebook), 2);
        assert!(w.take_item(sign(records.point), ItemKind::Notebook));
        let borrowed = w.to_json()?;
        w = w.restore_json(&borrowed)?;
        assert_eq!(w.to_json()?, borrowed);
        assert_eq!(stock(&w, records.point, ItemKind::Notebook), 1);
        assert!(w.put_item(sign(records.point), ItemKind::Notebook));
        assert_eq!(stock(&w, records.point, ItemKind::Notebook), 2);
        stop("record-shelf", &w, &mut saves, &mut stops)?;
        walk(&mut w, f, front(o.shelf))?;
        stop("bookcase", &w, &mut saves, &mut stops)?;
        let n = stock(&w, o.shelf.point, ItemKind::ReferenceBook);
        assert!(n > 0);
        for _ in 0..n {
            assert!(w.take_item(sign(o.shelf.point), ItemKind::ReferenceBook));
        }
        let empty = w.to_json()?;
        w = w.restore_json(&empty)?;
        assert_eq!(w.to_json()?, empty);
        assert_eq!(stock(&w, o.shelf.point, ItemKind::ReferenceBook), 0);
        assert_eq!(pocket(&w, ItemKind::ReferenceBook), n);
        saves.insert("bookcase-empty".into(), empty);
        for _ in 0..n {
            assert!(w.put_item(sign(o.shelf.point), ItemKind::ReferenceBook));
        }
        let restored = w.to_json()?;
        w = w.restore_json(&restored)?;
        assert_eq!(w.to_json()?, restored);
        assert_eq!(stock(&w, o.shelf.point, ItemKind::ReferenceBook), n);
        assert_eq!(pocket(&w, ItemKind::ReferenceBook), 0);
        saves.insert("bookcase-returned".into(), restored);
        book = json!({"at":sign(o.shelf.point),"fixture_before":n,"fixture_borrowed":0,"pocket_borrowed":n,"fixture_returned":n,"pocket_after_return":0});
    }
    let view = viewing(&w, &b, f).ok_or("nonblocking public visitor square")?;
    walk(&mut w, f, view)?;
    stop("service-view", &w, &mut saves, &mut stops)?;
    w.advance_time(WORLD_TICK);
    saves.insert("before-npc".into(), w.to_json()?);
    let mut transitions = vec![ledger(&w, &b)];
    let mut npc_route = vec![service_stop(
        "customer-waiting",
        sign(view),
        BankPhase::Idle,
        "none",
        0,
        None,
    )];
    let mut last = BankPhase::Idle;
    for _ in 0..160 {
        w.advance_time(WORLD_TICK);
        let s = w.bank_service().ok_or("scheduled teller")?;
        if s.phase != last {
            let name = match s.phase {
                BankPhase::Requested => "customer-request",
                BankPhase::Ready => "counted-roll",
                BankPhase::Idle => "customer-served",
            };
            let people = w.inhabitants();
            let teller = people.iter().find(|p| p.id == s.teller).unwrap();
            let client = people
                .iter()
                .find(|p| p.bank_counter == Some(s.counter) && p.id != s.teller)
                .unwrap();
            assert_eq!(teller.at, s.staff);
            assert_eq!(client.at, s.customer_side);
            if s.phase == BankPhase::Requested {
                assert_eq!(s.customer, Some(BankCustomer::Resident(client.id)));
                assert_eq!(client.carrying, Some(ItemKind::DepositSlip));
            }
            if s.phase == BankPhase::Ready {
                assert_eq!(teller.carrying, Some(ItemKind::CoinRoll));
                assert!(client.carrying.is_none());
            }
            if s.phase == BankPhase::Ready {
                assert_eq!(stock(&w, b.teller.point, ItemKind::CoinRoll), 3);
            }
            npc_route.push(service_stop(
                name,
                sign(view),
                s.phase,
                if s.customer.is_some() {
                    "resident"
                } else {
                    "none"
                },
                s.completed,
                None,
            ));
            transitions.push(ledger(&w, &b));
            saves.insert(name.into(), w.to_json()?);
            last = s.phase;
        }
        if s.completed == 1
            && w.inhabitants().iter().any(|p| {
                p.bank_counter.is_some()
                    && p.seated_at.is_some()
                    && p.carrying == Some(ItemKind::CoinRoll)
            })
        {
            break;
        }
    }
    let mut status = w.bank_service().ok_or("staffed drawer")?;
    if status.completed != 1 || npc_route.len() != 4 {
        return Err(format!(
            "NPC transaction incomplete: {} (people {:?})",
            ledger(&w, &b),
            w.inhabitants()
        )
        .into());
    }
    assert_eq!(stock(&w, b.teller.point, ItemKind::DepositSlip), 1);
    assert_eq!(stock(&w, form.point, ItemKind::DepositSlip), 5);
    assert!(!w.request_bank_service());
    walk(&mut w, f, front(form))?;
    assert!(w.take_item(sign(form.point), ItemKind::DepositSlip));
    assert!(!w.request_bank_service());
    walk(&mut w, f, b.customer)?;
    saves.insert("before-service".into(), w.to_json()?);
    let mut player_route = vec![service_stop(
        "player-approach",
        sign(b.customer),
        BankPhase::Idle,
        "none",
        1,
        None,
    )];
    assert!(w.request_bank_service());
    assert!(!w.request_bank_service());
    assert!(!w.collect_bank_service());
    let req = w.to_json()?;
    let mut replay = w.restore_json(&req)?;
    assert_eq!(req, replay.to_json()?);
    saves.insert("player-requested".into(), req);
    transitions.push(ledger(&w, &b));
    player_route.push(service_stop(
        "player-request",
        sign(b.customer),
        BankPhase::Requested,
        "player",
        1,
        Some("request"),
    ));
    for _ in 0..12 {
        w.advance_time(WORLD_TICK);
        replay.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, replay.to_json()?);
        status = w.bank_service().unwrap();
        if status.phase == BankPhase::Ready {
            break;
        }
    }
    assert_eq!(status.phase, BankPhase::Ready);
    assert_eq!(status.customer, Some(BankCustomer::Player));
    assert_eq!(stock(&w, b.teller.point, ItemKind::CoinRoll), 2);
    assert_eq!(stock(&w, b.teller.point, ItemKind::DepositSlip), 2);
    assert!(w.inventory().is_empty());
    transitions.push(ledger(&w, &b));
    let packed = w.to_json()?;
    replay = w.restore_json(&packed)?;
    assert_eq!(packed, replay.to_json()?);
    saves.insert("player-ready".into(), packed);
    player_route.push(service_stop(
        "player-ready",
        sign(b.customer),
        BankPhase::Ready,
        "player",
        1,
        None,
    ));
    assert!(w.collect_bank_service() && replay.collect_bank_service());
    assert!(!w.collect_bank_service());
    assert_eq!(pocket(&w, ItemKind::CoinRoll), 1);
    assert_eq!(w.bank_service().unwrap().completed, 2);
    saves.insert("player-collected".into(), w.to_json()?);
    transitions.push(ledger(&w, &b));
    player_route.push(service_stop(
        "player-collected",
        sign(b.customer),
        BankPhase::Idle,
        "none",
        2,
        Some("collect"),
    ));
    for _ in 0..24 {
        w.advance_time(WORLD_TICK);
        replay.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, replay.to_json()?);
    }
    for (k, s) in [
        ("route", stops),
        ("npc-route", npc_route),
        ("service-route", player_route),
    ] {
        routes.insert(k.into(), json!({"seed":seed,"generator":version,"stops":s}));
    }
    let report = json!({"seed":seed,"building":b.building,"program":format!("{:?}",b.program),"street_path":approach,"teller":sign(b.teller.point),"customer_side":sign(b.customer),"staff_side":sign(b.clerk),"slip_counter":sign(form.point),"observer":sign(view),"office_bookcase":book,"cold_ticks_after_collection":24,"events":transitions});
    Ok(Visit {
        world: w,
        branch: b,
        saves,
        routes,
        report,
    })
}
