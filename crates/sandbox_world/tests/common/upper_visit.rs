//! Signed street, stair, home, shelf and resident observations on ordinary regional properties.
use super::{
    home_visit::{E, Export, at, dist, pos, walk},
    indoor_walk::{path_to, paths, paths_from},
    pottery_street::street_path,
    venue_walk::{adjacent, follow},
};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    stock::{ItemKind, ItemStack, StockContainer},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
pub use worldgen::regional::UPPER_HOME_REGION_GENERATOR_VERSION as CURRENT;
use worldgen::{
    BuildingPlan, Point, PropRole, Terrain,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::houseplants,
        seating::seating_groups,
        upper_home::{UpperProgram, UpperRoom, upper_rooms},
    },
    regional::{RegionalWorld, SiteKind},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition, plan_building},
};

fn choose(w: &RegionalWorld, b: &BuildingPlan, program: UpperProgram) -> Option<UpperRoom> {
    if b.storeys < 2 {
        return None;
    }
    let floors = plan_building(b);
    let mut rooms = Vec::new();
    for f in &floors.floors {
        rooms.extend(
            upper_rooms(w.seed(), w.version(), b, f)
                .into_iter()
                .filter(|r| r.program == program && r.level == 1),
        );
    }
    rooms.sort_by_key(|r| {
        (
            r.shelves.is_empty() && program == UpperProgram::StairLanding,
            r.entrance,
        )
    });
    rooms.into_iter().next()
}
pub fn select(
    w: &RegionalWorld,
    program: UpperProgram,
    door: Option<Point>,
) -> Result<(BuildingPlan, UpperRoom), E> {
    let door = door.or(match (w.seed(), program) {
        (42, UpperProgram::StairLanding) => Some(Point::new(52008, -213124)),
        (42, UpperProgram::ShopSitting) => Some(Point::new(62890, -212215)),
        (99173, UpperProgram::StairLanding) => Some(Point::new(63259, -209051)),
        (99173, UpperProgram::ShopSitting) => Some(Point::new(63581, -209243)),
        _ => None,
    });
    if let Some(id) = door {
        let b = w
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)
            .ok_or("no registered building at entrance")?;
        let room =
            choose(w, &b, program).ok_or("requested building has no matching upper program")?;
        return Ok((b, room));
    }
    let kinds = match program {
        UpperProgram::StairLanding => vec![SiteKind::Home],
        UpperProgram::ShopSitting | UpperProgram::ShopStudy => {
            vec![SiteKind::Shop, SiteKind::Apartment]
        }
    };
    let center = w
        .atlas()
        .settlements()
        .first()
        .ok_or("no settlements")?
        .center;
    for kind in kinds {
        if let Some(site) = w.find_site(center, kind, 600, |b| {
            choose(w, b, program)
                .filter(|r| program != UpperProgram::StairLanding || r.shelves.len() == 2)
                .map(|room| (b.clone(), room))
        }) {
            return Ok(site);
        }
    }
    Err("no registered upper site within street search".into())
}
fn frontage(w: &RegionalWorld, door: Point) -> Result<Vec<Point>, E> {
    let mut queue = VecDeque::from([door]);
    let mut prev = BTreeMap::from([(door, door)]);
    while let Some(p) = queue.pop_front() {
        if w.tile(p).terrain == Terrain::Road {
            let mut route = path_to(&prev, p);
            route.reverse();
            route.push(door);
            return Ok(route);
        }
        for a in adjacent(p) {
            let t = w.tile(a);
            if !prev.contains_key(&a)
                && dist(door, a) <= 64
                && t.terrain != Terrain::Floor
                && t.walkable()
            {
                prev.insert(a, p);
                queue.push_back(a)
            }
        }
    }
    Err("no continuous exterior access to a road within 64 squares".into())
}
fn units(s: &[ItemStack], item: ItemKind) -> u16 {
    s.iter()
        .filter(|q| q.item == item)
        .map(|q| q.quantity)
        .sum()
}
fn stock(w: &Sandbox, target: StoreyPosition) -> Result<StockContainer, E> {
    w.active_stock()
        .into_iter()
        .find(|b| b.at == target)
        .ok_or_else(|| format!("missing active stock on signed fixture {target:?}").into())
}
fn counts(b: &StockContainer) -> u16 {
    b.stacks.iter().map(|s| s.quantity).sum()
}
fn evidence(w: &Sandbox, target: StoreyPosition) -> Result<Value, E> {
    let b = stock(w, target)?;
    let copies = b
        .stacks
        .iter()
        .flat_map(|s| w.fixture_item_copies(target, s.item))
        .collect::<Vec<_>>();
    assert_eq!(copies.len(), usize::from(counts(&b)));
    Ok(
        json!({"at":target,"total":counts(&b),"stock":b.stacks,"weight_hundredths":b.contents_weight_hundredths(),"weight_capacity":b.weight_capacity(),"overlay":b.wall_shelf_overlay(),"copies":copies}),
    )
}
pub(crate) fn input(
    w: &mut Sandbox,
    target: StoreyPosition,
    item: ItemKind,
    take: bool,
    tag: &str,
    stops: &mut Vec<Value>,
) -> Result<(), E> {
    if !w.stock_within_reach().iter().any(|b| b.at == target) {
        return Err("working face out of reach".into());
    }
    let before = units(&w.inventory(), item);
    let in_bin = w.fixture_item_copies(target, item);
    let in_bag = w.carried_item_copies(item);
    let previous: BTreeSet<_> = in_bin.iter().chain(&in_bag).copied().collect();
    let worked = if take {
        w.take_item(target, item)
    } else {
        w.put_item(target, item)
    };
    if !worked {
        return Err(
            format!("inventory interaction rejected at {target:?}: {item:?}, take={take}").into(),
        );
    }
    let carried = units(&w.inventory(), item);
    assert_eq!(
        i32::from(carried) - i32::from(before),
        if take { 1 } else { -1 }
    );
    let b = stock(w, target)?;
    let now_bin = w.fixture_item_copies(target, item);
    let now_bag = w.carried_item_copies(item);
    if !previous.is_empty() {
        assert_eq!(previous, now_bin.iter().chain(&now_bag).copied().collect());
        assert_eq!(now_bin.len(), usize::from(units(&b.stacks, item)));
        assert_eq!(now_bag.len(), usize::from(carried));
        let changed: Vec<_> = if take {
            now_bag.iter().filter(|id| !in_bag.contains(id)).collect()
        } else {
            now_bin.iter().filter(|id| !in_bin.contains(id)).collect()
        };
        assert_eq!(changed.len(), 1);
    }
    stops.push(json!({"name":tag,"at":pos(w),"shop_stock":{"at":target,"item":item,"item_units":units(&b.stacks,item),"total":counts(&b),"carried":carried,"action":if take{"take"}else{"return"}}}));
    Ok(())
}
fn cold(w: &mut Sandbox) -> Result<(), E> {
    let state = w.to_json()?;
    *w = Sandbox::from_json(&state)?;
    assert_eq!(state, w.to_json()?);
    Ok(())
}
fn shelf_cycle(
    w: &mut Sandbox,
    room: &UpperRoom,
    f: &FloorPlan,
    out: &mut Export,
) -> Result<Value, E> {
    if room.shelves.is_empty() {
        return Ok(Value::Null);
    }
    let addresses: Vec<_> = room.shelves.iter().map(|s| at(s.anchor, f.level)).collect();
    let original = addresses
        .iter()
        .map(|p| stock(w, *p))
        .collect::<Result<Vec<_>, E>>()?;
    let initial_inventory = w.inventory();
    let mut received = Vec::new();
    let mut stops = Vec::new();
    let mut states = Vec::new();
    let mut resume_index = None;
    let original_copies = addresses
        .iter()
        .map(|p| evidence(w, *p))
        .collect::<Result<Vec<_>, E>>()?;
    let report = |w: &Sandbox, label: &str| -> Result<Value, E> {
        Ok(
            json!({"stage":label,"at":pos(w),"inventory":w.inventory(),"carried_copies":w.inventory().iter().flat_map(|s|w.carried_item_copies(s.item)).collect::<Vec<_>>(),"bins":addresses.iter().map(|p|evidence(w,*p)).collect::<Result<Vec<_>,E>>()?}),
        )
    };
    for (i, shelf) in room.shelves.iter().enumerate() {
        walk(w, f, shelf.approach)?;
        if i == 0 {
            out.stop(w, "shelves-stocked", &mut stops)?;
            states.push(report(w, "stocked")?)
        }
        let b = &original[i];
        assert!(b.weight_capacity().is_some() && b.wall_shelf_overlay().is_some());
        for stack in &b.stacks {
            for _ in 0..stack.quantity {
                let before = stock(w, b.at)?;
                let untouched = addresses
                    .iter()
                    .filter(|p| **p != b.at)
                    .map(|p| stock(w, *p))
                    .collect::<Result<Vec<_>, E>>()?;
                let label = format!("shelf-{}-take-{}", i + 1, counts(&before) - 1);
                input(w, b.at, stack.item, true, &label, &mut stops)?;
                assert_eq!(
                    untouched,
                    addresses
                        .iter()
                        .filter(|p| **p != b.at)
                        .map(|p| stock(w, *p))
                        .collect::<Result<Vec<_>, E>>()?
                );
                if resume_index.is_none() && counts(&before) > 1 {
                    out.save(w, "partially-empty")?;
                    cold(w)?;
                    resume_index = Some(stops.len() - 1);
                }
                received.push((i, stack.item));
                states.push(report(w, &label)?);
            }
        }
        assert_eq!(counts(&stock(w, b.at)?), 0);
        if let Some(first) = b.stacks.first() {
            assert!(!w.take_item(b.at, first.item));
        }
        out.save(w, &format!("shelf-{}-empty", i + 1))?;
    }
    out.save(w, "shelves-empty")?;
    cold(w)?;
    for (i, shelf) in room.shelves.iter().enumerate() {
        walk(w, f, shelf.approach)?;
        for &(_, item) in received.iter().filter(|(owner, _)| *owner == i) {
            let b = stock(w, addresses[i])?;
            let label = format!("shelf-{}-return-{}", i + 1, counts(&b) + 1);
            input(w, b.at, item, false, &label, &mut stops)?;
            states.push(report(w, &label)?);
        }
    }
    assert_eq!(initial_inventory, w.inventory());
    assert_eq!(
        original,
        addresses
            .iter()
            .map(|p| stock(w, *p))
            .collect::<Result<Vec<_>, E>>()?
    );
    assert_eq!(
        original_copies,
        addresses
            .iter()
            .map(|p| evidence(w, *p))
            .collect::<Result<Vec<_>, E>>()?
    );
    out.save(w, "shelves-refilled")?;
    if let Some(i) = resume_index {
        let mut continuation = stops[i..].to_vec();
        continuation[0]["name"] = json!("cold-partial");
        continuation[0]["shop_stock"]
            .as_object_mut()
            .unwrap()
            .remove("action");
        out.route(w, "cold-shelves-route", continuation);
    }
    out.route(w, "shelves-route", stops);
    Ok(
        json!({"sources":addresses,"transfers":received.len()*2,"cold_after_partial":resume_index.is_some(),"cold_empty":true,"retained_custody":true,"states":states}),
    )
}
/// Lend surplus copies into the other real wall bay until it reaches its crowded arrangement.
fn exchange_bays(
    w: &mut Sandbox,
    room: &UpperRoom,
    f: &FloorPlan,
    out: &mut Export,
) -> Result<Value, E> {
    let [north, south] = room.shelves.as_slice() else {
        return Ok(Value::Null);
    };
    let (na, sa) = (at(north.anchor, room.level), at(south.anchor, room.level));
    let n = stock(w, na)?;
    let s = stock(w, sa)?;
    let target_count = 7usize;
    let needed = target_count.saturating_sub(usize::from(counts(&n)));
    let items: Vec<_> = s
        .stacks
        .iter()
        .filter(|i| units(&n.stacks, i.item) == 0)
        .flat_map(|i| std::iter::repeat_n(i.item, usize::from(i.quantity)))
        .take(needed)
        .collect();
    if items.len() != needed || needed == 0 {
        return Ok(Value::Null);
    }
    let original = [evidence(w, na)?, evidence(w, sa)?];
    let initial_inventory = w.inventory();
    let mut stops = Vec::new();
    walk(w, f, south.approach)?;
    out.stop(w, "loan-start", &mut stops)?;
    for (i, item) in items.iter().enumerate() {
        input(
            w,
            sa,
            *item,
            true,
            &format!("loan-withdraw-{}", i + 1),
            &mut stops,
        )?;
    }
    walk(w, f, north.approach)?;
    for (i, item) in items.iter().enumerate() {
        input(
            w,
            na,
            *item,
            false,
            &format!("loan-deposit-{}", i + 1),
            &mut stops,
        )?;
    }
    let full = [evidence(w, na)?, evidence(w, sa)?];
    assert_eq!(counts(&stock(w, na)?), 7);
    assert_eq!(stock(w, na)?.wall_shelf_overlay(), Some(2));
    out.save(w, "loan-crowded")?;
    cold(w)?;
    for (i, item) in items.iter().enumerate() {
        input(
            w,
            na,
            *item,
            true,
            &format!("loan-recover-{}", i + 1),
            &mut stops,
        )?;
    }
    walk(w, f, south.approach)?;
    for (i, item) in items.iter().enumerate() {
        input(
            w,
            sa,
            *item,
            false,
            &format!("loan-return-{}", i + 1),
            &mut stops,
        )?;
    }
    assert_eq!(initial_inventory, w.inventory());
    assert_eq!(original, [evidence(w, na)?, evidence(w, sa)?]);
    out.save(w, "loan-restored")?;
    out.route(w, "loan-route", stops);
    Ok(json!({"before":original,"moved":items,"at_seven":full,"restored_ids":true}))
}
fn view(w: &Sandbox, f: &FloorPlan, room: &UpperRoom) -> Result<Point, E> {
    let reachable = paths(w, f);
    let groups = seating_groups(
        w.seed(),
        w.generation_version(),
        w.active_building_plan().ok_or("no active home")?,
        f,
    );
    let mut avoid: BTreeSet<_> = groups
        .iter()
        .flat_map(|s| s.seats.iter().map(|p| adjacent(*p)[usize::from(s.facing)]))
        .collect();
    avoid.extend(room.shelves.iter().flat_map(|s| [s.approach, s.anchor]));
    avoid.insert(room.landing.point);
    avoid.insert(room.entrance.point);
    let focus = room
        .shelves
        .first()
        .map(|s| s.anchor)
        .or_else(|| {
            groups
                .iter()
                .flat_map(|s| &s.seats)
                .find(|p| room.cells.contains(p))
                .copied()
        })
        .unwrap_or(room.entrance.point);
    // View a living-room cabinet from across its face. In a narrow landing, stand
    // off the bay axis to leave the bedroom-to-shelf crossing open.
    let camera = room
        .shelves
        .first()
        .filter(|_| room.program == UpperProgram::ShopSitting)
        .map_or(Point::new(focus.x + 2, focus.y + 2), |s| {
            Point::new(
                s.approach.x + (s.approach.x - s.anchor.x),
                s.approach.y + (s.approach.y - s.anchor.y),
            )
        });
    room.cells
        .iter()
        .filter(|p| reachable.contains_key(p) && !avoid.contains(p))
        .min_by_key(|p| (dist(**p, camera), **p))
        .copied()
        .ok_or_else(|| "no visitor observation point in upper room".into())
}
fn domestic_stock(
    w: &mut Sandbox,
    room: &UpperRoom,
    f: &FloorPlan,
    out: &mut Export,
) -> Result<Value, E> {
    let path = paths(w, f);
    let mut fixtures: Vec<_> = w
        .active_stock()
        .into_iter()
        .filter(|b| room.cells.contains(&b.at.point) && !b.stacks.is_empty())
        .collect();
    fixtures.sort_by_key(|b| (b.role != PropRole::Shelf, b.at));
    for b in fixtures {
        let Some(side) = adjacent(b.at.point)
            .into_iter()
            .filter(|p| path.contains_key(p) && f.edge_between(*p, b.at.point).is_none())
            .min_by_key(|p| dist(*p, w.player()))
        else {
            continue;
        };
        walk(w, f, side)?;
        if !w.stock_within_reach().iter().any(|q| q.at == b.at) {
            continue;
        }
        let mut stops = Vec::new();
        out.stop(w, "home-fixture", &mut stops)?;
        let start = w.to_json()?;
        let item = b.stacks[0].item;
        input(w, b.at, item, true, "home-borrowed", &mut stops)?;
        out.save(w, "home-borrowed")?;
        cold(w)?;
        input(w, b.at, item, false, "home-restored", &mut stops)?;
        out.save(w, "home-restored")?;
        assert_eq!(start, w.to_json()?);
        out.route(w, "home-stock-route", stops);
        return Ok(
            json!({"fixture":b.at,"role":format!("{:?}",b.role),"item":item,"stock":b.stacks,"cold_exact":true}),
        );
    }
    Ok(Value::Null)
}
fn observe(w: &mut Sandbox, f: &FloorPlan, room: &UpperRoom, out: &mut Export) -> Result<Value, E> {
    let mut positions = BTreeMap::<u64, BTreeSet<StoreyPosition>>::new();
    let mut sit = None;
    let mut browse = None;
    let mut branch: Option<(Sandbox, u8)> = None;
    let mut route_names = Vec::new();
    let mut traces = Vec::new();
    let mut previous = BTreeMap::new();
    let mut door_during = false;
    let mut first = Vec::new();
    let mut last = Vec::new();
    for i in 0..72 {
        w.advance_time(WORLD_TICK);
        let people = w.inhabitants();
        if let Some((cold, left)) = branch.as_mut() {
            cold.advance_time(WORLD_TICK);
            assert_eq!(w.to_json()?, cold.to_json()?);
            *left -= 1;
            if *left == 0 {
                branch = None
            }
        }
        if i == 0 {
            first = people.clone()
        }
        for r in &people {
            if r.at.level != f.level {
                continue;
            }
            positions.entry(r.id).or_default().insert(r.at);
            if previous.insert(r.id, (r.at, r.activity)) != Some((r.at, r.activity)) {
                traces.push(json!({"tick":w.inhabitant_tick(),"id":r.id,"at":r.at,"activity":r.activity,"facing":r.facing}));
            }
            if browse.is_none()
                && r.activity == sandbox_world::inhabitants::Activity::Browsing
                && let Some(s) = room.shelves.iter().find(|s| s.approach == r.at.point)
            {
                assert_eq!(r.facing, (s.facing + 2) % 4);
                let target = at(s.anchor, f.level);
                let bin = stock(w, target)?;
                let sample = bin.stacks.first().ok_or("resident browsing an empty bay")?;
                let cold = Sandbox::from_json(&w.to_json()?)?;
                assert_eq!(cold.inhabitants().iter().find(|p| p.id == r.id), Some(r));
                branch = Some((cold, 24));
                out.save(w, "browsing")?;
                for (label, present) in [
                    ("away-from-shelf", false),
                    ("at-the-shelf", true),
                    ("moved-on", false),
                ] {
                    route_names.push(json!({"name":label,"at":pos(w),"shop_stock":{"at":target,"item":sample.item,"item_units":sample.quantity,"total":counts(&bin),"carried":units(&w.inventory(),sample.item),"browser":present}}))
                }
                browse = Some(
                    json!({"shelf":target,"stock":bin.stacks,"tick":w.inhabitant_tick(),"resident":r,"cold_exact":true}),
                );
            }
            if room.cells.contains(&r.at.point) {
                door_during = true
            }
            if sit.is_none() && r.seated_at == Some(r.at) && room.cells.contains(&r.at.point) {
                sit = Some(json!({"resident":r,"tick":w.inhabitant_tick()}));
                out.save(w, "occupied-seat")?;
            }
        }
        last = people;
    }
    while let Some((cold, left)) = branch.as_mut() {
        w.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, cold.to_json()?);
        *left -= 1;
        if *left == 0 {
            branch = None
        }
    }
    if !route_names.is_empty() {
        out.route(w, "browser-route", route_names)
    }
    let saved = w.to_json()?;
    let mut restored = Sandbox::from_json(&saved)?;
    assert_eq!(restored.to_json()?, saved);
    for _ in 0..24 {
        w.advance_time(WORLD_TICK);
        restored.advance_time(WORLD_TICK);
        assert_eq!(restored.to_json()?, w.to_json()?)
    }
    Ok(
        json!({"first":first,"last":last,"visited":positions,"at_least_one_in_room":door_during,"seated":sit,"browsing":browse,"trace":traces,"cold_ticks":24}),
    )
}
#[path = "upper_windows.rs"]
mod upper_windows;

