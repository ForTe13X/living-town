//! Walk two newly admitted v37 neighborhoods and equal-length rural road controls.
//! Usage: fringe_envelope_walk SEED [CHECKPOINT_DIRECTORY], or --resume SAVE.
//! Timings include synchronous core chunk generation and eviction. They exclude renderer work.
use sandbox_world::{ActionResult, Sandbox};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    fs,
    path::Path,
    time::Instant,
};
use worldgen::{
    BuildingKind, Feature, Point, Terrain,
    region::SettlementKind,
    regional::{
        FRINGE_ENVELOPE_REGION_GENERATOR_VERSION as PILOT, RegionalWorld, SettlementTract,
        TractParcelKind,
    },
};

const BUDGET: usize = 3;

#[derive(Clone)]
struct Route {
    points: Vec<Point>,
    // Destination index, building door, and the state of the door after reaching it.
    doors: BTreeMap<usize, (Point, bool)>,
    buildings: BTreeMap<usize, BuildingKind>,
}

fn xy(p: Point) -> [i32; 2] {
    [p.x, p.y]
}
fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

impl Route {
    fn straight(&mut self, goal: Point) {
        let mut p = *self.points.last().unwrap();
        assert!(p.x == goal.x || p.y == goal.y);
        while p != goal {
            p = Point::new(p.x + (goal.x - p.x).signum(), p.y + (goal.y - p.y).signum());
            self.points.push(p);
        }
    }
    fn visit(site: &SettlementTract) -> Self {
        let old = site.road_approach();
        let mut route = Self {
            points: old[old.len().saturating_sub(25)..].to_vec(),
            doors: BTreeMap::new(),
            buildings: BTreeMap::new(),
        };
        let street = site.street_centerline();
        let mut entries: Vec<_> = site
            .parcels
            .iter()
            .map(|p| {
                let along = street
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, q)| distance(**q, p.approach))
                    .unwrap()
                    .0;
                (along, p)
            })
            .collect();
        entries.sort_by_key(|(along, p)| (*along, p.approach));
        for (along, parcel) in entries {
            let turn = street[along];
            route.straight(turn);
            route.straight(parcel.approach);
            if let Some(plan) = parcel.plan() {
                let door = plan.door;
                let inside = Point::new(door.x + parcel.forward[0], door.y + parcel.forward[1]);
                assert_eq!(distance(parcel.approach, door), 1);
                assert!(
                    plan.room_tiles.iter().any(|(p, _)| *p == inside)
                        && !plan.props.iter().any(|p| p.point == inside)
                );
                let index = route.points.len();
                route.doors.insert(index, (door, true)); // open from the public walk
                route.straight(door);
                route.straight(inside);
                route.buildings.insert(index + 1, plan.kind);
                route.doors.insert(index + 1, (door, false)); // close from inside
                route.doors.insert(index + 2, (door, true)); // reopen to leave
                route.straight(door);
                route.straight(parcel.approach);
                route.doors.insert(index + 3, (door, false));
            }
            route.straight(turn);
        }
        route.straight(*street.last().unwrap());
        assert!(route.points.windows(2).all(|p| distance(p[0], p[1]) == 1));
        route
    }
}

fn rural_road(
    world: &RegionalWorld,
    site: &SettlementTract,
    count: usize,
) -> Option<(Route, [u32; 2])> {
    let same = |a: u32, b: u32| [a, b] == site.road || [b, a] == site.road;
    let source = world.atlas().roads().iter().find(|r| same(r.from, r.to))?;
    let anchors: BTreeMap<_, _> = world
        .atlas()
        .settlements()
        .iter()
        .map(|a| (a.id, a.center))
        .collect();
    let mut candidates: Vec<_> = world
        .atlas()
        .roads()
        .iter()
        .filter(|r| r.class == source.class)
        .collect();
    candidates.sort_by_key(|r| {
        (
            !same(r.from, r.to),
            distance(anchors[&r.from], site.access),
            r.from,
            r.to,
        )
    });
    for road in candidates {
        let Some(path) = world.road_link_route(road.from, road.to) else {
            continue;
        };
        let mut streak = 0;
        for (i, &p) in path.iter().enumerate() {
            let rural = world
                .atlas()
                .sample(p)
                .is_some_and(|s| s.settlement.is_none() && !s.water);
            if rural && world.tile(p).terrain == Terrain::Road && world.building_id_at(p).is_none()
            {
                streak += 1;
            } else {
                streak = 0;
            }
            if streak == count {
                return Some((
                    Route {
                        points: path[i + 1 - count..=i].to_vec(),
                        doors: BTreeMap::new(),
                        buildings: BTreeMap::new(),
                    },
                    [road.from, road.to],
                ));
            }
        }
    }
    None
}

