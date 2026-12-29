//! Visit signed waypoints using the ordinary player, camera and building controls.
use super::*;
use serde::Deserialize;
use std::{cmp::Reverse, collections::BinaryHeap};
use worldgen::storeys::{FloorEdgeKind, StoreyPosition as Position};
#[path = "route/airport.rs"]
mod airport;
#[path = "route/airport_coach.rs"]
mod airport_coach;
#[path = "route/airport_hall.rs"]
mod airport_hall;
#[path = "route/airport_link.rs"]
mod airport_link;
#[path = "route/clinical_supply.rs"]
mod clinical_supply;
#[path = "route/coach_service.rs"]
mod coach_service;
#[path = "route/construction.rs"]
mod construction;
#[path = "route/corrugated.rs"]
mod corrugated;
#[path = "route/laundry.rs"]
mod laundry;
#[path = "route/library_print.rs"]
mod library_print;
#[path = "route/oilseed.rs"]
mod oilseed;
#[path = "route/postal.rs"]
mod postal;
#[path = "route/preserves_market.rs"]
mod preserves_market;
use clinical_supply::SupplyWatch;
#[path = "route/bank.rs"]
mod bank;
use bank::BankWatch;
#[path = "route/cinema.rs"]
mod cinema;
#[path = "route/grocery_delivery.rs"]
mod grocery_delivery;
#[path = "route/hospital_lift.rs"]
mod hospital_lift;
#[path = "route/hotel.rs"]
mod hotel;
#[path = "route/hotel_escalator.rs"]
mod hotel_escalator;
#[path = "route/interior_door.rs"]
mod interior_door;
#[path = "route/loading_bay.rs"]
mod loading_bay;
#[path = "route/machine_shop.rs"]
mod machine_shop;
#[path = "route/pottery.rs"]
mod pottery;
use pottery::Watch as PotteryWatch;
#[path = "route/curtain.rs"]
mod curtain;
#[path = "route/factory_work.rs"]
mod factory_work;
#[path = "route/home_activity.rs"]
mod home_activity;
#[path = "route/houseplant.rs"]
mod houseplant;
#[path = "route/rail.rs"]
mod rail;
#[path = "route/shop_stock.rs"]
mod shop_stock;
#[path = "route/stretcher.rs"]
mod stretcher;
#[path = "route/subway_lift.rs"]
mod subway_lift;
#[path = "route/subway_transfer.rs"]
mod subway_transfer;
#[path = "route/teaching.rs"]
mod teaching;
#[path = "route/transit.rs"]
mod transit;
#[path = "route/warehouse_keeper.rs"]
mod warehouse_keeper;

#[derive(Deserialize)]
struct Plan {
    seed: u64,
    generator: u32,
    stops: Vec<Stop>,
}

#[derive(Deserialize)]
struct Stop {
    name: String,
    at: Position,
    zoom: Option<f32>,
    view_turns: Option<u8>,
    minimum_tick: Option<u64>,
    #[serde(default)]
    sit: bool,
    clinical_supply: Option<SupplyWatch>,
    bank_service: Option<BankWatch>,
    hotel_check_in: Option<hotel::Watch>,
    pottery: Option<PotteryWatch>,
    shop_stock: Option<shop_stock::Watch>,
    cinema: Option<cinema::Watch>,
    loading_bay: Option<loading_bay::Watch>,
    grocery_delivery: Option<grocery_delivery::Watch>,
    machine_shop: Option<machine_shop::Watch>,
    warehouse_keeper: Option<warehouse_keeper::Watch>,
    factory_work: Option<factory_work::Watch>,
    houseplant: Option<houseplant::Watch>,
    home_activity: Option<home_activity::Watch>,
    curtain: Option<curtain::Watch>,
    stretcher: Option<stretcher::Watch>,
    teaching: Option<teaching::Watch>,
    #[serde(flatten)]
    frames: FrameWatches,
}

