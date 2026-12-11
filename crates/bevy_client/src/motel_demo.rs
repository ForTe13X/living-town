//! A continuous native street, reception, guest and bathroom walk with independent bay locks.
use super::*;
use serde_json::{Value, json};
use std::{collections::VecDeque, time::SystemTime};
use worldgen::{
    PropRole, Terrain,
    motel::{MotelGuest, MotelSite, MotelSpace},
    regional::{MotelBuilding, MotelContext, RegionalWorld},
    storeys::StoreyPosition,
};

const SHOTS: [&str; 10] = [
    "01-roadside-motel.png",
    "02-reception.png",
    "03-first-guest-row.png",
    "04-locked-neighbor.png",
    "05-guest-interior.png",
    "06-private-bath.png",
    "07-restored-guest.png",
    "08-opposite-guest-row.png",
    "09-back-at-street.png",
    "00-town-street.png",
];
const CAPTIONS: [&str; 10] = [
    "The guest rooms face the outdoor walks.",
    "The reception has its own entrance.",
    "Guest entrances open directly onto the first walk.",
    "This neighboring guest door is locked.",
    "Inside the guest room, its entrance is locked from the private side.",
    "The bathroom has a separate door.",
    "The saved guest room and the three independent door states are restored.",
    "The opposite row opens onto its own outside walk.",
    "Back at the road after visiting both rows.",
    "The motel shares this street with the surrounding neighborhood.",
];

#[derive(Clone, Copy, Debug)]
struct Portal {
    inside: Point,
    outside: Point,
}
#[derive(Clone, Copy, Debug)]
enum Stop {
    Walk(Point, bool),
    Door(Portal, bool),
    Lock(Portal, bool),
    Denied(Portal),
    Inspect(MotelGuest),
    Save,
    Frame(usize),
    Shot(usize),
    Finish,
}
fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}
fn guest(g: MotelGuest) -> Portal {
    Portal {
        inside: g.entrance,
        outside: g.outside,
    }
}
fn bath(g: MotelGuest) -> Portal {
    Portal {
        inside: g.bath_door,
        outside: g.bath_approach,
    }
}
fn state(w: &Sandbox, p: Portal) -> Value {
    json!({"anchor":p.inside,"outside":p.outside,"open":w.door_open_at(grade(p.inside)),"locked":w.door_locked_at(grade(p.inside)),
        "stepBothWays":[w.can_step_between(p.inside,p.outside),w.can_step_between(p.outside,p.inside)],
        "doorBothWays":[w.interaction_feature_between(p.inside,p.outside)==Some(Feature::Door),w.interaction_feature_between(p.outside,p.inside)==Some(Feature::Door)]})
}

struct Visit {
    site: MotelSite,
    street: Point,
    outside: std::collections::BTreeSet<Point>,
    route_bounds: [i32; 4],
    desk: Point,
    reception: Portal,
    guests: Vec<MotelGuest>,
    bed: Point,
    bedside: Point,
    bathroom: Point,
    selected: MotelGuest,
    locked: MotelGuest,
    front: Vec<MotelGuest>,
    rear: Vec<MotelGuest>,
    town: Option<TownView>,
}

struct TownView {
    street: Point,
    neighbor: Point,
    nearby: usize,
    to_motel: Vec<Point>,
}

