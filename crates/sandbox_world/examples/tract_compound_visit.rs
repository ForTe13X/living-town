//! Take an ordinary street, receiving and residential route around a generated compound.
use sandbox_world::{
    ActionResult, Sandbox, WORLD_TICK,
    stock::{ItemKind, ItemStack},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    fs,
    path::PathBuf,
};
use worldgen::{
    BuildingKind, Feature, Point, RoomKind, Terrain,
    regional::{
        FrontageZone, HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION,
        HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION, RegionalWorld, ShopDisplay, ShopDisplayKind,
        ShopWindow, TRACT_COMPOUND_REGION_GENERATOR_VERSION, TractTile,
    },
    storeys::{DwellingPlan, FloorCellKind, FloorEdgeKind, StoreyPosition},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy)]
struct Shop {
    entrance: Point,
    receiving: Point,
    counter: Point,
    stock: Point,
    counter_side: Point,
    stock_side: Point,
}

fn shift(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}

// Find the pavement immediately beside the live carriageway from the lane's sidewalk.
fn highstreet_curb(
    region: &RegionalWorld,
    sidewalk: Point,
    street: Point,
    outward: [i32; 2],
) -> Option<(Point, Point)> {
    let length = distance(sidewalk, street) as i32;
    if shift(sidewalk, outward, length) != street || region.tile(street).terrain != Terrain::Road {
        return None;
    }
    for steps in 1..=length {
        let curb = shift(sidewalk, outward, steps - 1);
        let tile = region.tile(curb);
        if tile.terrain != Terrain::Pavement
            || tile.feature.is_some()
            || region.building_id_at(curb).is_some()
            || region.parking_pavement_at(curb)
        {
            return None;
        }
        let road = shift(curb, outward, 1);
        if region.tile(road).terrain == Terrain::Road {
            return Some((curb, road));
        }
    }
    None
}