// Every frame-driven watch is optional on disk. Keep them separate through
// validation so a stop containing two instructions is rejected, even when
// one of the watches follows a moving character or vehicle.
#[derive(Clone, Copy, Deserialize)]
struct FrameWatches {
    subway_transfer: Option<subway_transfer::Watch>,
    subway_lift: Option<subway_lift::Watch>,
    airport: Option<airport::Watch>,
    airport_coach: Option<airport_coach::Watch>,
    airport_hall: Option<airport_hall::Watch>,
    airport_link: Option<airport_link::Watch>,
    coach_service: Option<coach_service::Watch>,
    corrugated: Option<corrugated::Watch>,
    preserves_market: Option<preserves_market::Watch>,
    construction: Option<construction::Watch>,
    oilseed: Option<oilseed::Watch>,
    postal: Option<postal::Watch>,
    laundry: Option<laundry::Watch>,
    library_print: Option<library_print::Watch>,
    rail: Option<rail::Watch>,
    bus: Option<transit::Watch>,
    hotel_escalator: Option<hotel_escalator::Watch>,
    hospital_lift: Option<hospital_lift::Watch>,
    interior_door: Option<interior_door::Watch>,
}

type FrameObservation = (&'static str, Result<Option<Value>, String>);

impl FrameWatches {
    fn invalid_at(&self, world: &Sandbox, at: Position) -> bool {
        self.hotel_escalator.is_some_and(|w| !w.valid_at(at))
            || self.hospital_lift.is_some_and(|w| !w.valid_at(at))
            || self.subway_lift.is_some_and(|w| !w.valid_at(world, at))
            || self.subway_transfer.is_some_and(|w| !w.valid_at(world, at))
            || self.bus.is_some_and(|w| !w.valid_at(world, at))
            || self.rail.is_some_and(|w| !w.valid_at(world, at))
            || self.airport.is_some_and(|w| !w.valid_at(world, at))
            || self.airport_coach.is_some_and(|w| !w.valid_at(world, at))
            || self.airport_hall.is_some_and(|w| !w.valid_at(world, at))
            || self.airport_link.is_some_and(|w| !w.valid_at(world, at))
            || self.coach_service.is_some_and(|w| !w.valid_at(world, at))
            || self.construction.is_some_and(|w| !w.valid_at(world, at))
            || self.corrugated.is_some_and(|w| !w.valid_at(world, at))
            || self
                .preserves_market
                .is_some_and(|w| !w.valid_at(world, at))
            || self.oilseed.is_some_and(|w| !w.valid_at(world, at))
            || self.postal.is_some_and(|w| !w.valid_at(world, at))
            || self.laundry.is_some_and(|w| !w.valid_at(world, at))
            || self.library_print.is_some_and(|w| !w.valid_at(world, at))
            || self.interior_door.is_some_and(|w| !w.valid_at(at))
    }

    fn follows(&self, world: &Sandbox, here: Position, action_sent: bool) -> bool {
        let following_lift = self
            .hospital_lift
            .is_some_and(|watch| watch.follows(here, action_sent));
        let following_escalator = self
            .hotel_escalator
            .is_some_and(|watch| watch.follows(here));
        following_lift
            || following_escalator
            || self
                .subway_lift
                .is_some_and(|watch| watch.follows(world, action_sent))
            || self.bus.is_some_and(|watch| watch.follows(world))
            || self
                .rail
                .is_some_and(|watch| watch.follows(world, action_sent))
            || self
                .airport
                .is_some_and(|watch| watch.follows(world, action_sent))
            || self
                .airport_link
                .is_some_and(|watch| watch.follows(world, action_sent))
            || self
                .coach_service
                .is_some_and(|watch| watch.follows(world, action_sent))
    }

    fn can_move_player(&self) -> bool {
        self.bus.is_some()
            || self.rail.is_some()
            || self.subway_lift.is_some()
            || self.airport.is_some()
            || self.airport_link.is_some()
            || self.coach_service.is_some()
            || self.postal.is_some()
            || self.laundry.is_some()
            || self.library_print.is_some()
    }

    fn settling(&self, elapsed: f32) -> bool {
        elapsed < 0.85
            && (self.subway_transfer.is_some()
                || self.airport_coach.is_some()
                || self.airport_hall.is_some())
    }

    fn sample(
        &self,
        visit: &mut Itinerary,
        exp: &mut Expedition,
        here: Position,
        since: f32,
    ) -> Option<FrameObservation> {
        let elapsed = visit.elapsed - since;
        if let Some(watch) = self.subway_transfer {
            return Some(("subway_transfer", watch.observe(&exp.world).map(Some)));
        }
        if let Some(watch) = self.subway_lift {
            return Some((
                "subway_lift",
                watch.observe(exp, elapsed, &mut visit.action_sent),
            ));
        }
        if let Some(watch) = self.airport {
            return Some(("airport", watch.observe(visit, exp, elapsed)));
        }
        if let Some(watch) = self.airport_coach {
            return Some(("airport_coach", watch.observe(&exp.world).map(Some)));
        }
        if let Some(watch) = self.airport_hall {
            return Some(("airport_hall", watch.observe(&exp.world).map(Some)));
        }
        if let Some(watch) = self.airport_link {
            return Some(("airport_link", watch.observe(visit, exp)));
        }
        if let Some(watch) = self.coach_service {
            return Some(("coach_service", watch.observe(visit, exp)));
        }
        if let Some(watch) = self.corrugated {
            return Some(("corrugated", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.preserves_market {
            return Some(("preserves_market", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.construction {
            return Some(("construction", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.oilseed {
            return Some(("oilseed", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.postal {
            return Some(("postal", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.laundry {
            return Some(("laundry", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.library_print {
            return Some(("library_print", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.rail {
            return Some(("rail", watch.observe(visit, exp, elapsed)));
        }
        if let Some(watch) = self.bus {
            return Some(("bus", watch.observe(exp, elapsed)));
        }
        if let Some(watch) = self.hotel_escalator {
            return Some(("hotel_escalator", watch.observe(visit, exp, here, since)));
        }
        if let Some(watch) = self.hospital_lift {
            return Some(("hospital_lift", watch.observe(visit, exp, here, since)));
        }
        if let Some(watch) = self.interior_door {
            return Some((
                "interior_door",
                watch
                    .sample(exp, here, elapsed, &mut visit.action_sent)
                    .map_err(String::from),
            ));
        }
        None
    }
}

impl Stop {
    fn watches(&self) -> usize {
        [
            self.clinical_supply.is_some(),
            self.bank_service.is_some(),
            self.hotel_check_in.is_some(),
            self.frames.hotel_escalator.is_some(),
            self.frames.hospital_lift.is_some(),
            self.frames.subway_lift.is_some(),
            self.frames.subway_transfer.is_some(),
            self.frames.interior_door.is_some(),
            self.pottery.is_some(),
            self.shop_stock.is_some(),
            self.cinema.is_some(),
            self.loading_bay.is_some(),
            self.grocery_delivery.is_some(),
            self.machine_shop.is_some(),
            self.warehouse_keeper.is_some(),
            self.factory_work.is_some(),
            self.houseplant.is_some(),
            self.home_activity.is_some(),
            self.curtain.is_some(),
            self.stretcher.is_some(),
            self.teaching.is_some(),
            self.frames.bus.is_some(),
            self.frames.rail.is_some(),
            self.frames.airport.is_some(),
            self.frames.airport_coach.is_some(),
            self.frames.airport_hall.is_some(),
            self.frames.airport_link.is_some(),
            self.frames.coach_service.is_some(),
            self.frames.construction.is_some(),
            self.frames.corrugated.is_some(),
            self.frames.preserves_market.is_some(),
            self.frames.oilseed.is_some(),
            self.frames.postal.is_some(),
            self.frames.laundry.is_some(),
            self.frames.library_print.is_some(),
        ]
        .into_iter()
        .filter(|present| *present)
        .count()
    }
}

#[derive(Resource)]
pub(super) struct Itinerary {
    plan: Plan,
    next: usize,
    elapsed: f32,
    resume_at: f32,
    arrived: Option<f32>,
    watch_tick: Option<u64>,
    action_sent: bool,
    pantry_transfer: Option<shop_stock::PantryTransfer>,
    stretcher_input: usize,
    stock_settled: bool,
    pub(super) shot_this_update: bool,
    stalled: Option<f32>,
    path: VecDeque<Point>,
    trail: Vec<Position>,
    hotel_keys_used: BTreeSet<Position>,
    events: Vec<Value>,
}

fn player(world: &Sandbox) -> Position {
    Position {
        point: world.player(),
        level: world.player_level(),
    }
}

pub(crate) fn install(app: &mut App, path: &Path, world: &Sandbox) -> Result<(), String> {
    let plan: Plan = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if plan.seed != world.seed() || plan.generator != world.generation_version() {
        return Err("itinerary and loaded world have different seeds or generators".into());
    }
    if plan.stops.first().is_none_or(|s| s.at != player(world)) {
        return Err("first stop must match the current player square and floor".into());
    }
    let mut names = BTreeSet::new();
    for stop in &plan.stops {
        if stop.name.is_empty()
            || !stop
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !names.insert(&stop.name)
            || !stop.at.point.in_bounds()
            || stop.watches() + usize::from(stop.sit) > 1
            || stop.view_turns.is_some_and(|q| q > 3)
            || stop
                .minimum_tick
                .is_some_and(|tick| tick > world.inhabitant_tick().saturating_add(500))
            || stop.pottery.is_some_and(|s| !s.valid())
            || stop.bank_service.is_some_and(|s| !s.valid())
            || stop.hotel_check_in.is_some_and(|w| !w.valid_at(stop.at))
            || stop.frames.invalid_at(world, stop.at)
            || stop.clinical_supply.is_some_and(|s| !s.valid_at(stop.at))
            || stop.teaching.is_some_and(|s| !s.valid_at(stop.at))
            || stop.curtain.is_some_and(|s| !s.valid_at(stop.at))
            || stop
                .stretcher
                .as_ref()
                .is_some_and(|s| stop.at.level != 0 || !s.valid())
            || stop
                .home_activity
                .as_ref()
                .is_some_and(|s| !s.valid_at(stop.at))
            || stop.houseplant.is_some_and(|s| !s.valid_at(stop.at))
            || stop.shop_stock.is_some_and(|s| !s.valid_at(stop.at))
            || stop.cinema.is_some_and(|s| !s.valid())
            || stop.loading_bay.is_some_and(|s| !s.valid_at(stop.at))
            || stop.grocery_delivery.is_some_and(|s| !s.valid_at(stop.at))
            || stop.machine_shop.is_some_and(|s| !s.valid_at(stop.at))
            || stop.warehouse_keeper.is_some_and(|s| !s.valid_at(stop.at))
            || stop
                .factory_work
                .as_ref()
                .is_some_and(|s| !s.valid_at(stop.at))
            || stop
                .zoom
                .is_some_and(|v| !(0.68..=OVERVIEW_ZOOM).contains(&v))
        {
            return Err(format!("invalid observation stop {}", stop.name));
        }
    }
    let resume_at = if plan.stops[0].watches() > 0 { 0. } else { 1.2 };
    app.insert_resource(Itinerary {
        plan,
        next: 0,
        elapsed: 0.,
        resume_at,
        arrived: None,
        watch_tick: None,
        action_sent: false,
        pantry_transfer: None,
        stretcher_input: 0,
        stock_settled: false,
        shot_this_update: false,
        stalled: None,
        path: VecDeque::new(),
        trail: Vec::new(),
        hotel_keys_used: BTreeSet::new(),
        events: Vec::new(),
    })
    .add_systems(
        Update,
        drive
            .in_set(gameplay::ObserveWorld)
            .before(record)
            .run_if(|observer: Res<Observation>| observer.render_ready()),
    );
    Ok(())
}

fn shots_name(stop: &Stop) -> String {
    format!("stop-{}.png", stop.name)
}

impl Itinerary {
    pub(super) fn finished(&self) -> bool {
        self.next == self.plan.stops.len() && self.elapsed >= self.resume_at
    }

    pub(super) fn shots_ready(&self, folder: &Path, started: SystemTime) -> bool {
        self.plan
            .stops
            .iter()
            .all(|s| finished_demo_capture(&folder.join(shots_name(s)), started))
    }

    pub(super) fn write_report(&self, folder: &Path) -> Result<(), String> {
        let data = json!({"seed":self.plan.seed,"generator":self.plan.generator,
            "duration":self.elapsed,"signed_trail":self.trail,"events":self.events});
        fs::write(
            folder.join("observed-route.json"),
            serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
}

// Prefer open circulation. A closed, unlocked door may complete a route.
// The following normal input checks each crossing again as occupants move.
fn route_to(world: &Sandbox, goal: Point) -> Option<VecDeque<Point>> {
    if let Some(path) = crate::civic_walk(world, goal, false) {
        return Some(path);
    }
    let start = world.player();
    let distance = manhattan(start, goal);
    if distance > 256 {
        return None;
    }
    let level = world.player_level();
    let floor = world.active_interior().and_then(|b| b.floor(level));
    let mut parent = BTreeMap::from([(start, (0, start))]);
    let mut queue = BinaryHeap::from([Reverse((distance, 0u32, start))]);
    while let Some(Reverse((_, cost, from))) = queue.pop() {
        if cost != parent[&from].0 {
            continue;
        }
        if from == goal {
            let mut path = VecDeque::new();
            let mut p = goal;
            while p != start {
                path.push_front(p);
                p = parent[&p].1;
            }
            return Some(path);
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let to = offset(from, dx, dy);
            if !to.in_bounds() || manhattan(start, to) + manhattan(to, goal) > distance + 48 {
                continue;
            }
            let step = if world.can_step_between(from, to) {
                1
            } else {
                if world.interaction_feature_between(from, to) != Some(Feature::Door) {
                    continue;
                }
                let anchor = match floor.and_then(|f| f.edge_between(from, to)).map(|e| e.kind) {
                    Some(FloorEdgeKind::Door { anchor }) => anchor,
                    _ => to,
                };
                let key = Position {
                    point: anchor,
                    level,
                };
                if world.door_open_at(key)
                    || (world.door_locked_at(key) && !world.hotel_key_opens(key, from))
                {
                    continue;
                }
                12
            };
            let new_cost = cost + step;
            if parent.get(&to).is_none_or(|p| new_cost < p.0) {
                parent.insert(to, (new_cost, from));
                queue.push(Reverse((new_cost + manhattan(to, goal), new_cost, to)));
            }
        }
    }
    None
}

fn drive(
    mut visit: ResMut<Itinerary>,
    time: Res<Time>,
    observer: Res<Observation>,
    mut exp: ResMut<Expedition>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    visit.shot_this_update = false;
    if visit.finished() {
        return;
    }
    visit.elapsed += time.delta_secs();
    let here = player(&exp.world);
    if visit.trail.last() != Some(&here) {
        visit.trail.push(here);
        visit.stalled = None;
    }
    if visit.elapsed < visit.resume_at
        || !exp.path.is_empty()
        || exp.stair_motion.is_some()
        || exp.door_transfer.is_some()
    {
        return;
    }
    let Some(stop) = visit.plan.stops.get(visit.next) else {
        return;
    };
    let frames = stop.frames;
    let target = if frames.follows(&exp.world, here, visit.action_sent)
        || (stop.stretcher.is_some() && visit.stretcher_input > 0)
    {
        here
    } else {
        stop.home_activity
            .as_ref()
            .map_or(stop.at, |s| s.approach(stop.at, visit.action_sent))
    };
    if here == target {
        if let Some(turns) = stop.view_turns
            && !exp.set_room_camera(turns)
        {
            eprintln!("Cannot turn the room camera at {}", stop.name);
            exit.write(AppExit::error());
            return;
        }
        exp.zoom = stop
            .zoom
            .unwrap_or(if exp.world.active_building_plan().is_some() {
                0.68
            } else {
                STANDARD_ZOOM
            });
        if stop
            .minimum_tick
            .is_some_and(|tick| exp.world.inhabitant_tick() < tick)
        {
            return;
        }
        let now = visit.elapsed;
        let watch = stop.clinical_supply;
        let bank = stop.bank_service;
        let hotel = stop.hotel_check_in;
        let pottery = stop.pottery;
        let teaching = stop.teaching;
        let shop_stock = stop.shop_stock;
        let cinema = stop.cinema;
        let loading_bay = stop.loading_bay;
        let grocery_delivery = stop.grocery_delivery;
        let machine_shop = stop.machine_shop;
        let keeper = stop.warehouse_keeper;
        let factory = stop.factory_work.clone();
        let houseplant = stop.houseplant;
        let activity = stop.home_activity.clone();
        let curtain = stop.curtain;
        let transfer = stop.stretcher.as_ref().map(|watch| {
            (
                watch.site,
                watch.expected_step,
                watch.inputs.get(visit.stretcher_input).copied(),
            )
        });
        let watching = stop.watches() > 0;
        let since = *visit.arrived.get_or_insert(now);
        if frames.settling(now - since)
            || bank.is_some_and(|s| !s.input_due(now - since))
            || pottery.is_some_and(|s| !s.input_due(now - since))
        {
            return;
        }
        let mut handoff = None;
        if let Some((site, expected, input)) = transfer {
            if exp.step_cooldown > 0.0 {
                return;
            }
            if let Some(input) = input {
                if !input.play(&mut exp, site) {
                    eprintln!(
                        "Stretcher input {} {input:?} failed at {here:?}: {}",
                        visit.stretcher_input, exp.status
                    );
                    if let Err(error) = visit.write_report(&exp.capture_dir) {
                        eprintln!("Cannot retain stretcher observation: {error}");
                    }
                    exit.write(AppExit::error());
                    return;
                }
                let pose = exp.world.stretcher_pose(site);
                visit.events.push(json!({
                    "event": "stretcher_input", "time": now,
                    "from": here, "input": format!("{input:?}"),
                    "step": pose.map(|p| p.step), "center": pose.map(|p| p.at),
                    "heading": pose.map(|p| p.heading), "held": pose.map(|p| p.held),
                }));
                visit.stretcher_input += 1;
                visit.resume_at = now + 0.075;
                return;
            }
            let Some(pose) = exp
                .world
                .stretcher_pose(site)
                .filter(|pose| pose.step == expected)
            else {
                eprintln!("Stretcher did not reach signed step {expected} at {site:?}");
                exit.write(AppExit::error());
                return;
            };
            if !std::mem::replace(&mut visit.stock_settled, true) {
                visit.resume_at = now + 0.45;
                return;
            }
            handoff = Some((
                "stretcher",
                json!({"site":site,"step":expected,"center":pose.at,
                "heading":pose.heading,"held":pose.held,"finished":pose.finished}),
            ));
        } else if let Some((label, observation)) = frames.sample(&mut visit, &mut exp, here, since)
        {
            match observation {
                Ok(Some(state)) => handoff = Some((label, state)),
                Ok(None) => return,
                Err(error) => {
                    eprintln!("{label} observation failed at {here:?}: {error}");
                    if let Err(err) = visit.write_report(&exp.capture_dir) {
                        eprintln!("Cannot retain {label} observations: {err}");
                    }
                    exit.write(AppExit::error());
                    return;
                }
            }
        } else if watching {
            let tick = exp.world.inhabitant_tick();
            if now - since > 90. {
                eprintln!(
                    "Service observation timed out at {:?}, tick {tick}: {watch:?} {bank:?} {pottery:?} {shop_stock:?} {houseplant:?} {curtain:?} {activity:?} {cinema:?} {loading_bay:?} {grocery_delivery:?} {machine_shop:?} {keeper:?} {hotel:?} {factory:?}",
                    here
                );
                if let Err(err) = visit.write_report(&exp.capture_dir) {
                    eprintln!("Cannot retain supply observations: {err}");
                }
                exit.write(AppExit::error());
                return;
            }
            if factory.as_ref().is_some_and(|w| tick < w.tick) || visit.watch_tick == Some(tick) {
                return;
            }
            visit.watch_tick = Some(tick);
            let (label, observation) = if let Some(teaching) = teaching {
                ("teaching", teaching.sample(&exp.world))
            } else if let Some(bank) = bank {
                (
                    "bank_service",
                    bank.sample(&mut exp, &mut visit.action_sent),
                )
            } else if let Some(hotel) = hotel {
                let from = visit.trail.iter().rev().nth(1).copied();
                let opened_with_key = visit.hotel_keys_used.contains(&here);
                match hotel.sample(&mut exp, from, opened_with_key) {
                    Ok(observation) => ("hotel_check_in", Some(observation)),
                    Err(error) => {
                        eprintln!("Hotel check-in observation failed at {here:?}: {error}");
                        if let Err(err) = visit.write_report(&exp.capture_dir) {
                            eprintln!("Cannot retain hotel check-in observations: {err}");
                        }
                        exit.write(AppExit::error());
                        return;
                    }
                }
            } else if let Some(activity) = &activity {
                (
                    "home_activity",
                    activity.sample(&mut exp, &mut visit.action_sent),
                )
            } else if let Some(curtain) = curtain {
                ("curtain", curtain.sample(&mut exp, &mut visit.action_sent))
            } else if let Some(plant) = houseplant {
                ("houseplant", plant.sample(&mut exp, &mut visit.action_sent))
            } else if let Some(stock) = shop_stock {
                let itinerary = &mut *visit;
                (
                    "shop_stock",
                    stock.sample(
                        &mut exp,
                        &mut itinerary.action_sent,
                        &mut itinerary.pantry_transfer,
                    ),
                )
            } else if let Some(pottery) = pottery {
                ("pottery", pottery.sample(&mut exp, &mut visit.action_sent))
            } else if let Some(cinema) = cinema {
                ("cinema", cinema.sample(&exp.world))
            } else if let Some(bay) = loading_bay {
                ("loading_bay", bay.sample(&mut exp, &mut visit.action_sent))
            } else if let Some(delivery) = grocery_delivery {
                ("grocery_delivery", delivery.sample(&exp.world))
            } else if let Some(shop) = machine_shop {
                ("machine_shop", shop.sample(&exp.world))
            } else if let Some(keeper) = keeper {
                ("warehouse_keeper", keeper.sample(&exp.world))
            } else if let Some(factory) = &factory {
                ("factory_work", Some(factory.sample(&exp.world)))
            } else {
                ("clinical_supply", watch.and_then(|s| s.sample(&exp.world)))
            };
            let Some((matched, state)) = observation else {
                return;
            };
            visit
                .events
                .push(json!({"event":label,"time":now,"tick":tick,"state":state}));
            if !matched && let Some(factory) = factory {
                eprintln!("Factory observation failed at {here:?}, tick {tick}: {factory:?}");
                if let Err(err) = visit.write_report(&exp.capture_dir) {
                    eprintln!("Cannot retain factory observation: {err}");
                }
                exit.write(AppExit::error());
                return;
            }
            if !matched || player(&exp.world) != here {
                return;
            }
            if loading_bay.is_some_and(|bay| bay.uses_control()) && now - since < 0.7 {
                return;
            }
            // Let the scene display the changed state before capturing the checkpoint.
            if (shop_stock.is_some()
                || houseplant.is_some()
                || curtain.is_some()
                || activity.is_some())
                && !std::mem::replace(&mut visit.stock_settled, true)
            {
                return;
            }
            handoff = Some((label, state));
        } else if now - since < 0.85 {
            return;
        }
        let stop = &visit.plan.stops[visit.next];
        if !observer.profiling() {
            capture_frame(&mut commands, &exp, &shots_name(stop));
        }
        let here = if frames.can_move_player() {
            player(&exp.world)
        } else {
            here
        };
        let mut event = json!({"event":"arrived","stop":stop.name,"at":here,"time":now,
            "tick":exp.world.inhabitant_tick(),"zoom":exp.zoom,
            "lodging_enclosure":exp.world.hotel_inside_fraction(),
            "motel_step_surface":exp.world.gallery_motel_step_surface()});
        if stop.view_turns.is_some() {
            event["view_turns"] = json!(exp.room_camera_turn);
        }
        if let Some((label, state)) = handoff {
            event[label] = state;
            let path = exp
                .capture_dir
                .join(format!("stop-{}.save.json", stop.name));
            let saved = exp
                .world
                .to_json()
                .map_err(|e| e.to_string())
                .and_then(|state| fs::write(path, state).map_err(|e| e.to_string()));
            if let Err(error) = saved {
                eprintln!("Cannot capture {label} checkpoint: {error}");
                exit.write(AppExit::error());
                return;
            }
        }
        if stop.sit {
            let Some(rest) = exp.world.player_bed_rest() else {
                eprintln!(
                    "Player reached {} without sitting on a guest bed",
                    stop.name
                );
                exit.write(AppExit::error());
                return;
            };
            let save = exp.world.to_json().and_then(|s| {
                let copy = exp.world.restore_json(&s)?;
                if copy.player_bed_rest() != Some(rest) || copy.to_json()? != s {
                    return Err(sandbox_world::SaveError::InvalidBedRest(rest.head));
                }
                Ok(s)
            });
            let path = exp
                .capture_dir
                .join(format!("stop-{}.save.json", stop.name));
            if let Err(error) = save
                .map_err(|e| e.to_string())
                .and_then(|s| fs::write(path, s).map_err(|e| e.to_string()))
            {
                eprintln!("Cannot round-trip the seated player: {error}");
                exit.write(AppExit::error());
                return;
            }
            event["bed_rest"] = json!(rest);
        }
        visit.events.push(event);
        visit.shot_this_update = !observer.profiling();
        visit.next += 1;
        visit.path.clear();
        visit.arrived = None;
        visit.watch_tick = None;
        visit.action_sent = false;
        visit.pantry_transfer = None;
        visit.stretcher_input = 0;
        visit.stock_settled = false;
        visit.resume_at = if watching && visit.next < visit.plan.stops.len() {
            now
        } else {
            now + 1.
        };
        return;
    }
    if stop.sit {
        if target.level == here.level && exp.world.rest_on_bed(target.point) {
            return;
        }
    } else if here.level != target.level {
        let matches = exp.world.active_interior().is_some_and(|p| {
            p.stairs.iter().any(|s| {
                (s.lower == here && s.upper == target) || (s.upper == here && s.lower == target)
            })
        });
        if !matches {
            eprintln!("No paired stair from {here:?} to {target:?}");
            exit.write(AppExit::error());
            return;
        }
        if begin_stair(&mut exp, target.level > here.level) {
            let event = json!({"event":"stairs","from":here,"to":target,"time":visit.elapsed});
            visit.events.push(event);
            return;
        }
        // A person can briefly occupy the paired landing. Retry on the live clock.
    } else if take_walking_step(&mut visit, &mut exp, here, target) {
        return;
    }
    let now = visit.elapsed;
    if now - *visit.stalled.get_or_insert(now) > 15. {
        let snapshot = json!({"player":here,"target":target,"stop":visit.plan.stops[visit.next].name,
            "tick":exp.world.inhabitant_tick(),"people":exp.world.inhabitants(),"trail":visit.trail});
        if let Err(err) = fs::write(
            exp.capture_dir.join("blocked-route.json"),
            snapshot.to_string(),
        ) {
            eprintln!("Cannot save route diagnostics: {err}");
        }
        match exp.world.to_json() {
            Ok(save) => {
                if let Err(err) = fs::write(exp.capture_dir.join("blocked-save.json"), save) {
                    eprintln!("Cannot write blocked checkpoint: {err}");
                }
            }
            Err(err) => eprintln!("Cannot serialize blocked checkpoint: {err}"),
        }
        eprintln!(
            "No usable route from {here:?} to stop {} at {target:?}",
            visit.plan.stops[visit.next].name
        );
        exit.write(AppExit::error());
    }
    visit.resume_at = now + 0.6;
}

fn take_walking_step(
    visit: &mut Itinerary,
    exp: &mut Expedition,
    here: Position,
    target: Position,
) -> bool {
    if exp.world.flying() {
        return false;
    }
    if visit.path.is_empty() {
        visit.path = route_to(&exp.world, target.point).unwrap_or_default();
    }
    if let Some(&to) = visit.path.front() {
        if manhattan(here.point, to) == 1 && exp.world.can_step_between(here.point, to) {
            exp.path.push_back(to);
            visit.path.pop_front();
            return true;
        }
        let door = Position {
            point: to,
            level: here.level,
        };
        if exp.world.interaction_feature_between(here.point, to) == Some(Feature::Door)
            && !exp.world.edge_door_open(here.point, to, here.level)
            && !exp.world.door_open_at(door)
        {
            let key = exp.world.door_locked_at(door) && exp.world.hotel_key_opens(door, here.point);
            if interact(exp, to) == ActionResult::DoorOpened {
                let mut event =
                    json!({"event":"open","from":here,"toward":to,"time":visit.elapsed});
                if key {
                    visit.hotel_keys_used.insert(door);
                    event["hotel_key"] = json!(door);
                }
                visit.events.push(event);
                visit.resume_at = visit.elapsed + 0.22;
                return true;
            }
        }
        visit.path.clear();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_observations_keep_the_flat_route_format_and_exclusivity() {
        let p = json!({"x": -12, "y": 4});
        let mut stop = json!({"name": "field", "at": {"point":p, "level":0}});
        let read = |s: &Value| serde_json::from_value::<Stop>(s.clone()).expect("valid stop");
        assert_eq!(read(&stop).watches(), 0);
        stop["subway_transfer"] = json!({"station":p});
        let sign = read(&stop);
        assert_eq!(sign.watches(), 1);
        assert!(sign.frames.settling(0.8));
        assert!(!sign.frames.settling(0.85));
        assert!(!sign.frames.can_move_player());
        stop["bus"] = json!({"line":p, "index":1, "stage":"board"});
        assert_eq!(read(&stop).watches(), 2);
        stop.as_object_mut()
            .expect("stop")
            .remove("subway_transfer");
        let ride = read(&stop);
        assert!(ride.frames.can_move_player());
        assert!(!ride.frames.settling(0.0));
        stop["bus"]["stage"] = json!("invalid");
        assert!(serde_json::from_value::<Stop>(stop).is_err());
    }
}
