//! Walk from a public curb to signed residential kitchen modules and exchange finite stock.
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use indoor_walk::{path_to, paths};
use sandbox_world::{
    ActionResult, Sandbox, WORLD_TICK,
    stock::{ItemKind, ItemStack, StockContainer},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    fs,
    path::PathBuf,
};
use venue_walk::adjacent;
use worldgen::{
    BuildingPlan, Feature, Point, RoomKind, Terrain,
    furnishing::kitchen::{KitchenModule, KitchenRun, KitchenRunKind},
    regional::{KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{BuildingStoreys, DwellingPlan, FloorCellKind, StoreyPosition, plan_building},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const WORKING_VIEW: [u8; 4] = [1, 0, 0, 2];

fn signed(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn position(world: &Sandbox) -> StoreyPosition {
    signed(world.player(), world.player_level())
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

struct Frontage {
    curb: Point,
    road: Point,
    exterior: Vec<Point>,
    crossing: [StoreyPosition; 3],
}

fn frontage(region: &RegionalWorld, building: &BuildingPlan) -> Result<Frontage> {
    let door = building.door;
    if region.tile(door).feature != Some(Feature::Door)
        || region.building_id_at(door) != Some(building.id)
    {
        return Err("property has no registered grade entrance".into());
    }
    let outside = |at: Point| {
        let tile = region.tile(at);
        at.in_bounds()
            && tile.walkable()
            && !matches!(
                tile.terrain,
                Terrain::Road | Terrain::Bridge | Terrain::Floor
            )
            && region.building_id_at(at).is_none()
            && !region.parking_pavement_at(at)
    };
    let mut candidates = Vec::new();
    for approach in adjacent(door).into_iter().filter(|&p| outside(p)) {
        let inside = Point::new(2 * door.x - approach.x, 2 * door.y - approach.y);
        if region.building_id_at(inside) != Some(building.id) || !region.tile(inside).walkable() {
            continue;
        }
        let mut previous = BTreeMap::from([(approach, approach)]);
        let mut queue = VecDeque::from([approach]);
        while let Some(cur) = queue.pop_front() {
            if region.tile(cur).terrain == Terrain::Pavement
                && let Some(road) = adjacent(cur)
                    .into_iter()
                    .find(|&p| region.tile(p).terrain == Terrain::Road)
            {
                let mut exterior = path_to(&previous, cur);
                let length = exterior.len();
                if exterior.pop().is_some() {
                    exterior.reverse();
                    exterior.push(approach);
                }
                let crossing = [approach, door, inside].map(|p| signed(p, 0));
                candidates.push((
                    (length, approach, cur, road),
                    Frontage {
                        curb: cur,
                        road,
                        exterior,
                        crossing,
                    },
                ));
                break;
            }
            for next in adjacent(cur) {
                if distance(approach, next) <= 40
                    && !previous.contains_key(&next)
                    && outside(next)
                    && region
                        .tile(cur)
                        .elevation
                        .abs_diff(region.tile(next).elevation)
                        <= 1
                {
                    previous.insert(next, cur);
                    queue.push_back(next);
                }
            }
        }
    }
    candidates
        .into_iter()
        .min_by_key(|(priority, _)| *priority)
        .map(|(_, frontage)| frontage)
        .ok_or_else(|| format!("no paved public curb leading to {door:?}").into())
}

fn step(world: &mut Sandbox, next: Point) -> bool {
    let from = world.player();
    (world.can_step_between(from, next) || world.interact(next) == ActionResult::DoorOpened)
        && world.step(next.x - from.x, next.y - from.y)
}

fn walk(world: &mut Sandbox, storeys: &BuildingStoreys, goal: Point) -> Result<()> {
    let floor = storeys
        .floor(world.player_level())
        .ok_or("walking floor is unavailable")?;
    for _ in 0..40 {
        let route = paths(world, floor);
        if route.contains_key(&goal)
            && path_to(&route, goal)
                .into_iter()
                .all(|next| step(world, next))
        {
            return Ok(());
        }
        world.advance_time(WORLD_TICK);
    }
    Err(format!(
        "no ordinary indoor walk from {:?} to {goal:?}",
        position(world)
    )
    .into())
}

fn enter(world: &mut Sandbox, front: &Frontage, stops: &mut Vec<Value>) -> Result<()> {
    for &next in &front.exterior {
        if !(0..40).any(|_| {
            if world.can_step_between(world.player(), next)
                && world.step(next.x - world.player().x, next.y - world.player().y)
            {
                return true;
            }
            world.advance_time(WORLD_TICK);
            false
        }) {
            return Err(format!("blocked on public approach at {next:?}").into());
        }
    }
    for (index, label) in ["grade-approach", "grade-threshold", "grade-inside"]
        .into_iter()
        .enumerate()
    {
        let next = front.crossing[index];
        if index != 0
            && !(0..40).any(|_| {
                if step(world, next.point) {
                    return true;
                }
                world.advance_time(WORLD_TICK);
                false
            })
        {
            return Err(format!("could not cross active grade entrance toward {next:?}").into());
        }
        if position(world) != next {
            return Err(format!("missing signed position at {label}").into());
        }
        stops.push(json!({"name":label,"at":next}));
    }
    Ok(())
}

fn ascend(
    world: &mut Sandbox,
    plan: &BuildingStoreys,
    level: i8,
    stops: &mut Vec<Value>,
) -> Result<Vec<[StoreyPosition; 2]>> {
    let mut flights = Vec::new();
    for to in 1..=level {
        let flight = plan
            .stairs
            .iter()
            .find(|s| s.lower.level == to - 1 && s.upper.level == to)
            .ok_or("missing signed flight to the private kitchen")?;
        walk(world, plan, flight.lower.point)?;
        stops.push(json!({"name":format!("stairs-{to}-foot"),"at":flight.lower}));
        if !(0..40).any(|_| {
            if world.stair_destination(true) == Some(flight.upper) && world.use_stairs(true) {
                return true;
            }
            world.advance_time(WORLD_TICK);
            false
        }) || position(world) != flight.upper
        {
            return Err(format!("stair flight {to} did not reach its signed landing").into());
        }
        stops.push(json!({"name":format!("stairs-{to}-landing"),"at":flight.upper}));
        flights.push([flight.lower, flight.upper]);
    }
    Ok(flights)
}

fn bin_at(world: &Sandbox, point: Point) -> Result<StockContainer> {
    let target = signed(point, world.player_level());
    world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == target)
        .ok_or_else(|| format!("no reachable stock on signed kitchen module {target:?}").into())
}

fn quantity(stacks: &[ItemStack], item: ItemKind) -> u16 {
    stacks
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}

fn watch(
    world: &Sandbox,
    bin: &StockContainer,
    item: ItemKind,
    name: &str,
    action: Option<&str>,
) -> Value {
    let mut stock = json!({
        "at": bin.at,
        "item": item,
        "item_units": quantity(&bin.stacks, item),
        "carried": quantity(&world.inventory(), item),
        "total": bin.stacks.iter().map(|s| u32::from(s.quantity)).sum::<u32>(),
    });
    if let Some(action) = action {
        stock["action"] = json!(action);
    }
    json!({"name":name,"at":position(world),"shop_stock":stock,
        "view_turns":WORKING_VIEW[usize::from(bin.facing)]})
}

fn saved_at(world: &Sandbox, owner: Point, unit: StoreyPosition) -> Result<String> {
    let save = world.to_json()?;
    let cold = Sandbox::from_json(&save)?;
    if cold.to_json()? != save
        || position(&cold) != position(world)
        || cold.active_building_plan().map(|plan| plan.id) != Some(owner)
        || cold.occupied_dwelling().map(|home| home.entrance) != Some(unit)
        || cold.inventory() != world.inventory()
        || cold.active_stock() != world.active_stock()
    {
        return Err("cold reload lost the active kitchen or changed the saved stock".into());
    }
    Ok(save)
}

fn verify_module(
    world: &Sandbox,
    module: &KitchenModule,
    unit: &DwellingPlan,
    owner: Point,
) -> Result<StockContainer> {
    let actual = bin_at(world, module.point)?;
    let stand = adjacent(module.point)
        .get(usize::from(module.facing))
        .copied();
    if stand != Some(module.approach)
        || world.player() != module.approach
        || !unit.cells.contains(&module.point)
        || world.active_building_plan().map(|plan| plan.id) != Some(owner)
        || world.occupied_dwelling().map(|home| home.entrance) != Some(unit.entrance)
        || actual.room != RoomKind::Kitchen
        || actual.role != module.role
        || actual.facing != module.facing
    {
        return Err(format!(
            "kitchen fitting {:?} has the wrong signed working side",
            module.point
        )
        .into());
    }
    Ok(actual)
}

fn exchange(
    world: &mut Sandbox,
    initial: &StockContainer,
    index: usize,
    stops: &mut Vec<Value>,
) -> Result<(ItemKind, StockContainer)> {
    let bag = world.inventory();
    let item = initial
        .stacks
        .iter()
        .filter(|s| s.quantity > 0 && quantity(&bag, s.item) == 0)
        .min_by_key(|s| (s.item.is_food(), s.item))
        .ok_or_else(|| format!("fixture {:?} has no movable stock", initial.at))?
        .item;
    stops.push(watch(
        world,
        initial,
        item,
        &format!("module-{index}-stocked"),
        None,
    ));
    let initial_copies = world.fixture_item_copies(initial.at, item);
    if !world.take_item(initial.at, item) {
        return Err(format!("could not take {item:?} from {:?}", initial.at).into());
    }
    let in_hand = bin_at(world, initial.at.point)?;
    let mut expected = initial.stacks.clone();
    if let Some(taken) = expected.iter_mut().find(|s| s.item == item) {
        taken.quantity -= 1;
    }
    expected.retain(|s| s.quantity > 0);
    let carried = world.carried_item_copies(item);
    if in_hand.stacks != expected
        || quantity(&world.inventory(), item) != 1
        || !initial_copies.is_empty()
            && (carried.len() != 1 || !initial_copies.contains(&carried[0]))
    {
        return Err(format!("the signed take changed other stock at {:?}", initial.at).into());
    }
    stops.push(watch(
        world,
        &in_hand,
        item,
        &format!("module-{index}-take"),
        Some("take"),
    ));
    Ok((item, in_hand))
}

fn give_back(
    world: &mut Sandbox,
    initial: &StockContainer,
    item: ItemKind,
    index: usize,
    bag: &[ItemStack],
    stops: &mut Vec<Value>,
) -> Result<()> {
    if !world.put_item(initial.at, item)
        || bin_at(world, initial.at.point)? != *initial
        || world.inventory() != bag
        || !world.carried_item_copies(item).is_empty()
    {
        return Err(format!("return did not restore the signed fixture {:?}", initial.at).into());
    }
    stops.push(watch(
        world,
        initial,
        item,
        &format!("module-{index}-return"),
        Some("return"),
    ));
    Ok(())
}

fn dwelling_for<'a>(
    building: &'a BuildingPlan,
    run: &KitchenRun,
    level: i8,
) -> Option<&'a DwellingPlan> {
    building.dwellings.iter().find(|unit| {
        unit.entrance.level == level
            && unit.cells.contains(&run.room)
            && run
                .modules
                .iter()
                .all(|m| unit.cells.contains(&m.point) && unit.cells.contains(&m.approach))
    })
}

fn over_shop(
    region: &RegionalWorld,
    building: &BuildingPlan,
    plan: &BuildingStoreys,
    unit: &DwellingPlan,
) -> Option<Point> {
    if let Some(compound) = region.compound_for_building(building.id)
        && compound.lobby == building.id
    {
        let shop_ids = [compound.produce.entrance, compound.stationery.entrance];
        return unit.cells.iter().copied().find(|&p| {
            region
                .building_id_at(p)
                .is_some_and(|id| shop_ids.contains(&id))
        });
    }
    let grade = plan.floor(0)?;
    unit.cells
        .iter()
        .copied()
        .find(|&p| grade.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail)))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(
        args.next()
            .ok_or("usage: kitchen_run_visit OUT SEED straight|return|single X,Y [LEVEL]")?,
    );
    let seed = args.next().ok_or("seed missing")?.parse::<u64>()?;
    let kind = match args.next().as_deref() {
        Some("straight") => KitchenRunKind::Straight,
        Some("return") => KitchenRunKind::Return,
        Some("single") => KitchenRunKind::Single,
        _ => return Err("choose straight, return or single".into()),
    };
    let address = args.next().ok_or("address missing")?;
    let (x, y) = address.split_once(',').ok_or("expected address X,Y")?;
    let requested = Point::new(x.parse()?, y.parse()?);
    let requested_level = args.next().map(|s| s.parse::<i8>()).transpose()?;
    if args.next().is_some() {
        return Err("expected one address and optional signed level".into());
    }
    let version = KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION;
    let region = RegionalWorld::with_version(seed, version).ok_or("region unavailable")?;
    let upper_single = kind == KitchenRunKind::Single && requested_level != Some(0);
    let owner = if upper_single {
        region
            .compound_for_building(requested)
            .map_or(requested, |compound| compound.lobby)
    } else {
        requested
    };
    let building = region
        .buildings_in_chunk(owner.chunk())
        .into_iter()
        .find(|p| p.id == owner)
        .ok_or("requested property is unavailable")?;
    let plans = plan_building(&building);
    let (level, run, unit, support) = plans
        .floors
        .iter()
        .map(|f| f.level)
        .filter(|&z| {
            requested_level.map_or(if upper_single { z > 0 } else { z == 0 }, |level| {
                z == level
            })
        })
        .flat_map(|z| building.kitchen_runs(z).iter().map(move |run| (z, run)))
        .filter(|(_, run)| run.kind == kind && !run.modules.is_empty())
        .filter_map(|(z, run)| {
            let unit = dwelling_for(&building, run, z)?;
            let support = over_shop(&region, &building, &plans, unit);
            (!upper_single || support.is_some()).then_some((z, run, unit, support))
        })
        .min_by_key(|(z, run, unit, _)| (*z, unit.entrance, run.room))
        .ok_or("no matching signed kitchen in the requested property")?;
    if kind == KitchenRunKind::Return
        && (run.corner.is_none() || !run.modules.iter().any(|m| m.reused))
    {
        return Err("returned run must retain an existing fitting at its turn".into());
    }
    let front = frontage(&region, &building)?;
    let mut world = Sandbox::from_region_at(region, front.curb).ok_or("public curb unavailable")?;
    let start = world.to_json()?;
    let mut stops = vec![json!({"name":"curb","at":position(&world)})];
    enter(&mut world, &front, &mut stops)?;
    if world.active_building_plan().map(|p| p.id) != Some(owner) {
        return Err("grade crossing entered the wrong owner".into());
    }
    let stairs = ascend(&mut world, &plans, level, &mut stops)?;
    if level > 0 {
        walk(&mut world, &plans, unit.entrance.point)?;
        if position(&world) != unit.entrance {
            return Err("wrong private threshold".into());
        }
        stops.push(json!({"name":"private-threshold","at":unit.entrance}));
    }
    let original_bag = world.inventory();
    let mut witnesses = Vec::new();
    let mut partial = None;
    for (index, module) in run.modules.iter().enumerate() {
        let i = index + 1;
        walk(&mut world, &plans, module.approach)?;
        let initial = verify_module(&world, module, unit, owner)?;
        let first_stop = stops.len();
        let (item, in_hand) = exchange(&mut world, &initial, i, &mut stops)?;
        let held = if i == 1 {
            Some((
                saved_at(&world, owner, unit.entrance)?,
                watch(&world, &in_hand, item, "cold-in-hand", None),
            ))
        } else {
            None
        };
        give_back(&mut world, &initial, item, i, &original_bag, &mut stops)?;
        if let Some((save, first)) = held {
            let restored = watch(&world, &initial, item, "cold-return", Some("return"));
            partial = Some((save, [first, restored]));
        }
        if module.reused {
            // Residents may still eat from pre-existing kitchen stock.
            for stop in &mut stops[first_stop..] {
                stop["shop_stock"]["shared_pantry"] = json!(true);
            }
            if i == 1
                && let Some((_, checkpoints)) = &mut partial
            {
                for stop in checkpoints {
                    stop["shop_stock"]["shared_pantry"] = json!(true);
                }
            }
        }
        witnesses.push(json!({
            "fixture":initial.at, "stand":position(&world), "facing":module.facing,
            "role":format!("{:?}", module.role), "reused":module.reused,
            "item":item, "stocked":initial.stacks, "in_hand":in_hand.stacks,
            "stops":[format!("module-{i}-stocked"),format!("module-{i}-take"),
                format!("module-{i}-return")],
        }));
    }
    let terminal = saved_at(&world, owner, unit.entrance)?;
    let (partial_save, cold_stops) = partial.ok_or("no stocked module to reload in hand")?;
    let out_route =
        |checkpoints: Value| json!({"seed":seed,"generator":version,"stops":checkpoints});
    let report = json!({
        "seed":seed, "generator":version, "requested":requested, "owner":owner,
        "kind":format!("{kind:?}"), "room":signed(run.room,level), "level":level,
        "corner":run.corner,"unit":unit.entrance,"over_shop_support":support,
        "curb":signed(front.curb,0),"road":front.road,"grade_crossing":front.crossing,
        "stairs":stairs,"modules":witnesses,"terminal":position(&world),
        "in_hand_cold_bytes_equal":true,"terminal_cold_bytes_equal":true,
    });
    fs::create_dir_all(&output)?;
    fs::write(output.join("curb-start.json"), start)?;
    fs::write(output.join("in-hand-save.json"), partial_save)?;
    fs::write(output.join("terminal-save.json"), terminal)?;
    fs::write(
        output.join("route.json"),
        serde_json::to_vec_pretty(&out_route(json!(stops)))?,
    )?;
    fs::write(
        output.join("cold-route.json"),
        serde_json::to_vec_pretty(&out_route(json!(cold_stops)))?,
    )?;
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "seed {seed}, {kind:?} kitchen at {:?}, storey {level}",
        run.room
    );
    Ok(())
}
