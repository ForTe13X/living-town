//! Drive the ordinary walking, door and inventory actions during an optional recorded visit.
use super::*;
use sandbox_world::stock::ItemKind;
use worldgen::Terrain;
use worldgen::storeys::{FloorCellKind, StoreyPosition};

#[path = "walk/mill.rs"]
mod mill;
#[path = "walk/office.rs"]
mod office;
#[path = "walk/town.rs"]
mod town;
#[path = "walk/works.rs"]
mod works;

#[derive(Resource)]
pub(super) struct Walk {
    duration: f32,
    elapsed: f32,
    next_action: f32,
    start: Option<Point>,
    trail: Vec<StoreyPosition>,
    actions: Vec<Value>,
    visited: Vec<Point>,
    town: town::Visit,
    route: VecDeque<Point>,
    held: Option<(StoreyPosition, ItemKind)>,
    visits: usize,
    deposit: Option<ItemKind>,
    deposited: bool,
    examined_field: bool,
    watched: bool,
    shot_until: f32,
    sampled: Option<u64>,
    people: Vec<Value>,
    machine_stops: Vec<Point>,
    mill_stage: Option<mill::Stage>,
    works_door: Option<Point>,
    receiver_step: Option<usize>,
    climbed: bool,
    left: bool,
    locked_overview_zoom: Option<f32>,
}

