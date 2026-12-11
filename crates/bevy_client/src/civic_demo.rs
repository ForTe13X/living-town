//! Native walkthrough of a branch library from road frontage to secured rooms.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};

use bevy::prelude::*;
use serde_json::{Value, json};
use worldgen::{
    ChunkCoord, CivicSite, CivicTile, Feature, Point, PropSlot, RoomKind, Terrain,
    regional::RegionalWorld,
    storeys::{BuildingStoreys, FloorCellKind, StoreyPosition, plan_building},
};

use super::{
    ActionResult, ActiveKit, Expedition, Sandbox, capture_frame, finished_demo_capture, ground,
    interact, manhattan, restore, route_between, save_expedition,
};

const CAPTURES: [&str; 5] = [
    "01-library-street-and-grounds.png",
    "02-library-public-approach.png",
    "03-library-reading-room.png",
    "04-library-staff-and-service.png",
    "05-library-returned-to-street.png",
];
const EVENING_CAPTURES: [&str; 3] = [
    "01-library-meeting-wing-entrance.png",
    "02-library-meeting-and-washroom.png",
    "03-library-evening-return.png",
];
const CARDINAL: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Clone, Copy, Debug)]
struct Gate {
    name: &'static str,
    door: Point,
    outside: Point,
    inside: Point,
}

struct MeetingWing {
    entry: Gate,
    partition: Gate,
    bath_fixtures: Vec<FixtureProbe>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FixtureProbe {
    approach: Point,
    fixture: PropSlot,
}

struct SaveExpectation {
    position: Point,
    open: Vec<Point>,
    closed: Vec<Point>,
    inaccessible: Vec<Point>,
}

impl SaveExpectation {
    fn isolated(&self, visit: &Visit, world: &Sandbox) -> bool {
        self.closed
            .iter()
            .all(|&door| !world.door_open(door) && !world.is_walkable(door))
            && self
                .inaccessible
                .iter()
                .all(|&point| visit.route(world, point).is_none())
    }
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Walk(Point),
    Grounds(Point),
    Closed(Gate),
    Open(Gate),
    CheckFurniture(FixtureProbe),
    CheckWashroom,
    SaveReload,
    Frame(usize),
    Capture(usize),
}

struct Visit {
    site: CivicSite,
    structure: BuildingStoreys,
    public: Gate,
    rear: Gate,
    washroom: Gate,
    staff: Gate,
    service: Gate,
    reading: Point,
    meeting: Point,
    wing: Option<MeetingWing>,
    fixture: PropSlot,
    checked_chunks: BTreeSet<ChunkCoord>,
    tile_counts: BTreeMap<String, usize>,
    preexisting_land_use: BTreeMap<String, usize>,
    grade: [u16; 2],
}

impl Visit {
    fn captures(&self) -> &'static [&'static str] {
        if self.wing.is_some() {
            &EVENING_CAPTURES
        } else {
            &CAPTURES
        }
    }

    fn save_expectation(&self) -> SaveExpectation {
        if let Some(wing) = &self.wing {
            SaveExpectation {
                position: self.washroom.inside,
                open: vec![wing.entry.door, self.washroom.door],
                closed: vec![
                    wing.partition.door,
                    self.public.door,
                    self.rear.door,
                    self.staff.door,
                    self.service.door,
                ],
                inaccessible: vec![self.reading, self.staff.inside, self.service.inside],
            }
        } else {
            SaveExpectation {
                position: self.staff.inside,
                open: vec![self.public.door, self.washroom.door, self.staff.door],
                closed: vec![self.service.door, self.rear.door],
                inaccessible: vec![self.service.inside],
            }
        }
    }

    fn is_local(&self, point: Point) -> bool {
        let site = self.site;
        (site.min.x.min(site.access.x) - 3..site.max.x.max(site.access.x) + 4).contains(&point.x)
            && (site.min.y.min(site.access.y) - 3..site.max.y.max(site.access.y) + 4)
                .contains(&point.y)
    }

    fn route(&self, world: &Sandbox, to: Point) -> Option<VecDeque<Point>> {
        route_between(world.player(), to, false, |point| {
            self.is_local(point) && world.is_walkable(point)
        })
    }
}

