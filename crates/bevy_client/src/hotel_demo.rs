//! Native tour built from the same hotel floors, thresholds and flights used in ordinary play.
use super::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::SystemTime,
};
use worldgen::{
    BuildingPlan, PropRole,
    hotel::{HotelGuest, HotelSite, HotelSpace},
    regional::{HotelBuilding, RegionalWorld},
    storeys::{FloorEdgeKind as Kind, StoreyPosition as At},
};
#[path = "hotel_demo/path.rs"]
mod path;
fn at(point: Point, level: i8) -> At {
    At { point, level }
}
fn player(w: &Sandbox) -> At {
    at(w.player(), w.player_level())
}
const PICTURES: [(&str, &str); 15] = [
    (
        "01-city-hotel.png",
        "The city hotel rises from its public street.",
    ),
    (
        "02-check-in.png",
        "The arrival lobby connects the entrance, dining room and public stairs.",
    ),
    (
        "03-dining-room.png",
        "The dining room has its own threshold and furniture.",
    ),
    (
        "04-on-the-stair.png",
        "Ascending over three treads between the public landings.",
    ),
    (
        "05-transfer-gate.png",
        "The transfer floor leads to a separately gated stair.",
    ),
    (
        "06-guest-hall.png",
        "Six flights above the lobby, the stair opens onto the guest gallery.",
    ),
    (
        "07-guest-bedroom.png",
        "A private bedroom beyond the guest gallery.",
    ),
    (
        "08-attached-bath.png",
        "The attached bathroom has its own door.",
    ),
    (
        "09-private-balcony.png",
        "The guest has stepped outside onto this suite's private balcony.",
    ),
    (
        "10-restored-suite.png",
        "The saved guest position and independent door edits are restored.",
    ),
    (
        "11-descending.png",
        "The return follows the same enclosed stair back to the lobby.",
    ),
    (
        "12-back-at-street.png",
        "Back on the public street after visiting the sixth floor.",
    ),
    (
        "13-bar-counter.png",
        "The bar serves the lobby and opens into the restaurant.",
    ),
    (
        "14-working-kitchen.png",
        "Inside the kitchen, behind the dining room.",
    ),
    (
        "15-service-passage.png",
        "The kitchen has a second door onto the service passage.",
    ),
];
#[derive(Clone, Copy, Debug)]
struct Gate {
    from: At,
    to: At,
    anchor: At,
    role: &'static str,
}
#[derive(Debug)]
enum Stop {
    Walk(VecDeque<At>),
    Pass(Gate),
    LockGuest(Gate),
    Flight(At, At, bool),
    Frame(usize),
    Photo(usize),
    MidStair,
    Balcony,
    Save,
    Finish,
}
struct Visit {
    site: HotelSite,
    street: Point,
    neighbors: usize,
    frontage: Option<worldgen::regional::HotelRoadFrontage>,
    suite: HotelGuest,
    bed: At,
    bath: At,
    lobby: At,
    grade_fixtures: Option<[Point; 4]>,
    sidewalk: Point,
    gates: BTreeSet<At>,
    peer_doors: Vec<At>,
}
impl Visit {
    fn choose(seed: u64, building: &HotelBuilding) -> Option<(Self, VecDeque<Stop>)> {
        let site = building.site;
        let plan = building.plan();
        let route = path::select(plan, site, seed)?;
        let stack = plan.resolved_storeys.as_deref()?;
        let gates: BTreeSet<_> = stack
            .floors
            .iter()
            .flat_map(|f| {
                site.public_gates(seed, f.level)
                    .into_iter()
                    .filter_map(|(a, b)| match f.edge_between(a, b)?.kind {
                        Kind::Door { anchor } => Some(at(anchor, f.level)),
                        _ => None,
                    })
            })
            .collect();
        let peer_doors = stack
            .floors
            .iter()
            .flat_map(|f| {
                site.guest_rooms(seed, f.level)
                    .into_iter()
                    .chain(site.terrace_rooms(seed, f.level))
                    .flat_map(move |g| {
                        [
                            Some(at(g.entrance, f.level)),
                            Some(at(g.bath_door, f.level)),
                            g.terrace_door.map(|(a, _)| at(a, f.level)),
                        ]
                        .into_iter()
                        .flatten()
                    })
            })
            .collect();
        let visit = Self {
            site,
            street: building.street,
            neighbors: building.neighboring_entrances,
            frontage: building.frontage,
            suite: route.suite,
            bed: route.bed,
            bath: route.bath,
            lobby: route.lobby,
            grade_fixtures: route
                .service
                .as_ref()
                .map(|s| [route.desk, s.fixtures[0], s.fixtures[1], s.fixtures[2]]),
            sidewalk: building.sidewalk,
            gates,
            peer_doors,
        };
        let mut s = VecDeque::new();
        let shot = |s: &mut VecDeque<Stop>, i| s.extend([Stop::Frame(i), Stop::Photo(i)]);
        let street: Vec<_> = building.street_to_lobby().map(|p| at(p, 0)).collect();
        let append = |s: &mut VecDeque<Stop>, nodes: &[At], reverse: bool, observe: bool| {
            let mut sequence = nodes.to_vec();
            if reverse {
                sequence.reverse();
            }
            let mut walk = VecDeque::new();
            let flush = |s: &mut VecDeque<Stop>, walk: &mut VecDeque<At>| {
                if !walk.is_empty() {
                    s.push_back(Stop::Walk(std::mem::take(walk)));
                }
            };
            for pair in sequence.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if a.level != b.level {
                    flush(s, &mut walk);
                    let mid = observe && a.level == 0 && b.level == 1;
                    s.push_back(Stop::Flight(a, b, mid));
                    if mid {
                        s.push_back(Stop::MidStair);
                    }
                    continue;
                }
                if let Some(Kind::Door { anchor }) = stack
                    .floor(a.level)
                    .and_then(|f| f.edge_between(a.point, b.point))
                    .map(|e| e.kind)
                {
                    flush(s, &mut walk);
                    let marker = at(anchor, a.level);
                    let role = if marker == at(site.entrance, 0) {
                        "exterior"
                    } else if visit.gates.contains(&marker) {
                        "stair gate"
                    } else if marker == at(visit.suite.entrance, visit.suite.level) {
                        "guest"
                    } else if marker == at(visit.suite.bath_door, visit.suite.level) {
                        "bath"
                    } else if marker.level == 0 && visit.grade_fixtures.is_some() {
                        use HotelSpace::*;
                        let pair = [
                            site.space_at(seed, a.point, 0),
                            site.space_at(seed, b.point, 0),
                        ];
                        if pair.contains(&Some(Kitchen)) {
                            if pair.contains(&Some(Dining)) {
                                "kitchen"
                            } else {
                                "service"
                            }
                        } else if pair.contains(&Some(Bar)) {
                            "bar"
                        } else if pair.contains(&Some(Dining)) {
                            "dining"
                        } else {
                            "concourse"
                        }
                    } else if marker.level == 0 {
                        "dining"
                    } else {
                        "balcony"
                    };
                    if observe && role == "stair gate" && a.level == 1 {
                        shot(s, 4);
                    }
                    s.push_back(Stop::Pass(Gate {
                        from: a,
                        to: b,
                        anchor: marker,
                        role,
                    }));
                    if observe && role == "guest" {
                        walk.push_back(b);
                        flush(s, &mut walk);
                        s.push_back(Stop::LockGuest(Gate {
                            from: b,
                            to: a,
                            anchor: marker,
                            role,
                        }));
                        continue;
                    }
                    if observe && role == "stair gate" && a.level == visit.suite.level {
                        walk.push_back(b);
                        flush(s, &mut walk);
                        shot(s, 5);
                        continue;
                    }
                }
                walk.push_back(b);
            }
            flush(s, &mut walk);
        };
        let overlook = street.len().saturating_sub(7);
        append(&mut s, &street[..=overlook], false, false);
        shot(&mut s, 0);
        append(&mut s, &street[overlook..], false, false);
        append(&mut s, &route.lobby_leg, false, false);
        shot(&mut s, 1);
        if let Some(service) = &route.service {
            for (leg, photo) in
                service
                    .legs
                    .iter()
                    .zip([Some(12), Some(2), Some(13), Some(14), None])
            {
                append(&mut s, leg, false, false);
                if let Some(photo) = photo {
                    shot(&mut s, photo);
                }
            }
        } else {
            append(&mut s, &route.dining_leg, false, false);
            shot(&mut s, 2);
            append(&mut s, &route.dining_leg, true, false);
        }
        append(&mut s, &route.guest_leg, false, true);
        shot(&mut s, 6);
        append(&mut s, &route.bath_leg, false, false);
        shot(&mut s, 7);
        append(&mut s, &route.balcony_leg, false, false);
        s.push_back(Stop::Balcony);
        shot(&mut s, 8);
        append(&mut s, &route.balcony_leg, true, false);
        append(&mut s, &route.bath_leg, true, false);
        s.push_back(Stop::Save);
        shot(&mut s, 9);
        append(&mut s, &route.guest_leg, true, false);
        // Place the descent photograph on a real returning destination landing.
        let descent_floor = visit.suite.level.min(4);
        if let Some(i) = s.iter().position(|stop| matches!(
            stop, Stop::Flight(a, b, _) if a.level == descent_floor && b.level == descent_floor - 1
        ))
        {
            s.insert(i + 1, Stop::Frame(10));
            s.insert(i + 2, Stop::Photo(10));
        }
        append(&mut s, &route.lobby_leg, true, false);
        append(&mut s, &street, true, false);
        shot(&mut s, 11);
        s.push_back(Stop::Finish);
        Some((visit, s))
    }
    fn camera(&self, id: usize, position: At) -> (Vec3, Vec3, f32) {
        let out = -ground(self.site.inward);
        let side = Vec3::new(-out.z, 0., out.x);
        let y = assembly_view::storey_elevation(worldgen::BuildingKind::Hotel, position.level);
        let actor = ground(position.point) + Vec3::Y * y;
        let entrance = ground(self.site.entrance);
        let high = out * 31. + side * 13. + Vec3::Y * 55.;
        if let Some(f) = self.grade_fixtures {
            let fixture = match id {
                1 => Some(f[0]),
                12 => Some(f[1]),
                2 => Some(f[2]),
                13 => Some(f[3]),
                _ => None,
            };
            if let Some(target) = fixture {
                let target = ground(target);
                let front = (actor - target).normalize_or(out);
                let tangent = Vec3::new(front.z, 0., -front.x);
                return (
                    front * 24. + tangent * 13. + Vec3::Y * 12.,
                    actor.midpoint(target) + Vec3::Y * 0.7,
                    if id == 1 { 0.62 } else { 0.43 },
                );
            }
            if id == 14 {
                return (
                    out * 22. + side * 18. + Vec3::Y * 15.,
                    actor + Vec3::Y * 0.65,
                    0.54,
                );
            }
        }
        match id {
            0 => (
                out * 51. + side * 8. + Vec3::Y * 41.,
                entrance - out * 8. + Vec3::Y * 9.0,
                3.30,
            ),
            1 => (high, actor, 0.85),
            2 => (high, actor, 0.88),
            3 => (out * 27. + side * 36. + Vec3::Y * 37., actor, 0.81),
            4 | 5 => (high, actor, 1.18),
            6 | 9 => (out * 29. + side * 12. + Vec3::Y * 44., actor, 0.67),
            7 => (high, actor, 0.65),
            8 => {
                let (a, b) = self.suite.terrace_door.unwrap();
                let exterior = (ground(b) - ground(a)).normalize();
                let tangent = Vec3::new(exterior.z, 0., -exterior.x);
                (
                    exterior * 45. + tangent * 14. + Vec3::Y * 51.,
                    actor + exterior * 3.,
                    1.58,
                )
            }
            10 => (high, actor, 1.03),
            _ => (
                out * 43. + side * 21. + Vec3::Y * 34.,
                ground(self.street).midpoint(entrance) + Vec3::Y * 3.0,
                2.24,
            ),
        }
    }
}
#[derive(Resource)]
pub(super) struct HotelDemo {
    visit: Visit,
    steps: VecDeque<Stop>,
    pending: VecDeque<At>,
    walk: Vec<At>,
    operations: Vec<Value>,
    views: BTreeMap<usize, Value>,
    saved: usize,
    returning: bool,
    wait: f32,
    started: SystemTime,
    finished: bool,
    midpoint: Option<f32>,
    initial_latches: BTreeMap<At, bool>,
    latch_edits: BTreeMap<At, bool>,
}
impl HotelDemo {
    pub(super) fn build(seed: u64, wanted: Option<Point>) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::new(seed)?;
        let select = |h: &HotelBuilding| Visit::choose(seed, h);
        let (visit, steps) = match wanted {
            Some(p) => select(region.hotel_building_at(p)?)?,
            None => region
                .first_corridor_hotel()
                .and_then(select)
                .or_else(|| region.first_hotel().and_then(select))
                .or_else(|| region.hotel_buildings().iter().find_map(select))?,
        };
        let w = Sandbox::from_region_at(region, visit.street)?;
        Some(Self::start(w, visit, steps, 0))
    }
    pub(super) fn from_checkpoint(path: &Path) -> Result<(Sandbox, Self), String> {
        let world = load_world(path)?;
        let here = player(&world);
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            return Err("Expected a regional save".into());
        };
        let building = region
            .hotel_building_on(here.point, here.level)
            .ok_or("Saved position is outside a hotel")?;
        let (visit, mut steps) =
            Visit::choose(world.seed(), building).ok_or("No matching regional hotel itinerary")?;
        if here != visit.bed || !world.door_locked_at(at(visit.suite.entrance, here.level)) {
            return Err(
                "Expected a hotel-tour checkpoint saved inside the locked guest suite".into(),
            );
        }
        let saved = world.to_json().map_err(|e| e.to_string())?.len();
        let first = steps
            .iter()
            .position(|s| matches!(s, Stop::Save))
            .ok_or("Missing hotel save point")?
            + 1;
        let remaining = steps.split_off(first);
        Ok(Self::start(world, visit, remaining, saved))
    }
    fn start(w: Sandbox, visit: Visit, steps: VecDeque<Stop>, saved: usize) -> (Sandbox, Self) {
        let start = player(&w);
        let version = w.generation_version();
        let initial_latches = visit
            .peer_doors
            .iter()
            .map(|&p| (p, w.door_locked_at(p)))
            .collect();
        (
            w,
            Self {
                visit,
                steps,
                pending: VecDeque::new(),
                walk: vec![start],
                operations: if saved > 0 {
                    vec![
                        json!({"type":"resume-checkpoint","at":start,"version":version,"saveBytes":saved}),
                    ]
                } else {
                    Vec::new()
                },
                views: BTreeMap::new(),
                saved,
                returning: saved > 0,
                wait: 1.35,
                started: SystemTime::now(),
                finished: false,
                midpoint: None,
                initial_latches,
                latch_edits: BTreeMap::new(),
            },
        )
    }
    pub(super) fn sunlight(&self) -> Vec3 {
        let front = -ground(self.visit.site.inward);
        front * 24. + Vec3::new(-front.z, 0., front.x) * 21. + Vec3::Y * 41.
    }
    pub(super) fn initial_camera(&self) -> (Vec3, Vec3, f32) {
        if self.returning {
            self.visit.camera(9, self.visit.bed)
        } else {
            self.visit.camera(0, at(self.visit.street, 0))
        }
    }
    fn frame(&self, exp: &mut Expedition, i: usize, focus: Option<Vec3>) {
        let (dir, aim, zoom) = self.visit.camera(i, player(&exp.world));
        exp.studio_camera_offset = Some(dir);
        exp.camera_focus = Some(focus.unwrap_or(aim));
        exp.zoom = zoom;
        exp.status = match (i, self.visit.suite.level) {
            (5, level) if level != 6 => {
                format!("The public stair opens onto the guest gallery on level {level}.")
            }
            (11, level) if level != 6 => {
                format!("Back on the public street after visiting level {level}.")
            }
            _ => PICTURES[i].1.into(),
        };
    }
    fn shoot(&mut self, cmd: &mut Commands, exp: &Expedition, i: usize) {
        let p = player(&exp.world);
        capture_frame(cmd, exp, PICTURES[i].0);
        let pose = self.visit.site.space_at(exp.world.seed(), p.point, p.level);
        let actor = exp
            .stair_motion
            .as_ref()
            .map_or_else(|| explorer_position(&exp.world), StairMotion::position);
        self.views.insert(i,json!({"renderedActorXYZ":actor.to_array(),"cameraOffset":exp.studio_camera_offset.map(|v|v.to_array()),"cameraFocus":exp.camera_focus.map(|v|v.to_array()),"requestedZoom":exp.zoom,"image":PICTURES[i].0,"position":p,"space":format!("{pose:?}"),"heightMetres":explorer_elevation(&exp.world),"insideFraction":exp.world.hotel_inside_fraction()}));
    }
    fn act(
        &mut self,
        commands: &mut Commands,
        exp: &mut Expedition,
        step: Stop,
    ) -> Result<(), &'static str> {
        let here = player(&exp.world);
        self.wait = match step {
            Stop::Walk(path) => {
                let mut last = here;
                for &to in &path {
                    if last.level != to.level || !exp.world.can_step_between(last.point, to.point) {
                        return Err("route crosses an obstructed edge or fixture");
                    }
                    last = to;
                }
                exp.path = path.iter().map(|a| a.point).collect();
                self.pending = path;
                exp.camera_focus = None;
                exp.zoom = 1.01;
                0.04
            }
            Stop::Pass(g) => {
                if here != g.from
                    || exp
                        .world
                        .interaction_feature_between(g.from.point, g.to.point)
                        != Some(Feature::Door)
                {
                    return Err("missing operable threshold");
                }
                let was_open = exp.world.door_open_at(g.anchor);
                if !was_open && exp.world.door_locked_at(g.anchor) {
                    if g.from != g.anchor
                        || !matches!(g.role, "guest" | "balcony")
                        || exp.world.toggle_door_lock(g.to.point) != Some(false)
                    {
                        return Err("private door could not be unlocked from its suite");
                    }
                    self.latch_edits.insert(g.anchor, false);
                    self.operations.push(json!({"type":"latch","role":g.role,"at":here,"anchor":g.anchor,"locked":false}));
                }
                if !was_open {
                    if exp.world.can_step_between(g.from.point, g.to.point)
                        || exp.world.can_step_between(g.to.point, g.from.point)
                        || exp.world.door_locked_at(g.anchor)
                    {
                        return Err("initial threshold collision or latch differs");
                    }
                    if interact(exp, g.to.point) != ActionResult::DoorOpened {
                        return Err("failed to open threshold");
                    }
                }
                if !exp.world.can_step_between(g.from.point, g.to.point)
                    || !exp.world.can_step_between(g.to.point, g.from.point)
                {
                    return Err("open door blocks passage");
                }
                self.operations.push(json!({"type":"door","role":g.role,"from":g.from,"to":g.to,"anchor":g.anchor,"previouslyOpen":was_open,"open":true,"crossingBothWays":true}));
                0.16
            }
            Stop::LockGuest(g) => {
                if here != g.anchor
                    || !exp.world.door_open_at(g.anchor)
                    || interact(exp, g.to.point) != ActionResult::DoorClosed
                    || exp.world.toggle_door_lock(g.to.point) != Some(true)
                    || exp.world.can_step_between(here.point, g.to.point)
                {
                    return Err("could not secure the guest entrance from the room");
                }
                self.latch_edits.insert(g.anchor, true);
                self.operations.push(json!({"type":"latch","role":"guest","at":here,"anchor":g.anchor,"locked":true,"closedFromInside":true}));
                0.20
            }
            Stop::Flight(from, to, mid) => {
                let up = to.level > from.level;
                if here != from
                    || exp.world.stair_destination(up) != Some(to)
                    || !begin_stair(exp, up)
                    || player(&exp.world) != to
                {
                    return Err("incorrect stair destination");
                }
                self.pending.push_back(to);
                self.operations
                    .push(json!({"type":"flight","from":from,"to":to,"ascending":up}));
                if mid {
                    let m = exp.stair_motion.as_mut().unwrap();
                    m.frame_at_half = true;
                    let focus = m.start.midpoint(m.end);
                    self.frame(exp, 3, Some(focus));
                }
                0.06
            }
            Stop::MidStair => return Err("stair photo must be taken during the ascent"),
            Stop::Frame(i) => {
                self.frame(exp, i, None);
                0.95
            }
            Stop::Photo(i) => {
                self.shoot(commands, exp, i);
                0.28
            }
            Stop::Balcony => {
                let site = self.visit.site;
                let seed = exp.world.seed();
                let suite = self.visit.suite;
                if site.space_at(seed, here.point, here.level)
                    != Some(HotelSpace::Balcony { index: suite.index })
                {
                    return Err("balcony is not its suite's private exterior");
                }
                let floor = exp
                    .world
                    .active_interior()
                    .and_then(|p| p.floor(here.level))
                    .ok_or("balcony floor missing")?;
                let tiles: BTreeSet<_> = floor
                    .cells
                    .iter()
                    .filter(|c| {
                        site.space_at(seed, c.point, here.level)
                            == Some(HotelSpace::Balcony { index: suite.index })
                    })
                    .map(|c| c.point)
                    .collect();
                let mut doors = 0;
                let mut closed = 0;
                let mut rail = None;
                for &p in &tiles {
                    for (x, y) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                        let q = offset(p, x, y);
                        if tiles.contains(&q) {
                            continue;
                        }
                        if exp.world.can_step_between(p, q) {
                            doors += 1;
                        } else {
                            closed += 1;
                            if p == here.point && floor.cell(q).is_none() {
                                rail = Some(q);
                            }
                        }
                    }
                }
                if doors != 1 || closed == 0 {
                    return Err("private balcony edge opens onto a neighbor or void");
                }
                let rail = rail.ok_or("player did not reach the balcony railing")?;
                if exp.world.step(rail.x - here.point.x, rail.y - here.point.y)
                    || player(&exp.world) != here
                {
                    return Err("balcony rail allowed a fall");
                }
                self.operations.push(json!({"railAttempt":rail,"attemptBlocked":true,"type":"private-balcony","position":here,"supportedCells":tiles.len(),"openExits":doors,"blockedBoundaries":closed}));
                0.12
            }
            Stop::Save => {
                let before = exp.world.to_json().map_err(|_| "serialize hotel")?;
                if here != self.visit.bed
                    || !save_expedition(exp)
                    || !restore(commands, exp)
                    || player(&exp.world) != here
                    || exp.world.to_json().ok().as_ref() != Some(&before)
                {
                    return Err("hotel checkpoint lost position, floor or edits");
                }
                let opened = exp.world.open_storey_doors();
                let g = self.visit.suite;
                if exp.world.door_open_at(at(g.entrance, here.level))
                    || !exp.world.door_locked_at(at(g.entrance, here.level))
                    || ![g.bath_door, g.terrace_door.unwrap().0]
                        .into_iter()
                        .all(|p| exp.world.door_open_at(at(p, here.level)))
                    || self.initial_latches.iter().any(|(&p, &v)| {
                        exp.world.door_locked_at(p) != *self.latch_edits.get(&p).unwrap_or(&v)
                    })
                {
                    return Err("hotel checkpoint changed suite doors or peer latches");
                }
                if self.visit.peer_doors.iter().any(|&p| {
                    p != at(g.entrance, g.level)
                        && p != at(g.terrace_door.unwrap().0, g.level)
                        && p != at(g.bath_door, g.level)
                        && exp.world.door_open_at(p)
                }) {
                    return Err("unvisited guest door was edited");
                }
                self.saved = before.len();
                self.operations.push(json!({"type":"restore","at":here,"saveBytes":before.len(),"openUpperDoors":opened,"checkedPrivateLatches":self.initial_latches.len(),"suiteLatches":([g.entrance,g.bath_door,g.terrace_door.unwrap().0].map(|p|json!({"anchor":at(p,g.level),"open":exp.world.door_open_at(at(p,g.level)),"locked":exp.world.door_locked_at(at(p,g.level))})))}));
                0.35
            }
            Stop::Finish => {
                let v = &self.visit;
                if self.views.len()
                    != if self.returning {
                        3
                    } else if v.grade_fixtures.is_some() {
                        PICTURES.len()
                    } else {
                        12
                    }
                    || here != at(v.street, 0)
                    || self.saved == 0
                {
                    return Err("incomplete hotel visit");
                }
                let mut r = json!({"version":exp.world.generation_version(),"seed":exp.world.seed(),"entrance":v.site.entrance,"inward":v.site.inward,"street":v.street,"sidewalk":v.sidewalk,"neighboringEntrances150m":v.neighbors,"lobby":v.lobby,"guestIndex":v.suite.index,"guestEntry":v.suite.entrance,"furnishing":v.suite.furnishing,"bedside":v.bed,"bathroom":v.bath,"balconyDoor":v.suite.terrace_door,"positions":self.walk,"operations":self.operations,"views":self.views.values().collect::<Vec<_>>(),"midStairFraction":self.midpoint,"saveBytes":self.saved});
                if let Some(markers) = v.grade_fixtures {
                    let mut sequence: Vec<_> = self
                        .walk
                        .iter()
                        .take_while(|at| at.level == 0)
                        .filter_map(|at| v.site.space_at(exp.world.seed(), at.point, 0))
                        .collect();
                    sequence.dedup();
                    r["gradeVisit"] = json!({"desk":markers[0],"barCounter":markers[1],"diningTable":markers[2],"kitchenCounter":markers[3],"station":format!("{:?}",v.site.kitchen_station(markers[3])),"spaces":sequence.into_iter().map(|s|format!("{s:?}")).collect::<Vec<_>>()});
                }
                if let Some(front) = v.frontage {
                    r["frontage"] = json!({"link":front.link,"class":format!("{:?}",front.class),"curb":front.curb,"plotsWithin50m":front.neighboring_plots_50m,"plotsWithin150m":front.neighboring_plots_150m});
                }
                std::fs::write(
                    exp.capture_dir.join("hotel-tour.json"),
                    serde_json::to_vec(&r).map_err(|_| "hotel report")?,
                )
                .map_err(|_| "write hotel report")?;
                self.finished = true;
                10.
            }
        };
        Ok(())
    }
}
pub(super) fn advance(
    mut cmd: Commands,
    mut exp: ResMut<Expedition>,
    time: Res<Time>,
    demo: Option<ResMut<HotelDemo>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut d) = demo else { return };
    let here = player(&exp.world);
    if d.walk.last() != Some(&here) {
        if d.pending.pop_front() != Some(here) {
            eprintln!("Hotel left path at {here:?}");
            exit.write(AppExit::error());
            return;
        }
        d.walk.push(here);
    }
    if let Some(m) = exp.stair_motion.as_ref() {
        if m.frame_at_half && m.progress >= 0.5 && matches!(d.steps.front(), Some(Stop::MidStair)) {
            let pose = m.position();
            if d.midpoint.is_none() {
                d.midpoint = Some(m.progress);
                d.frame(&mut exp, 3, Some(pose));
                d.wait = 0.50;
            } else if d.views.contains_key(&3) {
                d.wait -= time.delta_secs();
                if finished_demo_capture(&exp.capture_dir.join(PICTURES[3].0), d.started) {
                    d.steps.pop_front();
                    exp.stair_motion.as_mut().unwrap().frame_at_half = false;
                    d.wait = 0.20;
                } else if d.wait <= 0.0 {
                    eprintln!("The midpoint stair frame did not reach the capture directory.");
                    exit.write(AppExit::error());
                }
            } else {
                d.wait -= time.delta_secs();
                if d.wait <= 0. {
                    d.shoot(&mut cmd, &exp, 3);
                    // Keep the physical player and camera fixed through the GPU
                    // readback. The next Update otherwise advances the avatar.
                    d.wait = 10.0;
                }
            }
        }
        return;
    }
    if !exp.path.is_empty() {
        return;
    }
    d.wait -= time.delta_secs();
    if d.finished {
        if d.views
            .keys()
            .all(|&i| finished_demo_capture(&exp.capture_dir.join(PICTURES[i].0), d.started))
        {
            exit.write(AppExit::Success);
        } else if d.wait <= 0. {
            exit.write(AppExit::error());
        }
        return;
    }
    if d.wait > 0. {
        return;
    }
    if !d.pending.is_empty() {
        eprintln!("Hotel route interrupted at {here:?}");
        exit.write(AppExit::error());
        return;
    }
    if let Some(step) = d.steps.pop_front()
        && let Err(e) = d.act(&mut cmd, &mut exp, step)
    {
        eprintln!("Hotel visit at {here:?}: {e}");
        exit.write(AppExit::error());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commercial_visit_reaches_the_working_side_of_the_range_and_uses_both_kitchen_doors() {
        use HotelSpace::{Bar, Dining, Hall, Kitchen, Lobby};
        let seed = 42;
        let site = HotelSite {
            version: worldgen::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION,
            entrance: Point::new(-86880, -171076),
            inward: Point::new(0, 1),
        };
        let plan = site.plan(seed);
        let route = path::select(&plan, site, seed).unwrap();
        let grade = route.service.unwrap();
        let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let mut transitions = Vec::new();
        for leg in &grade.legs[..4] {
            for pair in leg.windows(2) {
                let a = pair[0].point;
                let b = pair[1].point;
                let (s, t) = (
                    site.space_at(seed, a, 0).unwrap(),
                    site.space_at(seed, b, 0).unwrap(),
                );
                if s != t {
                    transitions.push((
                        s,
                        t,
                        floor
                            .edge_between(a, b)
                            .map(|e| matches!(e.kind, Kind::Door { .. })),
                    ));
                }
            }
        }
        assert_eq!(
            transitions,
            [
                (Lobby, Bar, Some(true)),
                (Bar, Dining, None),
                (Dining, Kitchen, Some(true)),
                (Kitchen, Hall, Some(true))
            ]
        );
        assert_eq!(
            site.kitchen_station(grade.fixtures[2]),
            Some(worldgen::hotel::HotelKitchenStation::Range)
        );
        assert_eq!(grade.legs[4].last(), Some(&route.lobby));
    }
    #[test]
    fn an_ordinary_hotel_has_six_upward_flights_and_two_distinct_public_gates() {
        let seed = 42;
        let site = HotelSite {
            version: worldgen::regional::HOTEL_REGION_GENERATOR_VERSION,
            entrance: Point::new(63728, -214184),
            inward: Point::new(0, 1),
        };
        let plan = site.plan(seed);
        let visit = path::select(&plan, site, seed).unwrap();
        let levels = visit
            .guest_leg
            .windows(2)
            .filter_map(|p| (p[0].level != p[1].level).then_some((p[0].level, p[1].level)))
            .collect::<Vec<_>>();
        assert_eq!(levels, (0..6).map(|n| (n, n + 1)).collect::<Vec<_>>());
        let crossed: Vec<_> = visit
            .guest_leg
            .windows(2)
            .filter(|p| {
                p[0].level == p[1].level
                    && site.public_gates(seed, p[0].level).iter().any(|&(a, b)| {
                        (a == p[0].point && b == p[1].point) || (a == p[1].point && b == p[0].point)
                    })
            })
            .map(|p| p[0].level)
            .collect();
        assert_eq!(crossed, [1, 6]);
        let last = visit.balcony_leg.last().unwrap();
        assert_eq!(
            site.space_at(seed, last.point, last.level),
            Some(HotelSpace::Balcony {
                index: visit.suite.index
            })
        );
    }
    #[test]
    fn tour_uses_a_lower_balcony_when_the_top_floor_cannot_admit_the_guest() {
        let seed = 42;
        let site = HotelSite {
            version: worldgen::regional::HOTEL_REGION_GENERATOR_VERSION,
            entrance: Point::new(112856, 92487),
            inward: Point::new(0, -1),
        };
        let visit = path::select(&site.plan(seed), site, seed).unwrap();
        assert!((3..6).contains(&visit.suite.level));
        assert_eq!(visit.balcony_leg.last().unwrap().level, visit.suite.level);
        for anchor in [visit.suite.entrance, visit.suite.bath_door] {
            assert_eq!(
                site.private_latch(seed, at(anchor, visit.suite.level)),
                Some((anchor, false))
            );
        }
    }
}