impl TownView {
    fn locate(region: &RegionalWorld, m: &MotelBuilding) -> Option<Self> {
        use std::collections::{BTreeMap, BTreeSet};
        let curb = m.street;
        let center = curb.chunk();
        let mut doors = BTreeSet::new();
        for y in center.y - 4..=center.y + 4 {
            for x in center.x - 4..=center.x + 4 {
                for b in region.buildings_in_chunk(ChunkCoord::new(x, y)) {
                    if b.id != m.site.entrance && manhattan(b.door, curb) <= 115 {
                        doors.insert(b.door);
                    }
                }
            }
        }
        // Frame the nearest ordinary facade from connected road tiles. The player
        // subsequently follows this exact road back to the reception driveway.
        let mut parent = BTreeMap::from([(curb, curb)]);
        let mut open = VecDeque::from([curb]);
        let mut best = None;
        while let Some(p) = open.pop_front() {
            if let Some(&door) = doors.iter().min_by_key(|&&d| (manhattan(d, p), d)) {
                let score = (
                    manhattan(p, door).abs_diff(9) * 4 + manhattan(curb, p),
                    p,
                    door,
                );
                if best.is_none_or(|previous| score < previous) {
                    best = Some(score);
                }
            }
            for (dx, dy) in [(0, 1), (-1, 0), (0, -1), (1, 0)] {
                let q = offset(p, dx, dy);
                if manhattan(q, curb) > 76 || parent.contains_key(&q) {
                    continue;
                }
                if region.tile(q).terrain == Terrain::Road {
                    parent.insert(q, p);
                    open.push_back(q);
                }
            }
        }
        let (_, street, neighbor) = best?;
        let mut path = vec![street];
        let mut p = street;
        while p != curb {
            p = parent[&p];
            path.push(p);
        }
        Some(Self {
            street,
            neighbor,
            nearby: m.nearby_ordinary?,
            to_motel: path,
        })
    }
}
impl Visit {
    fn choose(seed: u64, m: &MotelBuilding) -> Option<Self> {
        let site = m.site;
        let guests = site.guest_rooms(seed);
        if site.front_bays < 4 || site.rear_bays < 4 {
            return None;
        }
        let selected = guests
            .iter()
            .filter(|g| {
                !site.initially_locked(seed, g.entrance)
                    && !site.initially_locked(seed, g.bath_door)
            })
            .min_by_key(|g| (g.row, g.index.abs_diff(2), g.index))
            .copied()?;
        let locked = guests
            .iter()
            .filter(|g| site.initially_locked(seed, g.entrance))
            .min_by_key(|g| (g.row != selected.row, g.index.abs_diff(selected.index)))
            .copied()?;
        let plan = m.plan();
        let bed = plan
            .props
            .iter()
            .find(|p| {
                p.role == PropRole::Cot
                    && site.space_at(seed, p.point)
                        == Some(MotelSpace::Guest {
                            row: selected.row,
                            index: selected.index,
                        })
            })?
            .point;
        let stand = |space: MotelSpace, near: Point| {
            plan.tiles
                .iter()
                .copied()
                .filter(|&p| {
                    site.space_at(seed, p) == Some(space) && plan.props.iter().all(|s| s.point != p)
                })
                .min_by_key(|&p| (manhattan(p, near), manhattan(p, selected.entrance), p))
        };
        let bedside = stand(
            MotelSpace::Guest {
                row: selected.row,
                index: selected.index,
            },
            bed,
        )?;
        let bathroom = stand(
            MotelSpace::Bath {
                row: selected.row,
                index: selected.index,
            },
            selected.bath_door,
        )?;
        let row = |n| {
            guests
                .iter()
                .filter(|g| g.row == n)
                .take(4)
                .copied()
                .collect::<Vec<_>>()
        };
        let desk_prop = plan.props.iter().find(|p| {
            p.role == PropRole::Counter
                && site.space_at(seed, p.point) == Some(MotelSpace::Reception)
        })?;
        let desk = stand(MotelSpace::Reception, desk_prop.point)?;
        let (lo, hi) = m.parcel_bounds();
        let mut outside: std::collections::BTreeSet<_> = (lo.x..hi.x)
            .flat_map(|x| (lo.y..hi.y).map(move |y| Point::new(x, y)))
            .filter(|&p| m.paving_at(p).is_some())
            .collect();
        outside.extend(m.pedestrian_approach());
        let route_bounds = [
            lo.x.min(m.street.x) - 1,
            hi.x.max(m.street.x) + 1,
            lo.y.min(m.street.y) - 1,
            hi.y.max(m.street.y) + 1,
        ];
        Some(Self {
            site,
            street: m.street,
            desk,
            outside,
            route_bounds,
            reception: Portal {
                inside: site.entrance,
                outside: offset(site.entrance, -site.inward.x, -site.inward.y),
            },
            bed,
            bedside,
            bathroom,
            selected,
            locked,
            front: row(selected.row),
            rear: row(1 - selected.row),
            guests,
            town: None,
        })
    }
    fn start(&self) -> Point {
        self.town.as_ref().map_or(self.street, |t| t.street)
    }
    fn photos(&self) -> usize {
        if self.town.is_some() {
            SHOTS.len()
        } else {
            SHOTS.len() - 1
        }
    }
    fn script(&self) -> VecDeque<Stop> {
        use Stop::*;
        let s = self.selected;
        let l = self.locked;
        let entry = guest(s);
        let wash = bath(s);
        let rec = self.reception;
        let mut steps = VecDeque::new();
        let shot = |i| [Frame(i), Shot(i)];
        if self.town.is_some() {
            steps.extend(shot(9));
            steps.push_back(Walk(self.street, true));
        }
        steps.push_back(Walk(rec.outside, true));
        steps.extend(shot(0));
        steps.extend([
            Walk(rec.outside, true),
            Door(rec, true),
            Walk(rec.inside, false),
            Walk(self.desk, false),
        ]);
        steps.extend(shot(1));
        steps.extend([Walk(rec.outside, false), Door(rec, false)]);
        for g in &self.front {
            steps.extend([Walk(g.outside, true), Inspect(*g)]);
        }
        steps.extend(shot(2));
        steps.extend([Walk(l.outside, true), Denied(guest(l))]);
        steps.extend(shot(3));
        steps.extend([
            Walk(s.outside, true),
            Door(entry, true),
            Walk(s.entrance, false),
            Door(entry, false),
            Lock(entry, true),
            Walk(self.bedside, false),
        ]);
        steps.extend(shot(4));
        steps.extend([
            Walk(s.bath_approach, false),
            Door(wash, true),
            Walk(self.bathroom, false),
        ]);
        steps.extend(shot(5));
        steps.extend([Walk(self.bedside, false), Save]);
        steps.extend(shot(6));
        steps.extend([
            Walk(s.entrance, false),
            Lock(entry, false),
            Door(entry, true),
            Walk(s.outside, false),
            Door(entry, false),
        ]);
        for g in &self.rear {
            steps.extend([Walk(g.outside, true), Inspect(*g)]);
        }
        steps.extend(shot(7));
        steps.push_back(Walk(self.street, true));
        steps.extend(shot(8));
        if self.town.is_some() {
            steps.push_back(Walk(self.start(), true));
        }
        steps.push_back(Finish);
        steps
    }
    fn camera(&self, i: usize, at: Point) -> (Vec3, Vec3, f32) {
        if i == 9 {
            let t = self.town.as_ref().expect("town street view");
            let look = (ground(t.street) - ground(t.neighbor)).normalize_or_zero();
            let across = Vec3::new(look.z, 0., -look.x);
            return (
                look * 36. + across * 14. + Vec3::Y * 49.,
                ground(t.neighbor).midpoint(ground(t.street)),
                2.4,
            );
        }
        let inward = ground(self.site.inward);
        let along = Vec3::new(inward.z, 0., -inward.x);
        let row = match i {
            2 | 4..=6 => self.selected.row,
            3 => self.locked.row,
            7 => 1 - self.selected.row,
            _ => 0,
        };
        let near = if row == 1 { inward } else { -inward };
        let dir = match i {
            1 | 4..=6 => near * 36. + along * 5. + Vec3::Y * 57.,
            7 => near * 43. + along * 19. + Vec3::Y * 50.,
            _ => near * 45. + along * 20. + Vec3::Y * 41.,
        };
        let (focus, scale) = match i {
            0 => {
                let (a, b) = self.site.bounds();
                (
                    ground(a).midpoint(ground(b)),
                    1.4 + f32::from(self.site.front_bays.max(self.site.rear_bays)) * 0.14,
                )
            }
            1 => (ground(self.desk) + inward * 0.45, 0.73),
            2 => (
                ground(self.front[1].entrance).midpoint(ground(self.front[3].entrance)),
                1.18,
            ),
            3 => (ground(self.locked.entrance), 0.73),
            4 | 6 => (
                ground(self.bed).midpoint(ground(self.selected.bath_approach)),
                0.70,
            ),
            5 => (ground(self.bathroom), 0.62),
            7 => (
                ground(self.rear[1].entrance).midpoint(ground(self.rear[3].entrance)),
                1.24,
            ),
            _ => (ground(at).midpoint(ground(self.site.entrance)), 1.65),
        };
        (dir, focus, scale)
    }
}