impl Walk {
    pub(super) fn new(seconds: u32) -> Self {
        Self {
            duration: seconds as f32,
            elapsed: 0.0,
            next_action: 0.9,
            start: None,
            trail: Vec::new(),
            actions: Vec::new(),
            visited: Vec::new(),
            town: town::Visit::default(),
            route: VecDeque::new(),
            held: None,
            visits: 0,
            deposit: None,
            deposited: false,
            examined_field: false,
            watched: false,
            shot_until: 0.0,
            sampled: None,
            people: Vec::new(),
            machine_stops: Vec::new(),
            mill_stage: None,
            works_door: None,
            receiver_step: None,
            climbed: false,
            left: false,
            locked_overview_zoom: None,
        }
    }
    pub(super) fn finished(&self) -> bool {
        self.elapsed >= self.duration
    }
    pub(super) fn write_report(&self, folder: &Path) -> Result<(), String> {
        let steps = self
            .trail
            .windows(2)
            .filter(|s| s[0].level == s[1].level && manhattan(s[0].point, s[1].point) == 1)
            .count();
        let flights = self
            .trail
            .windows(2)
            .filter(|s| s[0].level != s[1].level)
            .count();
        let report = json!({"duration":self.elapsed, "visits":self.visits,
            "cardinalSteps":steps, "storeyTransitions":flights, "signedTrail":self.trail,
            "trail":self.trail.iter().map(|s|s.point).collect::<Vec<_>>(), "events":self.actions,"people":self.people});
        fs::write(
            folder.join("walkthrough.json"),
            serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
    fn log(&mut self, label: &str, details: Value) {
        self.actions
            .push(json!({"time":self.elapsed, "action":label, "details":details}));
    }
}

pub(super) fn drive(
    mut walk: ResMut<Walk>,
    time: Res<Time>,
    mut exp: ResMut<Expedition>,
    routine: Option<Res<super::daily_showcase::RoutineShowcase>>,
    watch: Option<ResMut<crate::town_visit::ShiftWatch>>,
    home: Option<Res<crate::town_visit::HomeVisit>>,
    locomotion: Option<Res<crate::ExplorerLocomotion>>,
) {
    if walk.finished() {
        return;
    }
    if walk.elapsed == 0.0 && exp.zoom >= 1.4 {
        walk.locked_overview_zoom = Some(exp.zoom);
    }
    walk.elapsed += time.delta_secs();
    if let Some(mut watch) = watch {
        let world = &exp.world;
        if walk.trail.is_empty() {
            walk.trail.push(StoreyPosition {
                point: world.player(),
                level: world.player_level(),
            });
        }
        if !watch.ended {
            if let Some(job) = watch.job {
                if world.agent_work_session(job.worker).is_none_or(|active| {
                    active.post != job.post
                        || active.site != job.site
                        || active.remaining_ticks > job.remaining_ticks
                }) {
                    walk.log("resident_clock_out", town::workshop_status(world, job));
                    watch.ended = true;
                }
            } else if let Some(job) = crate::town_visit::shift_subject(world) {
                walk.log("resident_clock_in", town::workshop_status(world, job));
                watch.job = Some(job);
                walk.visits += 1;
            }
        }
        return;
    }
    if let Some(home) = home
        && walk.trail.is_empty()
    {
        walk.town.start_home(&exp.world, *home);
    }
    let locked_zoom = walk.locked_overview_zoom;
    let approaching = locomotion
        .as_deref()
        .and_then(|l| l.passage)
        .is_some_and(|s| s.approaching(exp.world.player(), time.elapsed_secs_f64()));
    drive_inner(&mut walk, &mut exp, routine.as_deref(), approaching);
    if let Some(z) = locked_zoom {
        exp.zoom = z;
        exp.camera_focus = None;
        exp.studio_camera_offset = None;
    }
}

fn drive_inner(
    walk: &mut Walk,
    exp: &mut Expedition,
    routine: Option<&super::daily_showcase::RoutineShowcase>,
    approaching: bool,
) {
    let p = exp.world.player();
    let at = StoreyPosition {
        point: p,
        level: exp.world.player_level(),
    };
    if walk.trail.last() != Some(&at) {
        walk.trail.push(at);
        town::observe_step(walk);
    }
    if routine.is_some() {
        return;
    }
    let tick = exp.world.inhabitant_tick();
    if walk.sampled != Some(tick) {
        walk.sampled = Some(tick);
        let people = exp.world.inhabitants();
        let home = household_sample(&exp.world);
        let lower = if exp.world.player_level() > 0 {
            exp.world.mill_floor_workers()
        } else {
            Vec::new()
        };
        if !people.is_empty() || !lower.is_empty() || !home.is_empty() {
            if !walk.town.visiting_home()
                && walk.shot_until == 0.0
                && let Some(person) = people.iter().find(|r| {
                    r.social
                        .as_ref()
                        .is_some_and(|m| m.last_greeting_tick == tick)
                        && r.is_greeting(tick)
                        && manhattan(p, r.at.point) <= 10
                })
                && let Some(other) = people
                    .iter()
                    .find(|r| person.social.as_ref().is_some_and(|m| m.person_id == r.id))
            {
                let origin = ground(exp.render_origin);
                exp.camera_focus = Some(
                    ground(person.at.point).midpoint(ground(other.at.point)) - origin
                        + Vec3::Y * (explorer_elevation(&exp.world) + 0.75),
                );
                exp.studio_camera_offset = Some(CAMERA_OFFSET);
                exp.zoom = 0.40;
                walk.shot_until = walk.elapsed + 1.8;
                walk.next_action = walk.shot_until;
                walk.log(
                    "greeting",
                    json!({"a":person.name,"b":other.name,"at":person.at,"tick":tick}),
                );
            }
            let elapsed = walk.elapsed;
            let mut sample = json!({
                "time":elapsed, "tick":tick, "player":p, "workers":people,
                "production":exp.world.production_totals(),
                "incoming":exp.world.produce_in_transit(), "received":exp.world.produce_received(),
                "outgoing":exp.world.freight_in_transit(), "delivered":exp.world.freight_delivered()
            });
            if !lower.is_empty() {
                sample["production_floor_workers"] = json!(lower);
            }
            if !home.is_empty() {
                sample["housemates"] = json!(home);
            }
            walk.people.push(sample);
        }
    }
    if walk.shot_until > 0.0 && walk.elapsed >= walk.shot_until {
        exp.camera_focus = None;
        exp.studio_camera_offset = None;
        walk.shot_until = 0.0;
    }
    // Queue the next walking step freely. Issue a new request only
    // once the player has arrived and transferred their weight.
    if walk.elapsed < walk.next_action
        || !exp.path.is_empty()
        || (approaching && walk.route.is_empty())
    {
        return;
    }
    if !walk.town.visiting_home()
        && walk.start.is_none()
        && exp.world.television_in_reach().is_some()
    {
        walk.receiver_step = Some(0);
    }
    let start = *walk.start.get_or_insert(p);
    if let Some(index) = walk.receiver_step {
        use sandbox_world::television::TelevisionControl::*;
        // Stop at the set where this visit began. These use the same actions as the keyboard.
        let sequence = [Power, NextChannel, SetVolume(0.6), NextChannel, Power];
        if let Some(&control) = sequence.get(index) {
            let at = exp.world.television_in_reach();
            let state = crate::television::operate(exp, control);
            walk.log(
                "television",
                json!({"at":at, "control":format!("{control:?}"), "state":state, "tick":tick}),
            );
            walk.next_action = walk.elapsed + 2.2;
            walk.receiver_step = Some(index + 1);
        }
        return;
    }
    if !walk.town.visiting_home() && !walk.examined_field {
        walk.examined_field = true;
        if let Some(load) = exp
            .world
            .produce_in_transit()
            .iter()
            .copied()
            .find(|load| load.plot.cells().any(|cell| manhattan(cell, p) <= 1))
            && let Some(item) = exp.world.harvest_nearby()
        {
            if exp.zoom <= crate::OVERVIEW_ZOOM {
                exp.zoom = 0.51;
            }
            walk.log(
                "harvest",
                json!({"item":item,"remaining":exp.world.plot_remaining(load.plot),
                "waybill":load,"at":p}),
            );
            walk.next_action = walk.elapsed + 2.6;
            return;
        }
    }
    if let Some((at, item)) = walk.held.take() {
        let returned = exp.world.put_item(at, item);
        walk.log("return", json!({"item":item, "at":at, "accepted":returned}));
        walk.next_action = walk.elapsed + 0.65;
        return;
    }
    if let Some(&to) = walk.route.front() {
        if exp.world.can_step_between(p, to) {
            exp.path.push_back(to);
            walk.route.pop_front();
            walk.next_action = walk.elapsed + 0.31;
            return;
        }
        if exp.world.interaction_feature_between(p, to) == Some(Feature::Door)
            && interact(exp, to) == ActionResult::DoorOpened
        {
            walk.log("open", json!({"from":p,"to":to}));
            walk.next_action = walk.elapsed + 0.5;
            return;
        }
        walk.route.clear();
    }
    if town::visit(walk, exp) || works::visit(walk, exp) || mill::visit(walk, exp) {
        return;
    }
    let venue = exp
        .world
        .active_building_plan()
        .and_then(|b| b.civic_venue());
    if venue == Some(worldgen::regional::CivicVenue::Bank) && bank_business(walk, exp) {
        return;
    }
    if venue == Some(worldgen::regional::CivicVenue::Cinema) && watch_screen(walk, exp) {
        return;
    }
    if let Some(bin) = exp.world.nearby_stock()
        && !walk.visited.contains(&bin.at.point)
        && let Some(row) = bin.stacks.first()
        && exp.world.take_item(bin.at, row.item)
    {
        walk.visited.push(bin.at.point);
        walk.held = Some((bin.at, row.item));
        walk.log(
            "take",
            json!({"at":bin.at,"room":format!("{:?}",bin.room),"role":format!("{:?}",bin.role),"item":row.item}),
        );
        walk.next_action = walk.elapsed + 1.1;
        return;
    }
    let level = exp.world.player_level();
    let indoor = exp.world.active_interior().is_some();
    exp.zoom = match (indoor, walk.visits.is_multiple_of(3)) {
        (true, true) => 0.68,
        (true, false) => 0.49,
        (false, true) => 1.04,
        (false, false) => 0.70,
    };
    if frame_machines(walk, exp) {
        return;
    }
    if walk.elapsed > walk.duration * 0.34
        && !walk.climbed
        && let Some(stairs) = exp.world.active_interior()
        && let Some(flight) = stairs
            .stairs
            .iter()
            .filter(|s| s.lower.level == level)
            .min_by_key(|s| manhattan(s.lower.point, p))
    {
        let landing = flight.lower.point;
        if p == landing && begin_stair(exp, true) {
            walk.climbed = true;
            walk.visited.clear();
            walk.log("ascend", json!({"from":p,"level":level}));
            walk.next_action = walk.elapsed + 1.2;
            return;
        }
        if !walk.visited.contains(&landing)
            && let Some(path) = route_crossings(p, landing, false, |a, b| {
                exp.world.can_step_between(a, b)
                    || exp.world.interaction_feature_between(a, b) == Some(Feature::Door)
            })
            && !path.is_empty()
        {
            walk.route = path;
            walk.visited.push(landing);
            return;
        }
    }
    if !walk.left
        && level == 0
        && walk.elapsed > walk.duration * 0.66
        && let Some(plan) = exp.world.active_building_plan()
    {
        let door = plan.door;
        let outside = [(-1, 0), (0, -1), (1, 0), (0, 1)]
            .into_iter()
            .map(|(dx, dy)| offset(door, dx, dy))
            .find(|q| {
                exp.world.tile(*q).terrain != Terrain::Floor
                    && exp.world.is_walkable(*q)
                    && exp.world.worldgen().building_id_at(*q).is_none()
            });
        if let Some(q) = outside
            && let Some(path) = route_crossings(p, q, false, |a, b| {
                exp.world.can_step_between(a, b)
                    || exp.world.interaction_feature_between(a, b) == Some(Feature::Door)
            })
            && !path.is_empty()
        {
            walk.left = true;
            walk.start = Some(q);
            walk.route = path;
            walk.log("head outside", json!({"door":door,"destination":q}));
            return;
        }
    }
    let indoors = exp
        .world
        .active_interior()
        .and_then(|floor| floor.floor(exp.world.player_level()));
    let route = if let Some(floor) = indoors {
        let mut targets = Vec::new();
        for bin in exp.world.active_stock() {
            if !walk.visited.contains(&bin.at.point) {
                targets.push((bin.at.point, true));
            }
        }
        for cell in &floor.cells {
            if matches!(cell.kind, FloorCellKind::Room(_)) && !walk.visited.contains(&cell.point) {
                targets.push((cell.point, false));
            }
        }
        // Aim for useful fixtures first. Separate successive stops within the floor
        // and avoid circling one aisle once its contents have been inspected.
        targets.sort_by_key(|&(q, stock)| {
            let clearance = walk
                .visited
                .iter()
                .map(|prev| manhattan(*prev, q))
                .min()
                .unwrap_or(30);
            (
                std::cmp::Reverse(stock),
                std::cmp::Reverse(clearance.min(16)),
                manhattan(p, q).abs_diff(12),
                q,
            )
        });
        let pass = |a, b| {
            floor.cell(b).is_some()
                && (exp.world.can_step_between(a, b)
                    || exp.world.interaction_feature_between(a, b) == Some(Feature::Door))
        };
        let mut chosen = None;
        for (target, adjacent) in targets.into_iter().take(75) {
            if let Some(path) = route_crossings(p, target, adjacent, pass)
                && path.len() >= 2
            {
                chosen = Some((target, path, adjacent));
                break;
            }
        }
        chosen
    } else if let sandbox_world::WorldSource::Region(region) = exp.world.worldgen()
        && let Some(park) = region.neighborhood_park_at(start)
    {
        let mut places = vec![(park.entrances[0], false)];
        places.extend(park.frontages.iter().map(|&door| (door, true)));
        places.push((park.entrances[1], false));
        places.push((park.center, false));
        (0..places.len()).find_map(|i| {
            let (q, adjacent) = places[(walk.visits + i) % places.len()];
            let path = route(&exp.world, q, adjacent)?;
            (path.len() >= 2).then_some((q, path, false))
        })
    } else if exp.world.vehicle_cutaway_target().is_some() {
        // Keep boarded/inspected cutaway vehicles anchored to their lane, bay, or transit route
        // instead of dragging them laterally along outdoor pedestrian fallback legs.
        None
    } else {
        let legs = [
            (10, 5),
            (2, 14),
            (-9, 8),
            (-13, -3),
            (-3, -12),
            (9, -8),
            (17, -3),
        ];
        (0..legs.len()).find_map(|i| {
            let (dx, dy) = legs[(walk.visits + i) % legs.len()];
            let q = offset(start, dx, dy);
            let path = route(&exp.world, q, false)?;
            (path.len() >= 3).then_some((q, path, false))
        })
    };
    if let Some((to, path, fixture)) = route {
        let private_room = indoors.and_then(|f| f.cell(to)).map(|c| format!("{:?}", c));
        walk.log("walk",json!({"from":p,"toward":to,"level":exp.world.player_level(),"fixture":fixture,"room":private_room,"steps":path.len()}));
        if !fixture {
            walk.visited.push(to);
        }
        walk.route = path;
        walk.visits += 1;
        walk.next_action = walk.elapsed + 0.5;
    } else {
        walk.visited.clear();
        walk.next_action = walk.elapsed + 0.8;
    }
}

/// Approach controls on the service aisle and keep the operator and equipment in shot.
/// The renderer and worker clock own spindle movement, carried items and production.
fn frame_machines(walk: &mut Walk, exp: &mut Expedition) -> bool {
    if exp.world.player_level() != 0 || walk.elapsed > walk.duration * 0.8 {
        return false;
    }
    let Some(site) = exp
        .world
        .active_building_plan()
        .and_then(|b| exp.world.industrial_site_at(b.id))
        .filter(|s| s.factory.is_some())
    else {
        return false;
    };
    let p = exp.world.player();
    let mut machines: Vec<_> = site
        .machines()
        .filter(|m| !walk.machine_stops.contains(&m.anchor))
        .collect();
    machines.sort_by_key(|m| manhattan(p, m.operator));
    for machine in machines {
        let near = manhattan(p, machine.operator);
        if near <= 2 {
            let people = exp
                .world
                .inhabitants()
                .into_iter()
                .filter(|r| manhattan(r.at.point, machine.operator) <= 5)
                .map(|r| json!({"id":r.id,"activity":r.activity,"carrying":r.carrying}))
                .collect::<Vec<_>>();
            exp.zoom = 0.43;
            let origin = ground(exp.render_origin);
            exp.camera_focus = Some(
                ground(machine.operator).midpoint(ground(machine.anchor)) - origin + Vec3::Y * 0.8,
            );
            exp.studio_camera_offset = Some(CAMERA_OFFSET);
            walk.shot_until = walk.elapsed + 3.0;
            walk.machine_stops.push(machine.anchor);
            walk.log("machine",json!({"kind":format!("{:?}",machine.kind),"at":machine.anchor,"nearby_workers":people}));
            walk.next_action = walk.elapsed + 3.0;
            return true;
        }
        if let Some(path) = route_crossings(p, machine.operator, true, |a, b| {
            exp.world.can_step_between(a, b)
                || exp.world.interaction_feature_between(a, b) == Some(Feature::Door)
        }) && !path.is_empty()
        {
            walk.route = path;
            exp.zoom = 0.54;
            walk.next_action = walk.elapsed + 0.2;
            return true;
        }
    }
    false
}

fn through_doors(world: &Sandbox, to: Point, adjacent: bool) -> Option<VecDeque<Point>> {
    route_crossings(world.player(), to, adjacent, |a, b| {
        world.can_step_between(a, b)
            || world.interaction_feature_between(a, b) == Some(Feature::Door)
    })
}

fn bank_business(walk: &mut Walk, exp: &mut Expedition) -> bool {
    use worldgen::PropRole;
    if walk.deposited {
        return false;
    }
    if let Some(item) = walk.deposit {
        if let Some(drawer) = exp
            .world
            .stock_within_reach()
            .into_iter()
            .find(|s| s.role == PropRole::DepositBox)
            && exp.world.put_item(drawer.at, item)
        {
            walk.deposited = true;
            walk.deposit = None;
            walk.log(
                "bank deposit",
                json!({"item":item,"at":drawer.at,"role":"DepositBox"}),
            );
            exp.zoom = 0.41;
            walk.next_action = walk.elapsed + 2.3;
            return true;
        }
        let mut drawers = exp
            .world
            .active_stock()
            .into_iter()
            .filter(|b| b.role == PropRole::DepositBox)
            .collect::<Vec<_>>();
        drawers.sort_by_key(|s| manhattan(exp.world.player(), s.at.point));
        for drawer in drawers {
            let dir = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(drawer.facing)];
            let stand = offset(drawer.at.point, dir.0, dir.1);
            if let Some(path) = through_doors(&exp.world, stand, false)
                && !path.is_empty()
            {
                walk.route = path;
                return true;
            }
        }
    } else if let Some(bin) = exp.world.nearby_stock()
        && bin.role != PropRole::DepositBox
        && let Some(row) = bin.stacks.first()
        && exp.world.take_item(bin.at, row.item)
    {
        walk.deposit = Some(row.item);
        walk.visited.push(bin.at.point);
        walk.log(
            "bank collection",
            json!({"item":row.item,"at":bin.at,"role":format!("{:?}",bin.role)}),
        );
        exp.zoom = 0.46;
        walk.next_action = walk.elapsed + 1.8;
        return true;
    }
    false
}

fn watch_screen(walk: &mut Walk, exp: &mut Expedition) -> bool {
    if walk.watched || walk.elapsed < 3.0 {
        return false;
    }
    let Some(s) = exp.world.active_building_plan().and_then(|b| {
        b.props
            .iter()
            .find(|s| s.role == worldgen::PropRole::CinemaScreen)
    }) else {
        return false;
    };
    let at = s.point;
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(s.facing)];
    let aud = offset(at, dx * 4, dy * 4);
    if manhattan(exp.world.player(), aud) > 1 {
        for q in [aud, offset(aud, dy, -dx), offset(aud, -dy, dx)] {
            if let Some(path) = through_doors(&exp.world, q, false)
                && !path.is_empty()
            {
                walk.route = path;
                return true;
            }
        }
        return false;
    }
    let normal = Vec3::new(dx as f32, 0., dy as f32);
    exp.camera_focus = Some(ground(at) - ground(exp.render_origin) + normal * 1.4 + Vec3::Y * 1.5);
    exp.studio_camera_offset =
        Some(normal * 17.0 + Vec3::Y * 7.5 + Vec3::new(dy as f32, 0., -dx as f32) * 3.5);
    exp.zoom = 0.46;
    walk.watched = true;
    walk.next_action = walk.elapsed + 12.0;
    walk.shot_until = walk.next_action;
    walk.log(
        "watch projection",
        json!({"at":at,"audience_position":exp.world.player(),"seconds":12}),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::WashVisit;
    use crate::assembly_view::{StationTask, station_pose};
    use bevy::prelude::Vec3Swizzles;

    // Use the very same route, prompts, interaction and retry as a recorded
    // walk. Only the frame clock and application of queued input are headless.
    fn walk_home(
        exp: &mut Expedition,
        visit: WashVisit,
        mut observe: impl FnMut(&Expedition, Point),
    ) -> Walk {
        let mut walk = Walk::new(60);
        walk.town
            .start_home(&exp.world, crate::town_visit::HomeVisit::Wash(visit));
        let dt = 1. / 30.;
        for _ in 0..1_800 {
            walk.elapsed += dt;
            let from = exp.world.player();
            drive_inner(&mut walk, exp, None, false);
            if let Some(next) = exp.path.pop_front() {
                assert!(exp.world.step(next.x - from.x, next.y - from.y));
            }
            observe(exp, from);
            if walk
                .actions
                .last()
                .is_some_and(|a| a["action"] == "home_return")
            {
                break;
            }
            exp.world
                .advance_time(std::time::Duration::from_secs_f32(dt));
        }
        assert_eq!(walk.visits, 1, "{:?}", walk.actions);
        assert!(walk.receiver_step.is_none());
        assert!(
            walk.actions
                .iter()
                .any(|a| a["action"] == "fixture" && a["details"]["accepted"] == true)
        );
        assert_eq!(walk.actions.last().unwrap()["action"], "home_return");
        walk
    }

    #[test]
    fn a_television_beside_the_departure_does_not_take_over_a_home_itinerary() {
        let args =
            "--region --visit grid-shower --seed 99173 --kit survey --hour 7 --weather clear";
        let options =
            crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
        let mut exp = crate::build_ordinary_expedition(&options).unwrap();
        let w = &exp.world;
        assert!(w.television_in_reach().is_some());
        let start = w.player();
        let walk = walk_home(&mut exp, WashVisit::Shower, |_, _| {});
        assert_eq!(exp.world.player(), start);
        assert!(walk.trail.len() > 2);
    }

    #[test]
    fn a_visitor_walks_to_a_basin_uses_its_soap_and_can_walk_home() {
        for (seed, atlas) in [(42, ""), (99173, "--classic-atlas"), (573114, "")] {
            let args = format!(
                "--region --residents 600 --visit grid-public-basin --seed {seed} --hour 12 --weather clear {atlas}"
            );
            let options =
                crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp = crate::build_ordinary_expedition(&options).expect("occupied town");
            let w = &exp.world;
            let id = w.active_protagonist_id();
            let start = w.agent_position(id);
            let visit = WashVisit::PublicBasin;
            let stop = visit.stops(w, id).unwrap()[0];
            assert_ne!(w.household_of(id).unwrap().building, stop.site);
            assert!(w.resident_at_home(id, start));
            assert_ne!(stop.standing, stop.at);
            let path = w.local_actor_path(id, stop.standing.point).unwrap();
            assert_eq!(path.last(), Some(&stop.standing.point));

            let mut previous = None;
            let mut supplies = None;
            let mut finished = false;
            let walk = walk_home(&mut exp, visit, |exp, from| {
                let w = &exp.world;
                if w.player() != from {
                    let to = w.player();
                    let end = crate::explorer_position(w) - crate::ground(exp.render_origin);
                    let start = crate::ground(from) - crate::ground(to);
                    for i in 0..=6 {
                        let actor = end + start * (1. - i as f32 / 6.);
                        let eye = crate::room_camera::occupied(exp, actor, previous, None)
                            .unwrap_or_else(|| panic!("missing view {from:?} to {to:?} at {i}"));
                        let arm = (actor - eye.translation).xz().length();
                        assert!(
                            arm >= 0.62,
                            "{from:?} to {to:?} at {i} actor {actor:?} eye {eye:?}"
                        );
                        previous = Some((eye.translation, 0.16));
                    }
                }
                if let Some(task) = w.agent_fixture_use(id) {
                    assert_eq!(w.agent_position(id), stop.standing);
                    assert_eq!((task.site, task.at), (stop.site, stop.at));
                    if supplies.is_none() {
                        assert!(!w.resident_at_home(id, stop.standing));
                        assert_eq!(
                            station_pose(w).expect("visitor pose").task,
                            StationTask::Basin
                        );
                        let stock = w.venue_toiletry_units(stop.site);
                        assert!(stock.1 > 0);
                        supplies = Some(stock);
                    }
                    assert_eq!(Some(w.venue_toiletry_units(stop.site)), supplies);
                } else if let Some((paper, soap)) = supplies.take() {
                    assert!(station_pose(w).is_none());
                    assert_eq!(w.venue_toiletry_units(stop.site), (paper, soap - 1));
                    finished = true;
                }
            });
            assert!(
                finished
                    && walk
                        .actions
                        .iter()
                        .any(|a| a["action"] == "fixture" && a["details"]["action"] == "Vanity")
            );
            assert_eq!(exp.world.agent_position(id), start);
            assert!(exp.world.resident_at_home(id, start));
        }
    }
}