enum Visit {
    Furnishings,
    Windows,
    Arrival,
    Archived(Point),
}

pub fn visit(region: RegionalWorld, plan: BuildingPlan, room: UpperRoom) -> Result<Export, E> {
    visit_at(region, plan, room, Visit::Furnishings)
}

/// A real street-to-dwelling walk used as the starting state for room activities.
#[allow(dead_code)]
pub fn arrive(region: RegionalWorld, plan: BuildingPlan, room: UpperRoom) -> Result<Export, E> {
    visit_at(region, plan, room, Visit::Arrival)
}

pub fn visit_windows(
    region: RegionalWorld,
    plan: BuildingPlan,
    room: UpperRoom,
) -> Result<Export, E> {
    visit_at(region, plan, room, Visit::Windows)
}
/// Visit the archived signed address using the current normal-camera position.
pub fn archived(seed: u64, room: UpperRoom, observer: Point) -> Result<Export, E> {
    let w = RegionalWorld::with_version(seed, super::home_visit::CURRENT).ok_or("no archive")?;
    let b = w
        .buildings_in_chunk(room.building.chunk())
        .into_iter()
        .find(|p| p.id == room.building)
        .ok_or("no historical property at same address")?;
    visit_at(w, b, room, Visit::Archived(observer))
}
fn visit_at(
    region: RegionalWorld,
    plan: BuildingPlan,
    room: UpperRoom,
    visit: Visit,
) -> Result<Export, E> {
    let outside = frontage(&region, plan.door)?;
    let street = outside[0];
    let mut w = Sandbox::from_region_at(region, street).ok_or("no public starting tile")?;
    let mut out = Export::default();
    let mut stops = Vec::new();
    out.stop(&w, "street", &mut stops)?;
    follow(&mut w, &outside[1..]);
    assert_eq!(w.active_building_plan().ok_or("ground entry")?.id, plan.id);
    out.stop(&w, "ground-entry", &mut stops)?;
    let floors = plan_building(&plan);
    let ground = floors.floor(0).ok_or("grade")?;
    let flight = *floors
        .stairs
        .iter()
        .find(|s| {
            s.lower.level == 0 && (s.upper == room.landing || room.level > 1 && s.upper.level == 1)
        })
        .ok_or("no linked residential staircase")?;
    let mut private_door = plan.door;
    let mut exterior_stair = None;
    if !paths(&w, ground).contains_key(&flight.lower.point)
        && let Some(access) = w.shop_access_at(plan.id)
        && access.resident_entrance == flight.lower.point
        && let Some((&pavement, remainder)) = access.resident_approach.split_first()
    {
        let mut route = vec![plan.door];
        route.extend(street_path(&w, pavement).ok_or("no pavement path to the exterior stair")?);
        follow(&mut w, &route[1..]);
        out.stop(&w, "residential-sidewalk", &mut stops)?;
        route.extend_from_slice(remainder);
        route.push(access.resident_entrance);
        follow(&mut w, remainder);
        follow(&mut w, &[access.resident_entrance]);
        private_door = access.resident_entrance;
        exterior_stair = Some(route);
        out.stop(&w, "residential-entry", &mut stops)?;
    } else if !paths(&w, ground).contains_key(&flight.lower.point) {
        let possible = ground
            .cells
            .iter()
            .filter(|c| {
                c.kind == FloorCellKind::Door
                    && c.point != plan.door
                    && paths_from(&w, ground, c.point).contains_key(&flight.lower.point)
            })
            .filter_map(|c| street_path(&w, c.point).map(|r| (r.len(), c.point, r)))
            .min();
        let (_, door, path) = possible.ok_or("no ordinary exterior approach to the upper stair")?;
        follow(&mut w, &path);
        private_door = door;
        out.stop(&w, "residential-entry", &mut stops)?;
    }
    walk(&mut w, ground, flight.lower.point)?;
    out.stop(&w, "stair-foot", &mut stops)?;
    if !w.use_stairs(true) || pos(&w) != flight.upper {
        return Err("same-site normal ascent rejected".into());
    }
    out.stop(&w, "upper-landing", &mut stops)?;
    for level in 1..room.level {
        let next = floors
            .stairs
            .iter()
            .find(|s| s.lower.level == level && s.upper == room.landing)
            .ok_or("no connecting residential flight")?;
        walk(
            &mut w,
            floors.floor(level).ok_or("intermediate floor")?,
            next.lower.point,
        )?;
        out.stop(&w, &format!("stair-foot-{level}"), &mut stops)?;
        if !w.use_stairs(true) || pos(&w) != next.upper {
            return Err("upper flight did not reach its registered landing".into());
        }
        out.stop(&w, &format!("landing-{}", next.upper.level), &mut stops)?;
    }
    let f = floors.floor(room.level).ok_or("upper room")?;
    let visitor = match visit {
        Visit::Archived(p) => p,
        _ => view(&w, f, &room)?,
    };
    walk(&mut w, f, visitor)?;
    out.stop(&w, "upstairs-room", &mut stops)?;
    if matches!(visit, Visit::Arrival) {
        out.route(&w, "street-route", stops);
        return Ok(out);
    }
    if matches!(visit, Visit::Windows) {
        return upper_windows::record(w, &plan, f, &room, out, stops);
    }
    if matches!(visit, Visit::Archived(_)) {
        assert!(upper_rooms(w.seed(), w.generation_version(), &plan, f).is_empty());
        assert!(
            w.active_stock()
                .iter()
                .all(|b| b.wall_shelf_overlay().is_none())
        );
        out.route(&w, "street-route", stops);
        out.report = json!({"seed":w.seed(),"generator":w.generation_version(),"property":plan.id,"grade_entrance":plan.door,"stair":room.landing,"ordinary_observer":pos(&w),"room_kind":format!("{:?}",f.cell(visitor)),"registered_upper_rooms":0,"registered_wall_shelves":0,"cold_exact":w.to_json()?==Sandbox::from_json(&w.to_json()?)?.to_json()?});
        return Ok(out);
    }
    let mut shelf_positions = Vec::new();
    for (i, s) in room.shelves.iter().enumerate() {
        walk(&mut w, f, s.approach)?;
        out.stop(&w, &format!("shelf-{}", i + 1), &mut stops)?;
        let stand = pos(&w);
        walk(&mut w, f, s.anchor)?;
        assert!(w.stock_within_reach().iter().any(|b| b.at == pos(&w)));
        out.stop(&w, &format!("beneath-shelf-{}", i + 1), &mut stops)?;
        shelf_positions.push(json!({"at":pos(&w),"wall":s.wall,"facing":s.facing,"stand":stand,"anchor_traversable":true}));
    }
    let stock = shelf_cycle(&mut w, &room, f, &mut out)?;
    let loan = exchange_bays(&mut w, &room, f, &mut out)?;
    let household = if room.program == UpperProgram::ShopSitting {
        domestic_stock(&mut w, &room, f, &mut out)?
    } else {
        Value::Null
    };
    walk(&mut w, f, visitor)?;
    out.save(&w, "before-residents")?;
    let empty_control = if let Some(saved) = out.saves.get("shelves-empty") {
        let mut empty = w.restore_json(saved)?;
        walk(&mut empty, f, visitor)?;
        out.save(&empty, "empty-control")?;
        let mut observed = 0;
        for _ in 0..72 {
            empty.advance_time(WORLD_TICK);
            let people = empty.inhabitants();
            observed = observed.max(people.len());
            assert!(people.iter().all(|p| p.activity
                != sandbox_world::inhabitants::Activity::Browsing
                || p.at.level != room.level
                || !room.shelves.iter().any(|s| s.approach == p.at.point)));
        }
        Some(json!({"ticks":72,"residents":observed,"browsers":0}))
    } else {
        None
    };
    let resident = observe(&mut w, f, &room, &mut out)?;
    let furniture = seating_groups(w.seed(), w.generation_version(), &plan, f);
    let marks = room_dressings(w.seed(), w.generation_version(), &plan, f);
    let clearance = paths(&w, f).contains_key(&room.landing.point);
    walk(&mut w, f, room.landing.point)?;
    out.stop(&w, "return-landing", &mut stops)?;
    if !w.use_stairs(false) || pos(&w) != flight.lower {
        return Err("cannot descend the original flight".into());
    }
    out.stop(&w, "return-foot", &mut stops)?;
    walk(&mut w, ground, private_door)?;
    out.stop(&w, "grade-exit", &mut stops)?;
    if private_door != plan.door {
        let back = match exterior_stair {
            Some(route) => route[..route.len() - 1].iter().copied().rev().collect(),
            None => street_path(&w, plan.door).ok_or("cannot return to shop frontage")?,
        };
        follow(&mut w, &back);
        out.stop(&w, "shop-frontage", &mut stops)?;
    }
    let back: Vec<_> = outside[..outside.len() - 1].iter().copied().rev().collect();
    follow(&mut w, &back);
    out.stop(&w, "street-return", &mut stops)?;
    out.route(&w, "street-route", stops);
    out.report = json!({"seed":w.seed(),"generator":w.generation_version(),"program":format!("{:?}",room.program),"property":plan.id,"street":street,"grade_entry":plan.door,"residential_door":private_door,"archived_generator":super::home_visit::CURRENT,"unit":room.entrance,"lower":flight.lower,"landing":room.landing,"level":room.level,"cells":room.cells,"area":room.cells.len(),"visitor":at(visitor,room.level),"shelves":shelf_positions,"stock":stock,"loan":loan,"domestic_stock":household,"inhabitants":resident,"empty_control":empty_control,"unblocked_stair":clearance,"ground_rooms":ground.cells.iter().filter_map(|c|if let FloorCellKind::Room(k)=c.kind{Some(format!("{k:?}"))}else{None}).collect::<BTreeSet<_>>(),"seats":furniture.iter().filter(|s|room.cells.contains(&s.seats[0])).map(|s|json!({"at":s.seats,"facing":s.facing,"form":format!("{:?}",s.form)})).collect::<Vec<_>>(),"paintings":marks.iter().filter(|m|room.cells.contains(&m.anchor)&&m.kind==DressingKind::Painting).map(|m|m.anchor).collect::<Vec<_>>(),"greenery":houseplants(w.seed(),w.generation_version(),&plan,f).iter().filter(|p|room.cells.contains(&p.anchor)).map(|p|json!({"at":p.anchor,"species":format!("{:?}",p.species)})).collect::<Vec<_>>()});
    Ok(out)
}