#[derive(Default)]
struct Times {
    all: Vec<u64>,
    loaded: Vec<u64>,
    step: Vec<u64>,
    loads: usize,
    evictions: usize,
    peak: usize,
    first: Option<Value>,
    entries: Vec<u64>,
}

fn micros(t: Instant) -> u64 {
    t.elapsed().as_micros() as u64
}
fn summary(mut times: Vec<u64>) -> Value {
    times.sort_unstable();
    if times.is_empty() {
        return Value::Null;
    }
    let n = times.len();
    json!({"n":n,"p50_us":times[n.div_ceil(2)-1],"p95_us":times[(95*n).div_ceil(100)-1],"max_us":times[n-1]})
}

fn walk(
    seed: u64,
    version: u32,
    route: &Route,
    ahead: bool,
    building_exists: bool,
    save_dir: Option<&Path>,
    name: &str,
) -> Value {
    let mut world = Sandbox::new_region_at_version(seed, version, route.points[0]).unwrap();
    assert!(world.resident().is_empty());
    let mut metrics = Times::default();
    let mut visited = BTreeSet::new();
    let mut swings = 0;
    let mut checkpoint = None;
    for (index, &p) in route.points.iter().enumerate() {
        let event = route.doors.get(&index).filter(|_| building_exists);
        if let Some(&(door, true)) = event {
            assert_eq!(world.interact(door), ActionResult::DoorOpened);
            swings += 1;
        }
        let previous_building = world.active_building_plan().map(|b| b.id);
        let step = Instant::now();
        if index > 0 {
            assert!(
                world.step(p.x - world.player().x, p.y - world.player().y),
                "blocked at {p:?} from {:?}, version {version}, {name}",
                world.player()
            );
        }
        let step_us = micros(step);
        if index > 0 {
            metrics.step.push(step_us);
        }
        if let Some(&(door, false)) = event {
            assert_eq!(world.interact(door), ActionResult::DoorClosed);
            assert!(!world.can_step_between(p, door));
            swings += 1;
        }
        let start = Instant::now();
        let delta = if ahead {
            let look = route.points[(index + 16).min(route.points.len() - 1)];
            world.update_stream_ahead(BUDGET, Some(look), None)
        } else {
            world.update_stream(BUDGET)
        };
        let stream_us = micros(start);
        assert!(delta.loaded.len() <= BUDGET);
        metrics.all.push(stream_us);
        if !delta.loaded.is_empty() {
            metrics.loaded.push(stream_us);
        }
        metrics.loads += delta.loaded.len();
        metrics.evictions += delta.removals.len();
        metrics.peak = metrics.peak.max(world.resident().len());
        visited.insert(p.chunk());
        if let Some(building) = world.active_building_plan()
            && previous_building != Some(building.id)
        {
            metrics.entries.push(step_us);
            if metrics.first.is_none() {
                metrics.first = Some(
                    json!({"inside":xy(p),"building":xy(building.id),"kind":format!("{:?}",building.kind),"step_us":step_us,"stream_us":stream_us,"chunks_loaded":delta.loaded.len(),"chunks_resident":world.resident().len()}),
                );
            }
        }
        if building_exists && let Some(&kind) = route.buildings.get(&index) {
            assert_eq!(world.active_building_kind(), Some(kind));
            if !ahead
                && checkpoint.is_none()
                && let Some(&(door, false)) = event
            {
                checkpoint = Some((p, Some(door), world.to_json().unwrap()));
            }
        }
    }
    if !ahead && checkpoint.is_none() {
        checkpoint = Some((world.player(), None, world.to_json().unwrap()));
    }
    if let Some((at, door, payload)) = checkpoint {
        let payload = if let Some(d) = save_dir {
            let file = d.join(format!("{seed}-v{version}-{name}.save.json"));
            fs::write(&file, &payload).unwrap();
            fs::read_to_string(file).unwrap()
        } else {
            payload
        };
        let mut resumed = Sandbox::from_json(&payload).unwrap();
        assert_eq!(resumed.generation_version(), version);
        assert_eq!(resumed.player(), at);
        assert_eq!(resumed.to_json().unwrap(), payload);
        if let Some(d) = door {
            assert!(!resumed.door_open(d) && !resumed.can_step_between(at, d));
            assert_eq!(resumed.interact(d), ActionResult::DoorOpened);
            assert!(resumed.can_step_between(at, d));
        }
    }
    json!({
        "version": version,
        "mode": if ahead {"ahead16"} else {"center"},
        "steps": route.points.len()-1,
        "chunk_crossings": route.points.windows(2).filter(|p|p[0].chunk()!=p[1].chunk()).count(),
        "distinct_player_chunks": visited.len(),
        "loaded": metrics.loads,
        "evicted": metrics.evictions,
        "max_resident": metrics.peak,
        "stream_all": summary(metrics.all),
        "stream_loading": summary(metrics.loaded),
        "step": summary(metrics.step),
        "first_interior": metrics.first,
        "interior_entry_steps": summary(metrics.entries),
        "door_swings": swings,
        "cold_restore": !ahead
    })
}