fn signed(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[derive(Clone, Copy)]
enum Scope {
    Outside,
    Inside(Point),
}

fn walk_route(world: &Sandbox, to: Point, scope: Scope) -> Option<Vec<Point>> {
    let from = world.player();
    let level = world.player_level();
    let floor = world.active_interior().and_then(|house| house.floor(level));
    let mut came = BTreeMap::from([(from, from)]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        if p == to {
            let mut walked = vec![];
            let mut here = p;
            while here != from {
                walked.push(here);
                here = came[&here];
            }
            walked.reverse();
            return Some(walked);
        }
        for side in SIDES {
            let q = shift(p, side, 1);
            if came.contains_key(&q)
                || !q.in_bounds()
                || distance(from, q) + distance(q, to) > distance(from, to) + 48
            {
                continue;
            }
            let in_scope = match scope {
                Scope::Outside => world.worldgen().building_id_at(q).is_none(),
                Scope::Inside(owner) if level == 0 => {
                    world.worldgen().building_id_at(q) == Some(owner)
                }
                Scope::Inside(_) => floor.is_some_and(|f| f.cell(q).is_some()),
            };
            if !in_scope {
                continue;
            }
            let step = world.can_step_between(p, q);
            let openable = !step
                && matches!(scope, Scope::Inside(_))
                && world.interaction_feature_between(p, q) == Some(Feature::Door)
                && {
                    let anchor = match floor.and_then(|f| f.edge_between(p, q)).map(|e| e.kind) {
                        Some(FloorEdgeKind::Door { anchor }) => anchor,
                        _ => q,
                    };
                    let at = signed(anchor, level);
                    !world.door_locked_at(at) && !world.door_open_at(at)
                };
            if step || openable {
                came.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    None
}

fn count(stacks: &[ItemStack], item: ItemKind) -> u16 {
    stacks
        .iter()
        .find(|stack| stack.item == item)
        .map_or(0, |stack| stack.quantity)
}

struct Visit {
    world: Sandbox,
    stops: Vec<Value>,
    crossings: Vec<[StoreyPosition; 3]>,
    stairs: Vec<[StoreyPosition; 2]>,
}

impl Visit {
    fn position(&self) -> StoreyPosition {
        signed(self.world.player(), self.world.player_level())
    }

    fn stop(&mut self, name: &str) {
        self.stops.push(json!({"name":name,"at":self.position()}));
    }

    fn step(&mut self, target: Point) -> bool {
        let from = self.world.player();
        if !self.world.can_step_between(from, target) {
            let result = self.world.interact(target);
            if result != ActionResult::DoorOpened {
                return false;
            }
        }
        self.world.step(target.x - from.x, target.y - from.y)
    }

    fn walk(&mut self, point: Point, scope: Scope) -> Result<()> {
        for _ in 0..40 {
            if let Some(path) = walk_route(&self.world, point, scope)
                && path.into_iter().all(|next| self.step(next))
            {
                return Ok(());
            }
            self.world.advance_time(WORLD_TICK);
        }
        Err(format!("blocked ordinary walk {:?} to {point:?}", self.position()).into())
    }

    fn exterior(&mut self, label: &str, point: Point) -> Result<()> {
        self.walk(point, Scope::Outside)?;
        self.stop(label);
        Ok(())
    }

    fn window(&mut self, name: &str, window: &ShopWindow) -> Result<Value> {
        let outward = window.inward.map(|offset| -offset);
        let stand = [2, 1, 3, 4, 5]
            .into_iter()
            .map(|depth| shift(window.wall, outward, depth))
            .find(|&point| {
                let tile = self.world.tile(point);
                tile.walkable()
                    && tile.feature.is_none()
                    && self.world.worldgen().building_id_at(point).is_none()
                    && walk_route(&self.world, point, Scope::Outside).is_some()
            })
            .ok_or("signed window has no reachable public viewpoint")?;
        self.exterior(name, stand)?;
        let view_turns = 2;
        let stop = self.stops.last_mut().expect("just appended glazing stop");
        stop["view_turns"] = json!(view_turns);
        stop["zoom"] = json!(0.76);
        Ok(json!({
            "stop": name,
            "owner": window.shop,
            "wall": window.wall,
            "inward": window.inward,
            "stand": self.position(),
            "view_turns": view_turns,
        }))
    }

    fn cross(
        &mut self,
        label: &str,
        door: Point,
        owner: Point,
        leading: [i32; 2],
        entering: bool,
    ) -> Result<()> {
        let near = shift(door, leading, -1);
        let far = shift(door, leading, 1);
        let side = if entering {
            Scope::Outside
        } else {
            Scope::Inside(owner)
        };
        if self.world.player_level() != 0
            || self.world.tile(door).feature != Some(Feature::Door)
            || self.world.worldgen().building_id_at(door) != Some(owner)
            || self
                .world
                .worldgen()
                .building_id_at(if entering { near } else { far })
                .is_some()
            || self
                .world
                .worldgen()
                .building_id_at(if entering { far } else { near })
                != Some(owner)
        {
            return Err(format!("{label} is missing its signed grade door and both sides").into());
        }
        self.walk(near, side)?;
        self.stop(&format!("{label}-approach"));
        for next in [door, far] {
            let arrived = (0..40).any(|_| {
                if self.step(next) {
                    true
                } else {
                    self.world.advance_time(WORLD_TICK);
                    false
                }
            });
            if !arrived {
                return Err(format!("{label} door crossing blocked at {next:?}").into());
            }
            let name = if next == door { "threshold" } else { "beyond" };
            self.stop(&format!("{label}-{name}"));
        }
        let expected = entering.then_some(owner);
        if self.world.active_building_plan().map(|plan| plan.id) != expected
            || !self.world.door_open(door)
        {
            return Err(format!("{label} did not enter its expected site or open its door").into());
        }
        self.crossings
            .push([signed(near, 0), signed(door, 0), signed(far, 0)]);
        Ok(())
    }

    fn approach_fixture(&mut self, stand: Point, owner: Point) -> Result<()> {
        self.walk(stand, Scope::Inside(owner))?;
        if self.world.active_building_plan().map(|b| b.id) != Some(owner) {
            return Err(format!("fixture stand {stand:?} has wrong active owner").into());
        }
        Ok(())
    }

    fn stacks(&self, at: StoreyPosition) -> Result<Vec<ItemStack>> {
        self.world
            .stock_within_reach()
            .into_iter()
            .find(|fixture| fixture.at == at)
            .map(|fixture| fixture.stacks)
            .ok_or_else(|| {
                format!("fixture {at:?} is out of reach from {:?}", self.position()).into()
            })
    }

    fn watch(
        &mut self,
        name: &str,
        at: StoreyPosition,
        item: ItemKind,
        action: Option<&str>,
    ) -> Result<()> {
        let stacks = self.stacks(at)?;
        let mut witness = json!({
            "at": at,
            "item": item,
            "item_units": count(&stacks, item),
            "total": stacks.iter().map(|stack| u32::from(stack.quantity)).sum::<u32>(),
            "carried": count(&self.world.inventory(), item),
        });
        if let Some(action) = action {
            witness["action"] = json!(action);
        }
        self.stops
            .push(json!({"name": name, "at": self.position(), "shop_stock": witness}));
        Ok(())
    }

    fn transfer(&mut self, shop: Shop) -> Result<Value> {
        let at = signed(shop.stock, 0);
        let destination = signed(shop.counter, 0);
        let item = ItemKind::Notebook;
        self.approach_fixture(shop.stock_side, shop.entrance)?;
        let before = self.stacks(at)?;
        if count(&before, item) == 0 || count(&self.world.inventory(), item) != 0 {
            return Err(
                "stationery receiving must have a real notebook and the player an empty pocket"
                    .into(),
            );
        }
        self.watch("stationery-receiving", at, item, None)?;
        if !self.world.take_item(at, item)
            || count(&self.stacks(at)?, item) + 1 != count(&before, item)
            || count(&self.world.inventory(), item) != 1
        {
            return Err("ordinary notebook pickup failed custody check".into());
        }
        self.watch("notebook-in-hand", at, item, Some("take"))?;
        self.approach_fixture(shop.counter_side, shop.entrance)?;
        let dest_before = self.stacks(destination)?;
        if !self.world.put_item(destination, item)
            || count(&self.stacks(destination)?, item) != count(&dest_before, item) + 1
            || count(&self.world.inventory(), item) != 0
        {
            return Err("ordinary stationery counter return failed custody check".into());
        }
        self.watch("notebook-at-counter", destination, item, Some("return"))?;
        Ok(json!({
            "tenant": shop.entrance,
            "item": item,
            "source": at,
            "destination": destination,
            "source_before": count(&before, item),
            "source_after": count(&before, item) - 1,
            "destination_before": count(&dest_before, item),
            "destination_after": count(&dest_before, item) + 1,
        }))
    }

    fn display(&mut self, display: &ShopDisplay) -> Result<Value> {
        let (name, trade_apple) = match display.kind {
            ShopDisplayKind::ProduceIsland => ("produce-island", true),
            ShopDisplayKind::RepairPier => ("repair-pier", false),
            ShopDisplayKind::RepairDisplay => ("repair-display", false),
            ShopDisplayKind::MarketStall => ("market-stall", true),
            ShopDisplayKind::WritingCabinet => ("writing-cabinet", false),
        };
        let Some(&forward) = SIDES.get(usize::from(display.facing)) else {
            return Err(format!("{name} facing is not cardinal").into());
        };
        if shift(display.point, forward, 1) != display.approach {
            return Err(format!("{name} approach does not match its signed facing").into());
        }
        self.approach_fixture(display.approach, display.shop)?;
        let matches_floor =
            self.world
                .active_interior()
                .and_then(|plan| plan.floor(0))
                .is_some_and(|floor| {
                    floor.cell(display.point) == Some(FloorCellKind::Room(RoomKind::Retail))
                        && floor.props.iter().any(|slot| {
                            slot.point == display.point && slot.facing == display.facing
                        })
                });
        if !matches_floor {
            return Err(format!("{name} lacks an actual signed retail furnishing").into());
        }

        let fixture = signed(display.point, 0);
        let before = self.stacks(fixture)?;
        let item = if trade_apple {
            ItemKind::Apple
        } else {
            before
                .first()
                .ok_or("repair display has no live stock")?
                .item
        };
        self.watch(name, fixture, item, None)?;
        let (taken, restored) = if display.kind == ShopDisplayKind::MarketStall {
            ("market-apple-in-hand", "market-apple-returned")
        } else {
            ("island-apple-in-hand", "island-apple-returned")
        };
        let mut witness = json!({
            "stop": name,
            "fixture": fixture,
            "owner": display.shop,
            "stand": self.position(),
            "facing": display.facing,
            "stacks": before,
        });
        if trade_apple {
            let bag = self.world.inventory();
            if count(&before, item) == 0
                || count(&bag, item) != 0
                || !self.world.take_item(fixture, item)
                || count(&self.world.inventory(), item) != 1
                || count(&self.stacks(fixture)?, item) + 1 != count(&before, item)
            {
                return Err("displayed apple could not be taken from its signed fitting".into());
            }
            self.watch(taken, fixture, item, Some("take"))?;
            if !self.world.put_item(fixture, item)
                || self.stacks(fixture)? != before
                || self.world.inventory() != bag
            {
                return Err(
                    "returning the apple did not restore the display and carried stock".into(),
                );
            }
            self.watch(restored, fixture, item, Some("return"))?;
            witness["restored_by"] = json!(restored);
        }
        Ok(witness)
    }

    fn flat(&mut self, lobby: Point, dwelling: &DwellingPlan) -> Result<StoreyPosition> {
        let level = dwelling.entrance.level;
        let (lower, upper) = self
            .world
            .active_interior()
            .and_then(|interior| {
                interior
                    .stairs
                    .iter()
                    .find(|s| s.lower.level == level - 1 && s.upper.level == level)
            })
            .map(|s| (s.lower, s.upper))
            .ok_or("missing normal residential stair flight")?;
        self.walk(lower.point, Scope::Inside(lobby))?;
        self.stop(&format!("flight-{level}-foot"));
        if !(0..40).any(|_| {
            if self.world.stair_destination(true) == Some(upper) && self.world.use_stairs(true) {
                true
            } else {
                self.world.advance_time(WORLD_TICK);
                false
            }
        }) {
            return Err(format!("flight {level} could not reach the signed landing").into());
        }
        self.stop(&format!("flight-{level}-landing"));
        self.stairs.push([lower, upper]);
        self.walk(dwelling.entrance.point, Scope::Inside(lobby))?;
        self.stop(&format!("flat-{level}-threshold"));
        let floor = self
            .world
            .active_interior()
            .and_then(|house| house.floor(level))
            .ok_or("flat floor missing")?;
        let mut rooms: Vec<_> = dwelling
            .cells
            .iter()
            .copied()
            .filter(|&p| matches!(floor.cell(p), Some(FloorCellKind::Room(_))))
            .filter(|&p| !floor.props.iter().any(|fitting| fitting.point == p))
            .map(|p| {
                (
                    floor.cell(p) != Some(FloorCellKind::Room(RoomKind::Living)),
                    distance(p, dwelling.entrance.point),
                    p,
                )
            })
            .collect();
        rooms.sort_unstable();
        let inside = rooms
            .into_iter()
            .find(|&(_, _, p)| walk_route(&self.world, p, Scope::Inside(lobby)).is_some())
            .map(|(_, _, p)| p)
            .ok_or("no reachable room in the private dwelling")?;
        self.walk(inside, Scope::Inside(lobby))?;
        if self.world.occupied_dwelling().map(|home| home.entrance) != Some(dwelling.entrance) {
            return Err(format!("flat {level} has the wrong owner at its living witness").into());
        }
        self.stop(&format!("flat-{level}-room"));
        Ok(self.position())
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(
        args.next()
            .ok_or("usage: tract_compound_visit OUT SEED [X,Y] [--highstreet|--window-street]")?,
    );
    let seed = args.next().ok_or("seed missing")?.parse::<u64>()?;
    let mut mode = None;
    let mut address = None;
    for arg in args {
        match arg.as_str() {
            "--highstreet" if mode.is_none() => {
                mode = Some(HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION)
            }
            "--window-street" if mode.is_none() => {
                mode = Some(HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION)
            }
            _ if address.is_none() => {
                let (x, y) = arg
                    .split_once(',')
                    .ok_or("expected X,Y or a frontage flag")?;
                address = Some(Point::new(x.parse()?, y.parse()?));
            }
            _ => return Err("expected at most one compound address and one frontage flag".into()),
        }
    }
    let highstreet = mode.is_some();
    let version = mode.unwrap_or(TRACT_COMPOUND_REGION_GENERATOR_VERSION);
    let window_street = version == HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION;
    let region = RegionalWorld::with_version(seed, version).ok_or("region unavailable")?;
    let matches_address = |id| address.is_none_or(|address| address == id);
    let compound = if highstreet {
        region
            .highstreet_compounds()
            .filter(|site| matches_address(site.id))
            .min_by_key(|site| {
                let has_display = |kind| site.displays.iter().any(|d| d.kind == kind);
                let missing = u8::from(!has_display(ShopDisplayKind::ProduceIsland))
                    + u8::from(!has_display(ShopDisplayKind::RepairPier))
                    + u8::from(!has_display(ShopDisplayKind::RepairDisplay));
                let unglazed = if window_street {
                    2_usize.saturating_sub(site.shop_windows.len())
                } else {
                    0
                };
                (unglazed, missing, site.id)
            })
            .ok_or("no admitted mixed-use HighStreet compound")?
    } else {
        region
            .tract_compounds()
            .filter(|site| matches_address(site.id))
            .min_by_key(|site| site.id)
            .ok_or("no admitted mixed-use tract compound")?
    };
    let [produce, stationery] = [&compound.produce, &compound.stationery].map(|s| Shop {
        entrance: s.entrance,
        receiving: s.receiving,
        counter: s.counter,
        stock: s.stock,
        counter_side: s.counter_side,
        stock_side: s.stock_side,
    });
    let lobby = compound.lobby;
    let id = compound.id;
    let forward = compound.forward;
    let [dx, dy] = forward;
    let back = [-dx, -dy];
    let public = compound.public_approach.clone();
    let covered = compound.covered_landing.clone();
    let lane = compound.service_lane.clone();
    let apron = compound.receiving_apron.clone();
    if highstreet
        && (region.frontage_zone_at(id) != Some(FrontageZone::HighStreet)
            || region.settlement_tract_at(id).is_some())
    {
        return Err(format!("compound {id:?} is not an ordinary HighStreet site").into());
    }
    let displays = compound.displays.clone();
    let windows = compound.shop_windows.clone();
    let parking_bays = compound.parking_bays;
    let frontage = compound.highstreet_frontage;
    let covered_fittings: Vec<_> = compound
        .canopy_posts
        .into_iter()
        .chain(compound.bench)
        .collect();
    let clear_landing = covered.iter().filter(|p| !covered_fittings.contains(p));
    for point in public
        .iter()
        .chain(clear_landing)
        .chain(&lane)
        .chain(&apron)
    {
        if region.building_id_at(*point).is_some()
            || region.tile(*point).terrain != Terrain::Pavement
            || region.tile(*point).feature.is_some()
            || region.parking_pavement_at(*point)
        {
            return Err(format!("reserved exterior {point:?} is not clear public pavement").into());
        }
    }
    let get_plan = |door: Point, kind: BuildingKind| {
        region
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|plan| plan.id == door && plan.door == door && plan.kind == kind)
            .ok_or_else(|| format!("missing independently registered {kind:?} at {door:?}"))
    };
    get_plan(produce.entrance, BuildingKind::Shop)?;
    get_plan(stationery.entrance, BuildingKind::Shop)?;
    let home = get_plan(lobby, BuildingKind::Apartment)?;
    let flat = |level| {
        home.dwellings
            .iter()
            .find(|unit| unit.entrance.level == level)
            .ok_or("missing private dwelling")
    };
    let street_anchors = if highstreet {
        let frontage = frontage.ok_or("HighStreet compound lacks its signed street alignment")?;
        let (curb, edge) = highstreet_curb(&region, frontage.sidewalk, frontage.street, back)
            .ok_or("no clear paved curb at the HighStreet road edge")?;
        Some((frontage, curb, edge))
    } else {
        None
    };
    let sidewalk = if let Some((_, curb, _)) = street_anchors {
        curb
    } else {
        (1..=24)
            .map(|n| shift(produce.entrance, back, n))
            .find(|&p| {
                region.settlement_tract_tile_at(p) == Some(TractTile::Sidewalk)
                    && region.tile(p).walkable()
            })
            .ok_or("no actual tract sidewalk facing this compound")?
    };
    let apron_stop = apron
        .iter()
        .copied()
        .min_by_key(|&p| {
            (
                distance(p, produce.receiving) + distance(p, stationery.receiving),
                p,
            )
        })
        .ok_or("no receiving apron")?;
    let covered_stop = covered
        .iter()
        .copied()
        .filter(|p| region.tile(*p).walkable())
        .min_by_key(|&p| (distance(p, stationery.entrance).abs_diff(2), p))
        .ok_or("no covered landing")?;
    let lane_stop = |end: Point| {
        lane.iter()
            .copied()
            .min_by_key(|&p| (distance(p, end), p))
            .ok_or("no service lane")
    };
    let lane_front = lane_stop(sidewalk)?;
    let lane_rear = lane_stop(apron_stop)?;
    if lane_front == lane_rear {
        return Err("the compound service lane has no traversable length".into());
    }
    let world =
        Sandbox::from_region_at(region, sidewalk).ok_or("public sidewalk start rejected")?;
    let start = world.to_json()?;
    let mut display_witnesses = Vec::new();
    let mut window_witnesses = Vec::new();
    let mut visit = Visit {
        world,
        stops: vec![],
        crossings: vec![],
        stairs: vec![],
    };
    visit.stop("street");
    if let Some(window) = windows
        .iter()
        .find(|window| window.shop == produce.entrance)
    {
        window_witnesses.push(visit.window("produce-window", window)?);
    }
    visit.cross(
        "produce-front-in",
        produce.entrance,
        produce.entrance,
        forward,
        true,
    )?;
    visit.approach_fixture(produce.counter_side, produce.entrance)?;
    let produce_at = signed(produce.counter, 0);
    let produce_stock = visit.stacks(produce_at)?;
    let sample = [ItemKind::Apple, ItemKind::Preserves, ItemKind::Bread]
        .into_iter()
        .find(|&item| count(&produce_stock, item) > 0)
        .or_else(|| produce_stock.first().map(|stack| stack.item))
        .ok_or("produce counter has no displayed stock")?;
    visit.watch("produce-counter", produce_at, sample, None)?;
    if highstreet
        && let Some(display) = displays
            .iter()
            .find(|d| d.kind == ShopDisplayKind::ProduceIsland)
    {
        if display.shop != produce.entrance {
            return Err("produce island belongs to the wrong signed shop".into());
        }
        display_witnesses.push(visit.display(display)?);
    }
    if let Some(display) = displays
        .iter()
        .find(|d| d.kind == ShopDisplayKind::MarketStall)
    {
        display_witnesses.push(visit.display(display)?);
    }
    visit.cross(
        "produce-rear-out",
        produce.receiving,
        produce.entrance,
        forward,
        false,
    )?;
    visit.exterior("shared-receiving", apron_stop)?;
    visit.cross(
        "stationery-rear-in",
        stationery.receiving,
        stationery.entrance,
        back,
        true,
    )?;
    let transfer = visit.transfer(stationery)?;
    if highstreet {
        for kind in [
            ShopDisplayKind::RepairPier,
            ShopDisplayKind::RepairDisplay,
            ShopDisplayKind::WritingCabinet,
        ] {
            if let Some(display) = displays.iter().find(|d| d.kind == kind) {
                if display.shop != stationery.entrance {
                    return Err("repair display belongs to the wrong signed shop".into());
                }
                display_witnesses.push(visit.display(display)?);
            }
        }
    }
    visit.cross(
        "stationery-front-out",
        stationery.entrance,
        stationery.entrance,
        back,
        false,
    )?;
    visit.exterior("covered-landing", covered_stop)?;
    if let Some(window) = windows
        .iter()
        .find(|window| window.shop == stationery.entrance)
    {
        window_witnesses.push(visit.window("stationery-window", window)?);
    }
    visit.exterior("service-lane-entry", lane_front)?;
    visit.exterior("service-lane-receiving", lane_rear)?;
    visit.cross(
        "produce-rear-in",
        produce.receiving,
        produce.entrance,
        back,
        true,
    )?;
    visit.approach_fixture(produce.counter_side, produce.entrance)?;
    if visit.stacks(produce_at)? != produce_stock {
        return Err("produce tenant stock changed during the stationery transfer".into());
    }
    visit.watch("produce-counter-unchanged", produce_at, sample, None)?;
    visit.cross(
        "produce-front-out",
        produce.entrance,
        produce.entrance,
        back,
        false,
    )?;
    visit.cross("private-lobby-in", lobby, lobby, forward, true)?;
    let lower = visit.flat(lobby, flat(1)?)?;
    let upper = visit.flat(lobby, flat(2)?)?;
    let save = visit.world.to_json()?;
    let cold = Sandbox::from_json(&save)?;
    if cold.active_building_plan().map(|plan| plan.id) != Some(lobby)
        || cold.occupied_dwelling().map(|unit| unit.entrance) != Some(flat(2)?.entrance)
        || cold.to_json()? != save
    {
        return Err("cold load lost the occupied upper flat or changed the final save".into());
    }
    let route = json!({"seed": seed, "generator": version, "stops": visit.stops});
    let mut report = json!({
        "seed": seed, "generator": version, "compound": id,
        "produce": produce.entrance, "stationery": stationery.entrance, "lobby": lobby,
        "ground_crossings": visit.crossings, "stairs": visit.stairs,
        "private_entrances": [flat(1)?.entrance, flat(2)?.entrance],
        "private_witnesses": [lower, upper],
        "outdoor_reservations": {
            "public_approach": public,
            "covered_landing": covered,
            "covered_fittings": covered_fittings,
            "service_lane": lane,
            "receiving_apron": apron,
        },
        "stationery_transfer": transfer,
        "produce_unchanged": {"fixture": produce_at, "stacks": produce_stock},
        "cold_load_bytes_equal": true,
    });
    if let Some((frontage, curb, edge)) = street_anchors {
        report["highstreet"] = json!({
            "frontage_zone": "HighStreet",
            "former_yard": frontage.former_yard,
            "sidewalk": frontage.sidewalk,
            "curb": signed(curb, 0),
            "road_edge": edge,
            "street": frontage.street,
            "parking_bays": parking_bays,
            "displays": display_witnesses,
        });
    }
    if window_street {
        report["highstreet"]["windows"] = json!(window_witnesses);
    }
    fs::create_dir_all(&output)?;
    fs::write(output.join("curb-start.json"), start)?;
    fs::write(output.join("terminal-save.json"), save)?;
    fs::write(
        output.join("route.json"),
        serde_json::to_vec_pretty(&route)?,
    )?;
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("seed {seed}, compound {}, {}", id.x, id.y);
    Ok(())
}
