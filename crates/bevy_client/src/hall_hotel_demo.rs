use super::*;
use crate::lodging_path::at;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::SystemTime,
};
use worldgen::{
    PropRole,
    hall_hotel::{HallHotelProgram as Program, HallHotelSite, HallHotelSpace as Space},
    hotel::HotelGuest,
    regional::{HallHotelBuilding, HotelRoadFrontage, RegionalWorld},
    storeys::{FloorEdgeKind as Kind, StoreyPosition as At},
};
#[path = "hall_hotel_demo/path.rs"]
mod path;
fn player(w: &Sandbox) -> At {
    at(w.player(), w.player_level())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    Street,
    Hall,
    Dining,
    Kitchen,
    Landing,
    Gallery,
    WindowNear,
    WindowFar,
    Bed,
    Bath,
    Restored,
    Exit,
    Return,
    Cold,
}
impl Frame {
    fn picture(self) -> (&'static str, &'static str) {
        match self {
            Self::Cold => (
                "01-cold-doorway.png",
                "Previously visited guest room and bath, seen beyond the closed door.",
            ),
            Self::WindowNear => (
                "13-at-window.png",
                "The same exterior pane from beside the window.",
            ),
            Self::WindowFar => (
                "12-window-from-door.png",
                "The guest room window seen from its entry.",
            ),
            Self::Street => (
                "01-street.png",
                "The shared hall opens directly onto the street approach.",
            ),
            Self::Hall => (
                "02-grade-hall.png",
                "One public hall serves the guestrooms.",
            ),
            Self::Dining => (
                "03-dining-room.png",
                "Tables open onto the restaurant aisle.",
            ),
            Self::Kitchen => (
                "04-working-kitchen.png",
                "Standing at the working side of the kitchen line.",
            ),
            Self::Landing => (
                "05-middle-landing.png",
                "At the first upper landing between two flights.",
            ),
            Self::Gallery => (
                "06-upper-gallery.png",
                "The guest door opens directly off the upper hall.",
            ),
            Self::Bed => (
                "07-guest-room.png",
                "The guest entry is secured from the inside.",
            ),
            Self::Bath => (
                "08-private-bath.png",
                "Inside the attached private bathroom.",
            ),
            Self::Restored => (
                "09-restored-room.png",
                "Bedside position, guest latch and bathroom door restored.",
            ),
            Self::Exit => (
                "10-alternate-exit.png",
                "Outside a different door of the shared ground-floor hall.",
            ),
            Self::Return => (
                "11-back-at-street.png",
                "Back at the original street after two storeys.",
            ),
        }
    }
}
enum Stop {
    CloseBath,
    CloseSuite,
    DoorwaySave,
    ColdVerify,
    ColdFinish,
    Sight(u8),
    Walk(VecDeque<At>),
    Pass(At, At, At),
    Secure(At, At),
    Flight(At, At),
    Frame(Frame, Option<Point>),
    Photo(Frame),
    Save,
    Outside,
    Finish,
}
#[derive(Resource)]
pub(super) struct HallTour {
    site: HallHotelSite,
    street: Point,
    curb: HotelRoadFrontage,
    guest: HotelGuest,
    bed: At,
    window: (Point, Point),
    alternate: (Point, Point),
    steps: VecDeque<Stop>,
    pending: VecDeque<At>,
    walk: Vec<At>,
    events: Vec<Value>,
    photos: Vec<Value>,
    latches: BTreeMap<At, bool>,
    saved: usize,
    delay: f32,
    started: SystemTime,
    finished: bool,
}
impl HallTour {
    pub(super) fn finished(&self) -> bool {
        self.finished
    }
    pub(super) fn from_checkpoint(program: Program, path: &Path) -> Option<(Sandbox, Self)> {
        let world = load_world(path).ok()?;
        let here = player(&world);
        let sandbox_world::WorldSource::Region(r) = world.worldgen() else {
            return None;
        };
        let h = r.hall_hotel_building_on(here.point, here.level)?;
        let (_, mut tour) = Self::build(world.seed(), program, Some(h.site.entrance))?;
        if here != at(tour.guest.outside, tour.guest.level) {
            return None;
        }
        tour.steps = VecDeque::from([
            Stop::ColdVerify,
            Stop::Frame(Frame::Cold, Some(tour.guest.entrance)),
            Stop::ColdFinish,
        ]);
        tour.walk = vec![here];
        Some((world, tour))
    }
    pub(super) fn build(
        seed: u64,
        wanted: Program,
        address: Option<Point>,
    ) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::new(seed)?;
        let (b, plan) = if let Some(p) = address {
            let b = region.hall_hotel_building_on(p, 0)?;
            (b, path::select(seed, b)?)
        } else {
            let b = region.first_hall_hotel(wanted)?;
            if let Some(it) = path::select(seed, b) {
                (b, it)
            } else {
                region
                    .hall_hotels()
                    .iter()
                    .filter(|b| b.site.program == wanted)
                    .find_map(|b| Some((b, path::select(seed, b)?)))?
            }
        };
        if b.site.program != wanted {
            return None;
        }
        let site = b.site;
        let street = b.street;
        let curb = b.frontage;
        let world = Sandbox::from_region_at(region, street)?;
        let mut latches = BTreeMap::new();
        for z in 0..=2 {
            for g in site.guest_rooms(seed, z) {
                for p in [g.entrance, g.bath_door] {
                    let key = at(p, z);
                    latches.insert(key, world.door_locked_at(key));
                }
            }
        }
        let here = player(&world);
        Some((
            world,
            Self {
                site,
                street,
                curb,
                guest: plan.guest,
                bed: plan.bed,
                window: plan.window,
                alternate: plan.alternate,
                steps: plan.stops,
                walk: vec![here],
                pending: VecDeque::new(),
                events: Vec::new(),
                photos: Vec::new(),
                latches,
                saved: 0,
                delay: 1.0,
                started: SystemTime::now(),
                finished: false,
            },
        ))
    }
    pub(super) fn sunlight(&self) -> Vec3 {
        let front = -ground(self.site.inward);
        front * 25. + Vec3::new(front.z, 0., -front.x) * 18. + Vec3::Y * 39.
    }
    pub(super) fn initial_camera(&self) -> (Vec3, Vec3, f32) {
        if matches!(self.steps.front(), Some(Stop::ColdVerify)) {
            return self.camera(Frame::Cold, self.walk[0], Some(self.guest.entrance));
        }
        self.camera(Frame::Street, at(self.street, 0), None)
    }
    fn camera(&self, shot: Frame, here: At, fixture: Option<Point>) -> (Vec3, Vec3, f32) {
        let y = assembly_view::storey_elevation(worldgen::BuildingKind::Hotel, here.level);
        let actor = ground(here.point) + Vec3::Y * y;
        let front = -ground(self.site.inward);
        let along = Vec3::new(front.z, 0., -front.x);
        if shot == Frame::Street {
            let frontage = ground(self.site.entrance);
            return (
                front * 40. + along * 19. + Vec3::Y * 37.,
                frontage.lerp(ground(self.street), 0.34) - front * 2. + Vec3::Y * 1.3,
                3.25,
            );
        }
        if shot == Frame::Return {
            let (min, max) = self.site.bounds();
            let width = if self.site.program == Program::Dining34 {
                2.12
            } else {
                1.75
            };
            return (
                front * 41. + along * 19. + Vec3::Y * 25.,
                ground(min).midpoint(ground(max)) + front * 4. + Vec3::Y * 3.1,
                width * 1.19,
            );
        }
        if shot == Frame::Exit {
            let out = (ground(self.alternate.1) - ground(self.alternate.0)).normalize();
            return (
                out * 26. + Vec3::new(-out.z, 0., out.x) * 12. + Vec3::Y * 11.,
                actor + Vec3::Y * 1.,
                0.75,
            );
        }
        let target = fixture.map_or(actor, |p| ground(p) + Vec3::Y * y);
        if matches!(shot, Frame::WindowNear | Frame::WindowFar) {
            let n = (ground(self.window.1) - ground(self.window.0)).normalize();
            return (
                n * 27. + Vec3::new(-n.z, 0., n.x) * 12. + Vec3::Y * 16.,
                actor.midpoint(ground(self.window.0) + Vec3::Y * y) + Vec3::Y * 0.84,
                0.49,
            );
        }
        let look = (actor - target).normalize_or(front);
        let side = Vec3::new(-look.z, 0., look.x);
        match shot {
            Frame::Hall | Frame::Landing => (
                front * 23. + along * 14. + Vec3::Y * 14.,
                actor + Vec3::Y * 0.88,
                0.67,
            ),
            Frame::Gallery | Frame::Cold => (
                look * 18. + side * 16. + Vec3::Y * 10.,
                target.midpoint(actor) + Vec3::Y * 0.85,
                0.53,
            ),
            Frame::Bath => (
                front * 21. + along * 14. + Vec3::Y * 16.,
                actor + Vec3::Y * 0.52,
                0.37,
            ),
            _ => (
                look * 25. + side * 12. + Vec3::Y * 12.,
                target.midpoint(actor) + Vec3::Y * 0.57,
                0.43,
            ),
        }
    }
    fn action(
        &mut self,
        cmd: &mut Commands,
        exp: &mut Expedition,
        step: Stop,
        sight: assembly_view::HallSight,
        panes: &Query<&assembly_view::HallPane>,
    ) -> Result<(), &'static str> {
        let here = player(&exp.world);
        let seed = exp.world.seed();
        self.delay = match step {
            Stop::CloseBath => {
                if here != at(self.guest.bath_approach, self.guest.level)
                    || interact(exp, self.guest.bath_door) != ActionResult::DoorClosed
                {
                    return Err("bathroom door did not reclose from the guest side");
                }
                0.10
            }
            Stop::CloseSuite => {
                if here != at(self.guest.outside, self.guest.level)
                    || interact(exp, self.guest.entrance) != ActionResult::DoorClosed
                {
                    return Err("guest door did not reclose from the hall");
                }
                0.25
            }
            Stop::DoorwaySave | Stop::ColdVerify => {
                use worldgen::hotel::HotelSpace;
                let index = self.guest.index;
                if here != at(self.guest.outside, self.guest.level)
                    || [self.guest.entrance, self.guest.bath_door]
                        .into_iter()
                        .any(|p| exp.world.door_open_at(at(p, here.level)))
                    || [HotelSpace::Guest { index }, HotelSpace::Bath { index }]
                        .into_iter()
                        .any(|r| sight.state(r) != (false, true))
                {
                    return Err("closed doorway did not retain both discovered rooms");
                }
                let seen = exp.world.known_hall_rooms(self.site.entrance, here.level);
                let cold = matches!(step, Stop::ColdVerify);
                if !cold {
                    save_world(&exp.world, &exp.capture_dir.join("hall-hotel-doorway.json"))
                        .map_err(|_| "write doorway checkpoint")?;
                }
                self.events.push(json!({"type":if cold {"cold-doorway"}else{"doorway-save"},"at":here,"roomMask":seen,"guestVisible":false,"guestSeen":true,"bathVisible":false,"bathSeen":true,"entryOpen":false,"bathOpen":false}));
                0.20
            }
            Stop::ColdFinish => {
                if self.walk.len() != 1 || self.photos.len() != 1 {
                    return Err("cold view moved the player before inspection");
                }
                let report = json!({"version":exp.world.generation_version(),"seed":seed,"entrance":self.site.entrance,"guestIndex":self.guest.index,
                    "operations":self.events,"positions":self.walk,"views":self.photos});
                std::fs::write(
                    exp.capture_dir.join("hall-hotel-cold.json"),
                    serde_json::to_vec(&report).map_err(|_| "cold report encoding")?,
                )
                .map_err(|_| "write cold report")?;
                self.finished = true;
                10.
            }
            Stop::Sight(phase) => {
                use worldgen::hotel::HotelSpace;
                let index = self.guest.index;
                let guest = sight.state(HotelSpace::Guest { index });
                let bath = sight.state(HotelSpace::Bath { index });
                let expected =
                    [(false, false), (true, true), (false, true), (true, true)][usize::from(phase)];
                if here != at(self.guest.outside, self.guest.level)
                    || guest != expected
                    || bath != (false, false)
                {
                    return Err("guest/bath visibility diverged at stationary door");
                }
                self.events.push(json!({"type":"stationary-door-sight","phase":phase,"player":here,"guestVisible":guest.0,"guestSeen":guest.1,"bathVisible":bath.0,"bathSeen":bath.1}));
                if phase < 3 {
                    let result = interact(exp, self.guest.entrance);
                    if result
                        != if phase == 1 {
                            ActionResult::DoorClosed
                        } else {
                            ActionResult::DoorOpened
                        }
                    {
                        return Err("stationary door failed to operate");
                    }
                }
                0.23
            }
            Stop::Walk(path) => {
                let mut p = here;
                for &q in &path {
                    if p.level != q.level || !exp.world.can_step_between(p.point, q.point) {
                        return Err("blocked planned cardinal crossing");
                    };
                    p = q;
                }
                exp.path = path.iter().map(|p| p.point).collect();
                self.pending = path;
                exp.camera_focus = None;
                exp.zoom = 0.72;
                0.04
            }
            Stop::Pass(a, b, key) => {
                if here != a
                    || exp.world.interaction_feature_between(a.point, b.point)
                        != Some(Feature::Door)
                {
                    return Err("expected ordinary door edge");
                }
                let before = exp.world.door_open_at(key);
                let locked = exp.world.door_locked_at(key);
                if locked
                    && (key != here
                        || key != at(self.guest.entrance, self.guest.level)
                        || exp.world.toggle_door_lock(b.point) != Some(false))
                {
                    return Err("guest could not open their own saved latch");
                }
                if !before
                    && (exp.world.can_step_between(a.point, b.point)
                        || interact(exp, b.point) != ActionResult::DoorOpened)
                {
                    return Err("door failed to open");
                }
                if !exp.world.can_step_between(a.point, b.point)
                    || !exp.world.can_step_between(b.point, a.point)
                {
                    return Err("open door still blocks passage");
                }
                self.events.push(json!({"type":"door","from":a,"to":b,"anchor":key,"wasOpen":before,"wasLocked":locked,"crossable":true}));
                0.09
            }
            Stop::Secure(key, out) => {
                if key != here
                    || interact(exp, out.point) != ActionResult::DoorClosed
                    || exp.world.toggle_door_lock(out.point) != Some(true)
                {
                    return Err("guest entry did not secure");
                }
                self.events
                    .push(json!({"type":"secure","at":key,"locked":true}));
                0.08
            }
            Stop::Flight(a, b) => {
                let up = b.level > a.level;
                if here != a
                    || exp.world.stair_destination(up) != Some(b)
                    || !begin_stair(exp, up)
                    || player(&exp.world) != b
                {
                    return Err("stair destination differed");
                }
                self.pending.push_back(b);
                self.events.push(json!({"type":"flight","from":a,"to":b}));
                0.04
            }
            Stop::Frame(s, p) => {
                let (offset, focus, zoom) = self.camera(s, here, p);
                exp.studio_camera_offset = Some(offset);
                exp.camera_focus = Some(focus);
                exp.zoom = zoom;
                exp.status = s.picture().1.into();
                self.steps.push_front(Stop::Photo(s));
                0.72
            }
            Stop::Photo(s) => {
                let name = s.picture().0;
                let pane=panes.iter().find(|w|w.tile==self.window.0&&here.level==self.guest.level).map(|w|json!({"tile":w.tile,"alpha":w.alpha,"matchingCutaway":w.cutaway,"delta":[here.point.x-w.tile.x,here.point.y-w.tile.y]}));
                if matches!(s, Frame::WindowFar | Frame::WindowNear)
                    && pane.as_ref().is_none_or(|p| p["matchingCutaway"] != true)
                {
                    return Err("selected facade pane missing or wrong cutaway axis");
                }
                capture_frame(cmd, exp, name);
                self.photos.push(json!({"image":name,"position":here,"room":format!("{:?}",self.site.space_at(seed,here.point,here.level)),
                    "camera":exp.studio_camera_offset.map(|v|v.to_array()),"focus":exp.camera_focus.map(|v|v.to_array()),"zoom":exp.zoom,
                    "insideFraction":exp.world.hotel_inside_fraction(),"suiteWindow":pane}));
                0.23
            }
            Stop::Save => {
                let before = exp.world.to_json().map_err(|_| "serialization failed")?;
                if here != self.bed
                    || !save_expedition(exp)
                    || !restore(cmd, exp)
                    || player(&exp.world) != self.bed
                    || exp.world.to_json().ok() != Some(before.clone())
                {
                    return Err("save or reload changed the hotel state");
                }
                let entry = at(self.guest.entrance, here.level);
                let bath = at(self.guest.bath_door, here.level);
                for (&key, &locked) in &self.latches {
                    if exp.world.door_locked_at(key) != (locked || key == entry)
                        || exp.world.door_open_at(key) != (key == bath)
                    {
                        return Err("restored private door differs from its actual edits");
                    }
                }
                self.saved = before.len();
                self.events.push(json!({"type":"restore","at":here,"bytes":self.saved,"privateLatches":self.latches.len(),"entry":entry,"bath":bath,"entryLocked":true,"bathOpen":true}));
                0.32
            }
            Stop::Outside => {
                let (min, max) = self.site.bounds();
                let bounds = [
                    min.x.min(self.street.x) - 12,
                    max.x.max(self.street.x) + 12,
                    min.y.min(self.street.y) - 12,
                    max.y.max(self.street.y) + 12,
                ];
                let path = route_in_rectangle(here.point, self.street, false, bounds, |a, b| {
                    self.site.space_at(seed, b, 0).is_none() && exp.world.can_step_between(a, b)
                })
                .ok_or("no exterior route back to the street")?;
                self.steps
                    .push_front(Stop::Walk(path.into_iter().map(|p| at(p, 0)).collect()));
                0.05
            }
            Stop::Finish => {
                if here != at(self.street, 0)
                    || self.saved == 0
                    || self.photos.len()
                        != if self.site.program == Program::Dining34 {
                            13
                        } else {
                            11
                        }
                {
                    return Err("incomplete native visit");
                }
                let report = json!({"version":exp.world.generation_version(),"seed":seed,"program":format!("{:?}",self.site.program),"entrance":self.site.entrance,"street":self.street,"inward":self.site.inward,"alternate":self.alternate,
                    "road":format!("{:?}",self.curb.class),"link":self.curb.link,"curb":self.curb.curb,"guestIndex":self.guest.index,"bed":self.bed,"positions":self.walk,"operations":self.events,"views":self.photos,"saveBytes":self.saved});
                std::fs::write(
                    exp.capture_dir.join("hall-hotel-tour.json"),
                    serde_json::to_vec(&report).map_err(|_| "report encoding")?,
                )
                .map_err(|_| "write report")?;
                self.finished = true;
                10.
            }
        };
        Ok(())
    }
}
pub(super) fn advance(
    demo: Option<ResMut<HallTour>>,
    panes: Query<&assembly_view::HallPane>,
    mut cmd: Commands,
    mut exp: ResMut<Expedition>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    let here = player(&exp.world);
    if demo.walk.last() != Some(&here) {
        if demo.pending.pop_front() != Some(here) {
            eprintln!("Hall hotel walk left route at {here:?}");
            exit.write(AppExit::error());
            return;
        }
        demo.walk.push(here);
    }
    if exp.stair_motion.is_some() || !exp.path.is_empty() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.finished {
        if demo.photos.iter().all(|v| {
            finished_demo_capture(
                &exp.capture_dir.join(v["image"].as_str().unwrap()),
                demo.started,
            )
        }) {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0. {
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0. {
        return;
    }
    if !demo.pending.is_empty() {
        eprintln!("Interrupted common-hall walk at {here:?}");
        exit.write(AppExit::error());
        return;
    }
    let sight = assembly_view::HallSight::at(&exp.world, demo.site.entrance);
    if let Some(step) = demo.steps.pop_front()
        && let Err(error) = demo.action(&mut cmd, &mut exp, step, sight, &panes)
    {
        eprintln!("Hall hotel {here:?}: {error}");
        exit.write(AppExit::error());
    }
}