fn check_archive(old: &RegionalWorld, new: &RegionalWorld) -> Value {
    let mut donors = 0;
    let mut donor_cells = 0;
    let mut old_buildings = 0;
    let mut footprints = 0;
    for site in old.settlement_tracts() {
        assert_eq!(
            Some(site),
            new.settlement_tracts().iter().find(|s| s.id == site.id)
        );
        for parcel in &site.parcels {
            for p in parcel.donor_tiles() {
                assert_eq!(old.tract_donor_at(p), parcel.donor);
                assert_eq!(new.tract_donor_at(p), parcel.donor);
                assert_eq!(old.tile(p), new.tile(p));
                donor_cells += 1;
            }
            donors += usize::from(parcel.donor.is_some());
            if let Some(plan) = parcel.plan() {
                let streamed = |w: &RegionalWorld| {
                    w.buildings_in_chunk(plan.door.chunk())
                        .into_iter()
                        .find(|s| s.id == plan.id)
                };
                assert_eq!(streamed(old), Some(plan.clone()));
                assert_eq!(streamed(new), Some(plan.clone()));
                footprints += plan.tiles.len();
                old_buildings += 1;
            }
        }
    }
    assert_eq!(old.supply(), new.supply());
    json!({"prior_tracts":old.settlement_tracts().len(),"prior_streamed_buildings":old_buildings,"prior_footprint_cells":footprints,"prior_donor_properties":donors,"prior_donor_cells":donor_cells,"prior_objective_supply":xy(old.supply())})
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let arg = args.next().ok_or("give a region seed, or --resume SAVE")?;
    if arg == "--resume" {
        let file = args.next().ok_or("give a saved game path")?;
        let bytes = fs::read_to_string(&file)?;
        let world = Sandbox::from_json(&bytes)?;
        assert_eq!(world.to_json()?, bytes);
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "file":file,"version":world.generation_version(),"seed":world.seed(),
                "player":xy(world.player()),"level":world.player_level(),
                "active_building":world.active_building_plan().map(|b|xy(b.id)),
                "active_dwelling_count":world.active_building_plan().map(|b|b.dwellings.len()),
                "empty_stream_before_first_update":world.resident().is_empty(),
                "byte_identical_after_cold_start":true
            }))?
        );
        return Ok(());
    }
    let seed = arg.parse::<u64>()?;
    let directory = args.next().map(std::path::PathBuf::from);
    if let Some(d) = &directory {
        fs::create_dir_all(d)?;
    }
    let old = RegionalWorld::with_version(seed, PILOT - 1).ok_or("no prior region")?;
    let new = RegionalWorld::with_version(seed, PILOT).ok_or("no pilot region")?;
    let archive = check_archive(&old, &new);
    // The v36 control on the new ground has no door. Also restore a genuine,
    // formerly occupied v36 dwelling, with both its open and closed door states.
    let historic = old
        .settlement_tracts()
        .iter()
        .flat_map(|s| &s.parcels)
        .find(|p| p.donor.is_some())
        .ok_or("no inhabited historic tract")?;
    let mut archived = Sandbox::new_region_at_version(seed, PILOT - 1, historic.approach).unwrap();
    assert_eq!(archived.interact(historic.id), ActionResult::DoorOpened);
    assert!(archived.step(historic.forward[0], historic.forward[1]));
    assert!(archived.step(historic.forward[0], historic.forward[1]));
    assert_eq!(archived.active_building_kind(), Some(BuildingKind::House));
    for state in ["open", "closed"] {
        if state == "closed" {
            assert_eq!(archived.interact(historic.id), ActionResult::DoorClosed);
        }
        let bytes = archived.to_json()?;
        let bytes = if let Some(d) = &directory {
            let f = d.join(format!("{seed}-v{}-historic-{state}.save.json", PILOT - 1));
            fs::write(&f, &bytes)?;
            fs::read_to_string(f)?
        } else {
            bytes
        };
        let cold = Sandbox::from_json(&bytes)?;
        assert_eq!(cold.to_json()?, bytes);
        assert_eq!(cold.active_building_plan(), archived.active_building_plan());
        assert_eq!(cold.door_open(historic.id), state == "open");
        assert_eq!(cold.generation_version(), PILOT - 1);
    }
    let mut results = Vec::new();
    for site in new
        .settlement_tracts()
        .iter()
        .filter(|s| !old.settlement_tracts().iter().any(|prior| prior.id == s.id))
    {
        let name = match site.tier {
            SettlementKind::Metro => "metro",
            SettlementKind::Town => "town",
            _ => return Err("unexpected pilot tier".into()),
        };
        eprintln!(
            "v{PILOT} {seed} {name} tract {:?}, road mouth {:?}",
            site.id, site.access
        );
        let route = Route::visit(site);
        let (control, road) =
            rural_road(&new, site, route.points.len()).ok_or("no equal-length rural road")?;
        for &p in &control.points {
            assert_eq!(old.tile(p), new.tile(p));
            assert_eq!(old.building_id_at(p), new.building_id_at(p));
        }
        let mut homes = 0;
        let mut services = 0;
        let mut declared = 0;
        let mut footprint = 0;
        let mut caches = 0;
        for parcel in &site.parcels {
            assert!(parcel.donor.is_none());
            homes += usize::from(parcel.kind == TractParcelKind::Home);
            services += usize::from(parcel.kind == TractParcelKind::Service);
            if let Some(plan) = parcel.plan() {
                declared += 1;
                footprint += plan.tiles.len();
                assert_eq!(
                    plan.dwellings.len(),
                    usize::from(parcel.kind == TractParcelKind::Home)
                );
                for &p in &plan.tiles {
                    assert!(old.building_id_at(p).is_none());
                    assert_eq!(new.building_id_at(p), Some(plan.id));
                }
            }
        }
        for (p, _) in site.tiles() {
            assert!(old.tile(p).walkable() && old.tile(p).feature.is_none());
            caches += usize::from(new.tile(p).feature == Some(Feature::Supply));
        }
        let mut visits = Vec::new();
        for (label, r, inhabited) in [(name, &route, true), ("rural", &control, false)] {
            let mut runs = Vec::new();
            let label = format!("{name}-{label}");
            for v in [PILOT - 1, PILOT] {
                for look in [false, true] {
                    runs.push(walk(
                        seed,
                        v,
                        r,
                        look,
                        inhabited && v == PILOT,
                        directory.as_deref(),
                        &label,
                    ));
                }
            }
            visits.push(json!({"route":label,"start":xy(r.points[0]),"end":xy(*r.points.last().unwrap()),"runs":runs}));
        }
        results.push(json!({
            "tier":name, "site":xy(site.id), "mouth":xy(site.access),
            "road":site.road, "rural_control_road":road,
            "dwellings":homes, "service":services, "building_cells":footprint,
            "plan_supply_coordinates":declared, "emitted_supply_features":caches,
            "visits":visits
        }));
    }
    let report = json!({
        "seed":seed, "versions":[PILOT-1,PILOT], "budget":BUDGET, "lookahead_steps":16,
        "timing":"One synchronous streaming call per physical 1m step including start, no wall-clock deadline. Microsecond host wall time. No rendering, IO, route search, region construction, or restore in these timed calls.",
        "archive":archive, "historic_door_open_and_closed_cold_restores":xy(historic.id),
        "pilot":results
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