#[derive(Resource)]
pub(super) struct MotelDemo {
    visit: Visit,
    steps: VecDeque<Stop>,
    pending: VecDeque<Point>,
    walk: Vec<Point>,
    wait: f32,
    started: SystemTime,
    finished: bool,
    states: Vec<Value>,
    photos: Vec<Value>,
    restored: usize,
}
impl MotelDemo {
    pub(super) fn build(seed: u64, wanted: Option<Point>) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::new(seed)?;
        let (motel, mut visit) = region
            .motels()
            .iter()
            .filter(|m| wanted.is_none_or(|p| m.site.entrance == p))
            .find_map(|m| Some((m, Visit::choose(seed, m)?)))?;
        if motel.context == MotelContext::TownNeighborhood {
            let town = TownView::locate(&region, motel)?;
            for &p in &town.to_motel {
                visit.outside.insert(p);
                visit.route_bounds[0] = visit.route_bounds[0].min(p.x - 1);
                visit.route_bounds[1] = visit.route_bounds[1].max(p.x + 1);
                visit.route_bounds[2] = visit.route_bounds[2].min(p.y - 1);
                visit.route_bounds[3] = visit.route_bounds[3].max(p.y + 1);
            }
            visit.town = Some(town);
        }
        let start = visit.start();
        let world = Sandbox::from_region_at(region, start)?;
        let steps = visit.script();
        Some((
            world,
            Self {
                visit,
                steps,
                pending: VecDeque::new(),
                walk: vec![start],
                wait: 0.8,
                started: SystemTime::now(),
                finished: false,
                states: Vec::new(),
                photos: Vec::new(),
                restored: 0,
            },
        ))
    }
    pub(super) fn initial_camera(&self) -> (Vec3, Vec3, f32) {
        if self.visit.town.is_some() {
            self.visit.camera(9, self.visit.start())
        } else {
            let (dir, _, _) = self.visit.camera(0, self.visit.street);
            (
                dir,
                ground(self.visit.street).midpoint(ground(self.visit.site.entrance)),
                1.9,
            )
        }
    }
    fn handle(
        &mut self,
        cmd: &mut Commands,
        exp: &mut Expedition,
        step: Stop,
    ) -> Result<(), &'static str> {
        let at = exp.world.player();
        let v = &self.visit;
        let endpoint = |p: Portal| {
            if at == p.inside {
                Some(p.outside)
            } else if at == p.outside {
                Some(p.inside)
            } else {
                None
            }
        };
        self.wait = match step {
            Stop::Walk(to, outdoor) => {
                let path = route_in_rectangle(at, to, false, v.route_bounds, |p, q| {
                    exp.world.can_step_between(p, q) && (!outdoor || v.outside.contains(&q))
                })
                .ok_or("unreachable motel destination")?;
                self.pending = path.clone();
                exp.path = path;
                exp.camera_focus = None;
                exp.zoom = 0.94;
                0.10
            }
            Stop::Door(p, open) => {
                let q = endpoint(p).ok_or("already away from the door")?;
                let before = state(&exp.world, p);
                if exp.world.door_open_at(grade(p.inside)) == open
                    || exp.world.interaction_feature_between(at, q) != Some(Feature::Door)
                    || interact(exp, q)
                        != if open {
                            ActionResult::DoorOpened
                        } else {
                            ActionResult::DoorClosed
                        }
                    || exp.world.can_step_between(at, q) != open
                    || exp.world.can_step_between(q, at) != open
                {
                    return Err("door or collision disagrees after interact");
                }
                self.states.push(json!({"action":if open{"open"}else{"close"},"at":at,"before":before,"after":state(&exp.world,p)}));
                0.17
            }
            Stop::Lock(p, locked) => {
                let before = state(&exp.world, p);
                if at != p.inside
                    || exp.world.toggle_door_lock(p.outside) != Some(locked)
                    || exp.world.door_locked_at(grade(p.inside)) != locked
                    || exp.world.can_step_between(at, p.outside)
                {
                    return Err("private lock edit failed");
                }
                self.states.push(json!({"action":if locked{"lock"}else{"unlock"},"at":at,"before":before,"after":state(&exp.world,p)}));
                0.18
            }
            Stop::Denied(p) => {
                if at != p.outside
                    || !exp.world.door_locked_at(grade(p.inside))
                    || exp.world.can_step_between(at, p.inside)
                    || interact(exp, p.inside) != ActionResult::DoorLocked
                    || exp.world.toggle_door_lock(p.inside).is_some()
                    || exp.world.player() != at
                {
                    return Err("locked neighbor could be entered or unlocked from outside");
                }
                self.states
                    .push(json!({"action":"denied","at":at,"after":state(&exp.world,p)}));
                0.18
            }
            Stop::Inspect(g) => {
                let p = guest(g);
                if at != p.outside
                    || exp.world.can_step_between(at, p.inside)
                    || exp.world.can_step_between(p.inside, at)
                    || exp.world.interaction_feature_between(at, p.inside) != Some(Feature::Door)
                {
                    return Err("bay threshold did not behave as a closed door");
                }
                self.states.push(json!({"action":"inspect","row":g.row,"index":g.index,"at":at,"after":state(&exp.world,p)}));
                0.11
            }
            Stop::Save => {
                let before = exp.world.to_json().map_err(|_| "save serialization")?;
                if !save_expedition(exp)
                    || !restore(cmd, exp)
                    || exp.world.to_json().ok().as_ref() != Some(&before)
                    || at != v.bedside
                    || exp.world.player() != at
                    || assembly_view::motel_section(&exp.world) != Some(v.selected.entrance)
                    || !exp.world.door_locked_at(grade(v.selected.entrance))
                    || exp.world.door_open(v.selected.entrance)
                    || !exp.world.door_open(v.selected.bath_door)
                    || !exp.world.door_locked_at(grade(v.locked.entrance))
                    || exp.world.door_open(v.locked.entrance)
                {
                    return Err("reloading changed the guest room, lock, bath or neighbor");
                }
                for g in &v.guests {
                    for p in [guest(*g), bath(*g)] {
                        if p.inside != v.selected.entrance
                            && exp.world.door_locked_at(grade(p.inside))
                                != v.site.initially_locked(exp.world.seed(), p.inside)
                            || exp.world.door_open(p.inside) != (p.inside == v.selected.bath_door)
                        {
                            return Err("cross-bay edit leaked after reload");
                        }
                    }
                }
                self.restored = before.len();
                self.states.push(json!({"action":"reload","at":at,"saveBytes":before.len(),"entry":state(&exp.world,guest(v.selected)),"wash":state(&exp.world,bath(v.selected)),"neighbor":state(&exp.world,guest(v.locked))}));
                0.3
            }
            Stop::Frame(i) => {
                let (dir, f, z) = v.camera(i, at);
                exp.studio_camera_offset = Some(dir);
                exp.camera_focus = Some(f);
                exp.zoom = z;
                exp.status = CAPTIONS[i].into();
                0.92
            }
            Stop::Shot(i) => {
                let active = assembly_view::motel_section(&exp.world);
                let wanted = match i {
                    1 => Some(v.reception.inside),
                    4..=6 => Some(v.selected.entrance),
                    _ => None,
                };
                if active != wanted {
                    return Err("wrong motel cutaway section for the view");
                }
                capture_frame(cmd, exp, SHOTS[i]);
                self.photos
                    .push(json!({"image":SHOTS[i],"position":at,"visibleInterior":active}));
                0.31
            }
            Stop::Finish => {
                if self.restored == 0 || self.photos.len() != v.photos() || at != v.start() {
                    return Err("incomplete motel visit");
                }
                let report = json!({"seed":exp.world.seed(),"version":exp.world.generation_version(),"program":"roadside motel","entrance":v.site.entrance,"inward":v.site.inward,
                    "frontBays":v.site.front_bays,"rearBays":v.site.rear_bays,"startAndFinish":v.start(),"drivewayStreet":v.street,"townView":v.town.as_ref().map(|t|json!({"street":t.street,"ordinaryEntrance":t.neighbor,"ordinaryEntrancesWithin150m":t.nearby})),"selectedRoom":v.selected.entrance,"bed":v.bed,"bath":v.selected.bath_door,"lockedNeighbor":v.locked.entrance,
                    "walkingSteps":self.walk.len()-1,"walk":self.walk,"actions":self.states,"saveBytes":self.restored,"views":self.photos});
                std::fs::write(
                    exp.capture_dir.join("motel-survey.json"),
                    serde_json::to_vec(&report).map_err(|_| "report")?,
                )
                .map_err(|_| "write motel report")?;
                self.finished = true;
                10.0
            }
        };
        Ok(())
    }
}
pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<MotelDemo>>,
    mut exp: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else {
        return;
    };
    let p = exp.world.player();
    if demo.walk.last() != Some(&p) {
        if demo.pending.pop_front() != Some(p) || manhattan(*demo.walk.last().unwrap(), p) != 1 {
            eprintln!("Off the recorded motel path at {p:?}");
            exit.write(AppExit::error());
            return;
        }
        demo.walk.push(p);
    }
    if !exp.path.is_empty() {
        return;
    }
    demo.wait -= time.delta_secs();
    if demo.finished {
        if SHOTS[..demo.visit.photos()]
            .iter()
            .all(|name| finished_demo_capture(&exp.capture_dir.join(name), demo.started))
        {
            exit.write(AppExit::Success);
        } else if demo.wait <= 0.0 {
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.wait > 0.0 {
        return;
    }
    if !demo.pending.is_empty() {
        eprintln!("Motel walk interrupted at {p:?}");
        exit.write(AppExit::error());
        return;
    }
    if let Some(stage) = demo.steps.pop_front()
        && let Err(e) = demo.handle(&mut commands, &mut exp, stage)
    {
        eprintln!("Motel visit at {stage:?}, player {p:?}: {e}");
        exit.write(AppExit::error());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exterior_route_can_round_both_ends_without_entering_a_guest_room() {
        for address in [Point::new(44091, -221486), Point::new(75180, -195394)] {
            let (world, demo) = MotelDemo::build(42, Some(address)).unwrap();
            let visit = &demo.visit;
            let mut last = visit.street;
            for next in visit
                .front
                .iter()
                .chain(&visit.rear)
                .map(|g| g.outside)
                .chain([visit.street])
            {
                let path = route_in_rectangle(last, next, false, visit.route_bounds, |p, q| {
                    visit.outside.contains(&q) && world.can_step_between(p, q)
                })
                .unwrap();
                assert_eq!(path.back(), Some(&next));
                assert!(path.iter().all(|&p| visit.site.space_at(42, p).is_none()));
                last = next;
            }
            assert!(!world.door_locked_at(grade(visit.selected.entrance)));
            assert!(!world.door_locked_at(grade(visit.selected.bath_door)));
            assert!(world.door_locked_at(grade(visit.locked.entrance)));
        }
    }
}