#[derive(Resource)]
pub(super) struct CivicDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    started: SystemTime,
    delay: f32,
    previous: Point,
    expected: VecDeque<Point>,
    walk: Vec<Point>,
    closed_gates: Vec<Value>,
    opened: Vec<Point>,
    saved: Option<Point>,
    furniture_blocked: Vec<FixtureProbe>,
    views: Vec<Value>,
    waiting: bool,
}

impl CivicDemo {
    pub(super) fn build(seed: u64) -> Option<(Sandbox, Self)> {
        Self::build_visit(seed, false)
    }

    pub(super) fn build_evening(seed: u64) -> Option<(Sandbox, Self)> {
        Self::build_visit(seed, true)
    }

    fn build_visit(seed: u64, evening: bool) -> Option<(Sandbox, Self)> {
        let mut selected = None;
        let world = Sandbox::new_region_at(seed, |region| {
            let mut sites = region.civic_sites().to_vec();
            sites.sort_unstable_by_key(|site| {
                let [dx, dy] = site.forward;
                let front_visible = dx + dy < 0;
                let wing_visible = site.meeting_entrance.is_some_and(|door| {
                    adjacent(door).any(|point| {
                        site.tile(point) == Some(CivicTile::Path)
                            && point.x + point.y > door.x + door.y
                    })
                });
                let visible = if evening { wing_visible } else { front_visible };
                (!visible, manhattan(region.spawn(), site.access), site.id)
            });
            let visit = sites
                .into_iter()
                .find_map(|site| select(region, site, evening))?;
            let start = visit.site.access;
            selected = Some(visit);
            Some(start)
        })?;
        let visit = selected?;
        let initial = visit.site.access;
        let stages = if let Some(wing) = &visit.wing {
            evening_script(&visit, wing)
        } else {
            script(&visit)
        };
        Some((
            world,
            Self {
                visit,
                stages,
                started: SystemTime::now(),
                delay: 0.9,
                previous: initial,
                expected: VecDeque::new(),
                walk: vec![initial],
                closed_gates: Vec::new(),
                opened: Vec::new(),
                saved: None,
                furniture_blocked: Vec::new(),
                views: Vec::new(),
                waiting: false,
            },
        ))
    }

    fn observe_walk(&mut self, world: &Sandbox) -> Result<(), &'static str> {
        let next = world.player();
        if world.player_level() != 0 {
            return Err("ground-level visit changed storey");
        }
        if next != self.previous {
            if manhattan(self.previous, next) != 1 || self.expected.pop_front() != Some(next) {
                return Err("movement did not follow the scheduled cardinal route");
            }
            self.walk.push(next);
            self.previous = next;
        }
        Ok(())
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<CivicDemo>>,
    mut expedition: ResMut<Expedition>,
    kit: Res<ActiveKit>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if let Err(error) = demo.observe_walk(&expedition.world) {
        eprintln!("Library movement failed: {error}");
        exit.write(AppExit::error());
        return;
    }
    if !expedition.path.is_empty() {
        return;
    }
    if !demo.expected.is_empty() {
        eprintln!("The library walk stopped before its next destination");
        exit.write(AppExit::error());
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting {
        if demo
            .visit
            .captures()
            .iter()
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), demo.started))
        {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The library captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    let stage = demo.stages.pop_front();
    let result = match stage {
        Some(stage) => take_stage(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo, kit.0.name()),
    };
    if let Err(error) = result {
        eprintln!("Library visit failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut CivicDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let visit = &demo.visit;
    let player = expedition.world.player();
    demo.delay = match stage {
        Stage::Walk(to) | Stage::Grounds(to) => {
            let world = &expedition.world;
            let path = if matches!(stage, Stage::Grounds(_)) {
                route_between(player, to, false, |point| {
                    public_path(visit.site, point) && world.is_walkable(point)
                })
            } else {
                visit.route(world, to)
            }
            .ok_or("the library route is blocked")?;
            demo.expected.clone_from(&path);
            expedition.path = path;
            0.12
        }
        Stage::Closed(gate) => {
            if player != gate.outside
                || expedition.world.door_open(gate.door)
                || expedition.world.interaction_feature(gate.door) != Some(Feature::Door)
                || !blocked_step(&mut expedition.world, gate.door)
                || visit.route(&expedition.world, gate.inside).is_some()
            {
                return Err("a closed gate allowed a cardinal step or an alternate route");
            }
            demo.closed_gates.push(json!({
                "gate": gate.name,
                "door": gate.door,
                "probe": gate.outside,
                "roomBeyondDoor": gate.inside,
                "openDoorsAtCheck": demo.opened,
                "cardinalStepBlocked": true,
                "localBypassBlocked": true,
            }));
            0.18
        }
        Stage::Open(gate) => {
            if player != gate.outside
                || manhattan(player, gate.door) != 1
                || interact(expedition, gate.door) != ActionResult::DoorOpened
                || !expedition.world.is_walkable(gate.door)
            {
                return Err("the planned door could not be opened through ordinary interaction");
            }
            let path = visit
                .route(&expedition.world, gate.inside)
                .ok_or("the opened door has no route")?;
            if !path.contains(&gate.door) {
                return Err("the room route bypassed the door just opened");
            }
            demo.opened.push(gate.door);
            0.16
        }
        Stage::CheckFurniture(probe) => {
            if player != probe.approach
                || expedition.world.active_interior() != Some(&visit.structure)
                || !blocked_step(&mut expedition.world, probe.fixture.point)
            {
                return Err("a library fixture did not block an ordinary cardinal step");
            }
            demo.furniture_blocked.push(probe);
            0.18
        }
        Stage::CheckWashroom => {
            let world = &expedition.world;
            let entry = visit
                .wing
                .as_ref()
                .map_or(visit.public.door, |wing| wing.entry.door);
            if player != visit.washroom.inside
                || world
                    .active_interior()
                    .and_then(|plan| plan.floor(0))
                    .and_then(|floor| floor.cell(player))
                    != Some(FloorCellKind::Room(RoomKind::Bath))
                || demo.opened != [entry, visit.washroom.door]
                || [visit.staff, visit.service, visit.rear]
                    .iter()
                    .any(|gate| world.door_open(gate.door) || world.is_walkable(gate.door))
            {
                return Err(
                    "the public washroom did not admit a visitor independently of staff access",
                );
            }
            if visit.wing.is_some() {
                let expected = visit.save_expectation();
                if !expected.isolated(visit, world) {
                    return Err("the washroom allowed a route through the closed library boundary");
                }
            }
            0.18
        }
        Stage::SaveReload => {
            let expected = visit.save_expectation();
            let state = expedition
                .world
                .to_json()
                .map_err(|_| "could not serialize the library visit")?;
            if player != expected.position
                || demo.opened != expected.open
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || expedition.world.player() != player
                || expedition.world.player_level() != 0
                || expedition.world.active_interior() != Some(&visit.structure)
                || expedition.world.to_json().ok().as_ref() != Some(&state)
                || !demo
                    .opened
                    .iter()
                    .all(|&door| expedition.world.door_open(door))
                || !expected.isolated(visit, &expedition.world)
                || demo
                    .furniture_blocked
                    .iter()
                    .any(|probe| expedition.world.is_walkable(probe.fixture.point))
                || !visit.checked_chunks.iter().all(|&coord| {
                    expedition
                        .world
                        .civic_sites_in_chunk(coord)
                        .contains(&visit.site)
                })
            {
                return Err(
                    "reload changed library location, open doors, closed boundaries, or fixtures",
                );
            }
            demo.saved = Some(player);
            0.5
        }
        Stage::Frame(index) => {
            let site = visit.site;
            let center = ground(site.min).midpoint(ground(site.max));
            let (focus, zoom, status) = if let Some(wing) = &visit.wing {
                match index {
                    0 => (
                        center.lerp(ground(wing.entry.door), 0.29),
                        2.14,
                        "The meeting wing has its own path and exterior entrance.",
                    ),
                    1 => (
                        ground(visit.meeting).lerp(ground(visit.washroom.inside), 0.42),
                        1.59,
                        "The meeting wing and washroom remain usable with the main library closed.",
                    ),
                    _ => (
                        center.lerp(ground(site.access), 0.29),
                        2.08,
                        "The meeting route returned to the road with the main library still closed.",
                    ),
                }
            } else {
                match index {
                    0 => (
                        center.lerp(ground(site.access), 0.28),
                        2.34,
                        "A local road leads to the branch library and its maintained grounds.",
                    ),
                    1 => (
                        ground(site.access).lerp(ground(site.id), 0.63),
                        1.62,
                        "The public path reaches the entrance. The rear staff entry is closed.",
                    ),
                    2 => (
                        ground(player).lerp(ground(visit.meeting), 0.33),
                        1.74,
                        "The reading and meeting rooms share a public route.",
                    ),
                    3 => (
                        ground(visit.staff.door).midpoint(ground(visit.service.door)),
                        1.65,
                        "The staff room restored with its door open. Service access required a separate interaction.",
                    ),
                    _ => (
                        center.lerp(ground(site.access), 0.30),
                        2.08,
                        "Staff can leave through the rear entrance and use their path to the road.",
                    ),
                }
            };
            expedition.camera_focus = Some(focus);
            expedition.zoom = zoom;
            expedition.status = status.into();
            0.9
        }
        Stage::Capture(index) => {
            let name = visit.captures()[index];
            capture_frame(commands, expedition, name);
            demo.views.push(json!({
                "image": name,
                "position": player,
                "cameraScale": expedition.camera_scale,
            }));
            0.28
        }
    };
    Ok(())
}

fn script(visit: &Visit) -> VecDeque<Stage> {
    use Stage::{Capture, Closed, Frame, Grounds, Open, Walk};
    let staff_exit = Gate {
        outside: visit.rear.inside,
        inside: visit.rear.outside,
        ..visit.rear
    };

    VecDeque::from([
        Frame(0),
        Capture(0),
        Grounds(visit.rear.outside),
        Closed(visit.rear),
        Grounds(visit.public.outside),
        Frame(1),
        Capture(1),
        Closed(visit.public),
        Open(visit.public),
        Walk(visit.public.inside),
        Walk(visit.reading),
        Stage::CheckFurniture(FixtureProbe {
            approach: visit.reading,
            fixture: visit.fixture,
        }),
        Frame(2),
        Capture(2),
        Walk(visit.meeting),
        Walk(visit.washroom.outside),
        Closed(visit.washroom),
        Open(visit.washroom),
        Walk(visit.washroom.inside),
        Stage::CheckWashroom,
        Walk(visit.service.outside),
        Closed(visit.service),
        Walk(visit.staff.outside),
        Closed(visit.staff),
        Open(visit.staff),
        Walk(visit.staff.inside),
        Stage::SaveReload,
        Walk(visit.service.outside),
        Closed(visit.service),
        Open(visit.service),
        Walk(visit.service.inside),
        Frame(3),
        Capture(3),
        Walk(staff_exit.outside),
        Open(staff_exit),
        Walk(staff_exit.inside),
        Grounds(visit.site.access),
        Frame(4),
        Capture(4),
    ])
}

fn evening_script(visit: &Visit, wing: &MeetingWing) -> VecDeque<Stage> {
    use Stage::{Capture, Closed, Frame, Grounds, Open, Walk};

    let mut stages = VecDeque::from([
        Frame(0),
        Capture(0),
        Grounds(wing.entry.outside),
        Closed(wing.entry),
        Open(wing.entry),
        Walk(wing.entry.inside),
        Walk(visit.meeting),
        Walk(wing.partition.outside),
        Closed(wing.partition),
        Walk(visit.washroom.outside),
        Closed(visit.washroom),
        Open(visit.washroom),
        Walk(visit.washroom.inside),
        Stage::CheckWashroom,
    ]);
    for &probe in &wing.bath_fixtures {
        stages.extend([Walk(probe.approach), Stage::CheckFurniture(probe)]);
    }
    stages.extend([
        Walk(visit.washroom.inside),
        Stage::SaveReload,
        Frame(1),
        Capture(1),
        Walk(wing.entry.inside),
        Walk(wing.entry.outside),
        Grounds(visit.site.access),
        Frame(2),
        Capture(2),
    ]);
    stages
}

fn finish(expedition: &Expedition, demo: &mut CivicDemo, kit: &str) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let site = visit.site;
    let expected = visit.save_expectation();
    let crossed = |sequence: [Point; 3]| demo.walk.windows(3).any(|step| step == sequence);
    let seam_steps: Vec<_> = demo
        .walk
        .windows(2)
        .filter(|step| step[0].chunk() != step[1].chunk())
        .map(|step| [step[0], step[1]])
        .collect();
    if world.player() != site.access
        || world.active_interior().is_some()
        || !demo.opened.iter().all(|&door| world.door_open(door))
        || demo.saved != Some(expected.position)
        || demo.views.len() != visit.captures().len()
        || !demo.walk.contains(&visit.meeting)
    {
        return Err("the visit did not restore its saved room and return to its road frontage");
    }
    let mut report = json!({
        "seed": world.seed(),
        "version": world.generation_version(),
        "kit": kit,
        "site": site.id,
        "bounds": {"min": site.min, "maxExclusive": site.max},
        "forward": site.forward,
        "streetStart": site.access,
        "streetReturn": world.player(),
        "meeting": visit.meeting,
        "yardAndRoomTileCounts": visit.tile_counts,
        "atlasLandUseBeforeCivicOverlay": visit.preexisting_land_use,
        "gradeMetres": {"low": visit.grade[0], "high": visit.grade[1], "span": visit.grade[1] - visit.grade[0]},
        "checkedChunks": visit.checked_chunks,
        "walk": demo.walk,
        "steps": demo.walk.len() - 1,
        "chunkBoundarySteps": seam_steps,
        "closedGateChecks": demo.closed_gates,
        "fixtureChecks": demo.furniture_blocked.iter().map(|probe| json!({
            "point": probe.fixture.point, "role": format!("{:?}", probe.fixture.role),
            "from": probe.approach, "cardinalStepBlocked": true,
        })).collect::<Vec<_>>(),
        "restoredPose": demo.saved,
        "savedOpenDoors": expected.open,
        "savedClosedDoors": expected.closed,
        "saveBytesRoundTrip": true,
        "openedDoorsAtExit": demo.opened,
        "views": demo.views,
    });
    if let Some(wing) = &visit.wing {
        let entry = [wing.entry.outside, wing.entry.door, wing.entry.inside];
        let departure = [wing.entry.inside, wing.entry.door, wing.entry.outside];
        let bath = [
            visit.washroom.outside,
            visit.washroom.door,
            visit.washroom.inside,
        ];
        if demo.opened != expected.open
            || demo.closed_gates.len() != 3
            || demo.furniture_blocked != wing.bath_fixtures
            || !crossed(entry)
            || !crossed(departure)
            || !crossed(bath)
            || expected.closed.iter().any(|&door| world.door_open(door))
        {
            return Err("the meeting route did not preserve an independent library boundary");
        }
        report["variant"] = json!("after_hours_meeting");
        report["actualMeetingEntry"] = json!(entry);
        report["actualMeetingExit"] = json!(departure);
        report["actualWashroomEntry"] = json!(bath);
        report["publicWashroom"] = json!({
            "door": visit.washroom.door, "position": visit.washroom.inside,
            "allStaffAndServiceDoorsClosedAtEntry": true,
            "mainLibraryClosedAtEntry": true,
        });
        report["closedLibraryPartition"] = json!(wing.partition.door);
        report["isolatedFrom"] = json!(expected.inaccessible);
    } else {
        let entry = [visit.public.outside, visit.public.door, visit.public.inside];
        let departure = [visit.rear.inside, visit.rear.door, visit.rear.outside];
        if demo.opened
            != [
                visit.public.door,
                visit.washroom.door,
                visit.staff.door,
                visit.service.door,
                visit.rear.door,
            ]
            || demo.furniture_blocked.as_slice()
                != [FixtureProbe {
                    approach: visit.reading,
                    fixture: visit.fixture,
                }]
            || demo.closed_gates.len() != 6
            || seam_steps.is_empty()
            || ![
                visit.reading,
                visit.washroom.inside,
                visit.staff.inside,
                visit.service.inside,
            ]
            .iter()
            .all(|point| demo.walk.contains(point))
            || !crossed(entry)
            || !crossed(departure)
        {
            return Err("the library route did not visit each room and use both exterior routes");
        }
        report["variant"] = json!("open_meeting");
        report["reading"] = json!(visit.reading);
        report["publicWashroom"] = json!({"door": visit.washroom.door, "position": visit.washroom.inside, "allStaffAndServiceDoorsClosedAtEntry": true});
        report["staff"] = json!(visit.staff.inside);
        report["service"] = json!(visit.service.inside);
        report["fixture"] = json!({"point": visit.fixture.point, "role": format!("{:?}", visit.fixture.role), "blocked": true});
        report["actualPublicEntry"] = json!(entry);
        report["actualRearStaffExit"] = json!(departure);
    }
    fs::write(
        expedition.capture_dir.join("civic-report.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write civic-report.json")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

fn adjacent(point: Point) -> impl Iterator<Item = Point> {
    CARDINAL
        .into_iter()
        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn at_grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn blocked_step(world: &mut Sandbox, target: Point) -> bool {
    let from = world.player();
    manhattan(from, target) == 1
        && !world.is_walkable(target)
        && !world.step(target.x - from.x, target.y - from.y)
        && world.player() == from
}

fn public_path(site: CivicSite, point: Point) -> bool {
    point == site.access || site.tile(point) == Some(CivicTile::Path)
}

fn select(region: &RegionalWorld, site: CivicSite, evening: bool) -> Option<Visit> {
    let meeting_doors = site.meeting_entrance.zip(site.meeting_door);
    if evening != meeting_doors.is_some() {
        return None;
    }
    let building = site.plan();
    let structure = plan_building(&building);
    let floor = structure.floor(0)?;
    let mut gates = vec![
        site.id,
        site.staff_entrance,
        site.staff_door,
        site.service_door,
        site.washroom_door,
    ];
    if let Some((entry, partition)) = meeting_doors {
        gates.extend([entry, partition]);
    }
    gates.sort_unstable();
    if gates.windows(2).any(|pair| pair[0] == pair[1])
        || gates.into_iter().any(|door| {
            floor.cell(door) != Some(FloorCellKind::Door)
                || region.tile(door).feature != Some(Feature::Door)
        })
        || region.tile(site.access).terrain != Terrain::Road
    {
        return None;
    }
    let exterior = |point| {
        public_path(site, point) && region.tile(point).walkable() && floor.cell(point).is_none()
    };
    let public_side = adjacent(site.id).find(|&point| exterior(point))?;
    let rear_side = adjacent(site.staff_entrance).find(|&point| exterior(point))?;
    route_between(site.access, rear_side, false, exterior)?;
    route_between(rear_side, public_side, false, exterior)?;
    let public_cells = structure.reachable_cells(at_grade(site.id), |door| door.point == site.id);
    let reachable = |point| public_cells.contains(&at_grade(point));
    let public_inside = adjacent(site.id).find(|&point| reachable(point))?;
    let staff = room_gate(
        &structure,
        site.id,
        site.staff_door,
        "staff",
        RoomKind::Staff,
    )?;
    let service = room_gate(
        &structure,
        site.id,
        site.service_door,
        "service",
        RoomKind::Service,
    )?;
    let washroom_entry = meeting_doors.map_or(site.id, |(entry, _)| entry);
    let washroom = room_gate(
        &structure,
        washroom_entry,
        site.washroom_door,
        "public_washroom",
        RoomKind::Bath,
    )?;
    let rear_inside = adjacent(site.staff_entrance).find(|&point| {
        floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Staff))
            && floor.props.iter().all(|prop| prop.point != point)
    })?;
    let reading_kind = Some(FloorCellKind::Room(RoomKind::Reading));
    let (reading, fixture) = floor
        .props
        .iter()
        .copied()
        .filter(|prop| floor.cell(prop.point) == reading_kind)
        .flat_map(|prop| adjacent(prop.point).map(move |point| (point, prop)))
        .filter(|&(point, _)| reachable(point) && floor.cell(point) == reading_kind)
        .min_by_key(|&(point, prop)| (manhattan(point, site.id).abs_diff(9), point, prop.point))?;
    let (wing, meeting_cells) = if let Some((entry, partition)) = meeting_doors {
        let entry_side = adjacent(entry).find(|&point| exterior(point))?;
        route_between(site.access, entry_side, false, exterior)?;
        let cells = structure.reachable_cells(at_grade(entry), |door| door.point == entry);
        let inside_wing = |point| cells.contains(&at_grade(point));
        if cells.contains(&at_grade(reading)) {
            return None;
        }
        let bath_access = structure.reachable_cells(at_grade(entry), |door| {
            door.point == entry || door.point == washroom.door
        });
        if [reading, staff.inside, service.inside]
            .iter()
            .any(|&point| bath_access.contains(&at_grade(point)))
        {
            return None;
        }
        let bath = Some(FloorCellKind::Room(RoomKind::Bath));
        let bath_fixtures = floor
            .props
            .iter()
            .copied()
            .filter(|fixture| floor.cell(fixture.point) == bath)
            .map(|fixture| {
                let approach = adjacent(fixture.point).find(|&point| {
                    floor.cell(point) == bath && bath_access.contains(&at_grade(point))
                })?;
                Some(FixtureProbe { approach, fixture })
            })
            .collect::<Option<Vec<_>>>()?;
        if bath_fixtures.is_empty() {
            return None;
        }
        let wing = MeetingWing {
            entry: Gate {
                name: "meeting_exterior",
                door: entry,
                outside: entry_side,
                inside: adjacent(entry).find(|&point| inside_wing(point))?,
            },
            partition: Gate {
                name: "meeting_to_library",
                door: partition,
                outside: adjacent(partition).find(|&point| inside_wing(point))?,
                inside: adjacent(partition).find(|&point| reachable(point))?,
            },
            bath_fixtures,
        };
        (Some(wing), cells)
    } else {
        (None, public_cells)
    };
    let meeting = floor
        .cells
        .iter()
        .filter_map(|cell| {
            (cell.kind == FloorCellKind::Room(RoomKind::Meeting)
                && meeting_cells.contains(&at_grade(cell.point)))
            .then_some(cell.point)
        })
        .min_by_key(|&point| {
            let reference = wing.as_ref().map_or(reading, |wing| wing.entry.inside);
            (manhattan(point, reference).abs_diff(3), point)
        })?;

    let mut counts = BTreeMap::new();
    let mut preexisting_land_use = BTreeMap::new();
    let access_grade = region.atlas().sample(site.access)?.elevation_m;
    let mut grade = [access_grade; 2];
    let mut by_chunk = BTreeMap::<_, Vec<_>>::new();
    for (point, tile) in site.tiles() {
        let context = region.atlas().sample(point)?;
        *preexisting_land_use
            .entry(format!("{:?}", context.land_use))
            .or_default() += 1;
        grade[0] = grade[0].min(context.elevation_m);
        grade[1] = grade[1].max(context.elevation_m);
        *counts.entry(format!("{tile:?}")).or_default() += 1;
        by_chunk
            .entry(point.chunk())
            .or_default()
            .push((point, tile));
    }
    if by_chunk.len() < 2 {
        return None;
    }
    for (&coord, points) in &by_chunk {
        if !region.civic_sites_in_chunk(coord).contains(&site) {
            return None;
        }
        let chunk = region.chunk(coord);
        if points.iter().any(|&(point, _)| {
            region.civic_site_at(point) != Some(site)
                || chunk.tile(point) != Some(region.tile(point))
        }) {
            return None;
        }
        if building.tiles.iter().any(|point| point.chunk() == coord)
            && !region.buildings_in_chunk(coord).contains(&building)
        {
            return None;
        }
    }

    Some(Visit {
        site,
        structure,
        public: Gate {
            name: "public",
            door: site.id,
            outside: public_side,
            inside: public_inside,
        },
        rear: Gate {
            name: "rear_staff",
            door: site.staff_entrance,
            outside: rear_side,
            inside: rear_inside,
        },
        washroom,
        staff,
        service,
        reading,
        meeting,
        wing,
        fixture,
        checked_chunks: by_chunk.into_keys().collect(),
        tile_counts: counts,
        preexisting_land_use,
        grade,
    })
}

fn room_gate(
    structure: &BuildingStoreys,
    entrance: Point,
    door: Point,
    name: &'static str,
    room: RoomKind,
) -> Option<Gate> {
    let start = at_grade(entrance);
    let floor = structure.floor(0)?;
    let public = structure.reachable_cells(start, |position| position == start);
    let open = structure.reachable_cells(start, |position| {
        position == start || position.point == door
    });
    let outside = adjacent(door).find(|&point| public.contains(&at_grade(point)))?;
    let inside = adjacent(door).find(|&point| {
        floor.cell(point) == Some(FloorCellKind::Room(room))
            && open.contains(&at_grade(point))
            && !public.contains(&at_grade(point))
    })?;
    Some(Gate {
        name,
        door,
        outside,
        inside,
    })
}
