//! Walk both normal shop-flat access programs, including a physical shop-door closure control.
use super::*;
use crate::lodging_path::at;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    time::SystemTime,
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, PropRole, RoomKind, Terrain,
    regional::{RegionalWorld, ShopAccess, ShopAccessKind},
    storeys::{FloorCellKind as Cell, FloorPlan, StairFlight, StoreyPosition as At},
};
#[path = "shop_flat_demo/fixtures.rs"]
mod fixtures;
#[path = "shop_flat_demo/path.rs"]
mod path;
#[path = "shop_flat_demo/three_homes.rs"]
mod three_homes;
use path::Visit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Program {
    Exterior,
    Business,
    Rear,
    Transverse,
    Gallery,
    GalleryOther,
    GalleryThree,
    GalleryHall,
    GalleryLiving,
}

impl Program {
    fn three_homes(self) -> bool {
        matches!(
            self,
            Self::GalleryThree | Self::GalleryHall | Self::GalleryLiving
        )
    }
    fn matches(self, access: &ShopAccess) -> bool {
        match self {
            Self::Exterior => {
                access.kind == ShopAccessKind::ExteriorStair
                    && !access.rises_toward_frontage()
                    && !access.is_transverse_rear_court()
            }
            Self::Business => access.kind == ShopAccessKind::ThroughSales,
            Self::Rear => access.rises_toward_frontage(),
            Self::Transverse => access.is_transverse_rear_court() && !access.has_shared_gallery(),
            Self::Gallery | Self::GalleryOther => access.has_shared_gallery(),
            Self::GalleryThree | Self::GalleryHall | Self::GalleryLiving => {
                access.third_dwelling_door.is_some()
                    && access.gallery_hall_door.is_some() == (self == Self::GalleryHall)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    Street,
    Sales,
    Stock,
    Closed,
    Lane,
    RearTurn,
    Equipment,
    FlankStreet,
    SharedGallery,
    PrivateLatch,
    HallEntrance,
    ClosedThreshold,
    OpenThreshold,
    ReclosedThreshold,
    CommonHall,
    ThreeEntrances,
    PrivateBath,
    LivingRoom,
    Lower,
    Landing,
    Flat,
    Kitchen,
    Restored,
    Return,
}
impl Frame {
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Street => (
                "01-business-frontage.png",
                "Street entrance to the shop and flat.",
            ),
            Self::Sales => ("02-sales-floor.png", "The shop's counter and merchandise."),
            Self::Stock => (
                "02a-stock-display.png",
                "At the stock display on the sales floor.",
            ),
            Self::Equipment => (
                "03c-court-equipment.png",
                "The condenser is mounted above the service passage.",
            ),
            Self::Closed => (
                "03-closed-business.png",
                "Checking the stair route with the shop door shut.",
            ),
            Self::Lane => (
                "03a-side-lane.png",
                "Following the outside passage beside the shop.",
            ),
            Self::RearTurn => (
                "03b-rear-turn.png",
                "Turning at the rear to reach the stair.",
            ),
            Self::Lower => (
                "04-stair-foot.png",
                "At the foot of the residential flight.",
            ),
            Self::SharedGallery => (
                "05a-gallery-fork.png",
                "Two private entrances share this outdoor gallery.",
            ),
            Self::ClosedThreshold => ("05d-flat-from-hall-shut.png", "The third flat is closed."),
            Self::OpenThreshold => (
                "05e-flat-from-hall-open.png",
                "Looking through the open doorway from the common hall.",
            ),
            Self::ReclosedThreshold => (
                "07a-flat-from-hall-reclosed.png",
                "The third flat is closed again.",
            ),
            Self::HallEntrance => (
                "05a-common-entrance.png",
                "The gallery ends at a shared hall door.",
            ),
            Self::CommonHall => (
                "05b-common-hall.png",
                "The enclosed hall serves three flats.",
            ),
            Self::ThreeEntrances => (
                "05c-three-entrances.png",
                "The three flats have separate entrance doors.",
            ),
            Self::LivingRoom => (
                "05f-gallery-living-room.png",
                "The outdoor gallery opens directly into this living room.",
            ),
            Self::PrivateBath => ("06b-private-bath.png", "Bathroom inside the third flat."),
            Self::PrivateLatch => (
                "05b-private-latch.png",
                "The visited flat is latched from inside. Its neighbor remains shut.",
            ),
            Self::FlankStreet => (
                "04a-second-street.png",
                "A second public road reaches the rear stair.",
            ),
            Self::Landing => (
                "05-upper-landing.png",
                "The flat's private door opens from this landing.",
            ),
            Self::Flat => (
                "06-furnished-flat.png",
                "Inside the furnished upstairs dwelling.",
            ),
            Self::Kitchen => (
                "06a-flat-kitchen.png",
                "At the kitchen counter inside the flat.",
            ),
            Self::Restored => (
                "07-restored-flat.png",
                "Restored upstairs with the same door states.",
            ),
            Self::Return => (
                "08-back-on-street.png",
                "Returned to the street. The business is closed.",
            ),
        }
    }
}
enum Stop {
    Walk(At),
    Door(bool),
    Probe(bool),
    Flight(bool),
    Frame(Frame),
    Photo(Frame),
    Save,
    Cold,
    Residential(bool),
    CheckNeighbor,
    PublicAccess(bool),
    CommonDoor(bool),
    CheckPrivate(usize),
    OpenVisited,
    CloseVisited,
    Latch(bool),
    Finish,
}
#[derive(Resource)]
pub(super) struct ShopTour {
    v: Visit,
    ops: VecDeque<Stop>,
    positions: Vec<At>,
    events: Vec<Value>,
    photos: Vec<Value>,
    fixture_views: Vec<Value>,
    expected: Option<At>,
    capture_started: SystemTime,
    delay: f32,
    finished: bool,
    cold: bool,
    residential: bool,
    saved: usize,
    expected_photos: usize,
}
fn here(w: &Sandbox) -> At {
    at(w.player(), w.player_level())
}
fn walk(stops: &mut VecDeque<Stop>, points: impl IntoIterator<Item = Point>, level: i8) {
    for p in points.into_iter().skip(1) {
        stops.push_back(Stop::Walk(at(p, level)));
    }
}
impl ShopTour {
    pub(super) fn sunlight(&self) -> Vec3 {
        let front = ground(self.v.shop_outside) - ground(self.v.access.shop_entrance);
        let side = self.door_side();
        if let Some(display) = self.v.display {
            let longitudinal = if self.v.gallery.is_some() { -20. } else { 13. };
            return ground(display.outward) * 28. + front * longitudinal + Vec3::Y * 35.;
        }
        front * 32. + side * 18. + Vec3::Y * 42.
    }
    fn door_side(&self) -> Vec3 {
        self.v
            .apartment
            .windows(2)
            .find(|pair| pair[1] == self.v.door.point)
            .map_or(Vec3::X, |pair| ground(pair[0]) - ground(pair[1]))
    }
    fn arrange(v: Visit, cold: bool, initial: At) -> Self {
        let mut ops = VecDeque::new();
        let business = v.access.kind == ShopAccessKind::ThroughSales;
        let three = v.gallery.as_ref().and_then(|g| g.three.as_ref());
        if !cold {
            ops.push_back(Stop::Frame(Frame::Street));
            walk(&mut ops, v.entry_walk.iter().copied(), 0);
            ops.push_back(Stop::Door(true));
            ops.push_back(Stop::Walk(at(v.access.shop_entrance, 0)));
            walk(&mut ops, v.sales.iter().copied(), 0);
            ops.push_back(Stop::Frame(Frame::Sales));
            if v.display.is_some() && three.is_none() {
                ops.push_back(Stop::Frame(Frame::Stock));
            }
            walk(&mut ops, v.sales.iter().rev().copied(), 0);
            ops.push_back(Stop::Walk(at(v.shop_outside, 0)));
            if business {
                // Open the internal retail/stair gate through ordinary interaction
                // before the exterior door is varied in isolation.
                walk(&mut ops, v.to_stair.iter().copied(), 0);
                walk(&mut ops, v.to_stair.iter().rev().copied(), 0);
            }
            ops.extend([
                Stop::Probe(true),
                Stop::Door(false),
                Stop::Probe(false),
                Stop::Frame(Frame::Closed),
            ]);
            if business {
                ops.push_back(Stop::Door(true));
            }
            ops.push_back(Stop::Residential(true));
            for (index, &p) in v.to_stair.iter().enumerate().skip(1) {
                ops.push_back(Stop::Walk(at(p, 0)));
                if let Some(rear) = &v.rear {
                    if index == rear.lane {
                        ops.push_back(Stop::Frame(Frame::Lane));
                    } else if index == rear.turn {
                        ops.push_back(Stop::Frame(Frame::RearTurn));
                    }
                }
                if three.is_none() && v.service_stop == Some(index) {
                    ops.push_back(Stop::Frame(Frame::Equipment));
                }
            }
            ops.push_back(Stop::Frame(Frame::Lower));
            if three.is_none()
                && let Some(flank) = v.rear.as_ref().and_then(|r| r.flank_road.as_ref())
            {
                walk(&mut ops, flank.iter().copied(), 0);
                ops.push_back(Stop::Frame(Frame::FlankStreet));
                walk(&mut ops, flank.iter().rev().copied(), 0);
            }
            ops.extend([Stop::Flight(true), Stop::Frame(Frame::Landing)]);
            if let Some(t) = three {
                t.approach(&mut ops);
            } else if let Some(gallery) = &v.gallery {
                walk(&mut ops, gallery.neighbor_walk.iter().copied(), 1);
                ops.extend([Stop::CheckNeighbor, Stop::Frame(Frame::SharedGallery)]);
                walk(&mut ops, gallery.neighbor_walk.iter().rev().copied(), 1);
            }
            let start = three.map_or(1, |t| t.private_route_start);
            for &p in v.apartment.iter().skip(start) {
                ops.push_back(Stop::Walk(at(p, 1)));
                if v.gallery.as_ref().is_some_and(|g| p == g.side) {
                    ops.extend([Stop::Latch(true), Stop::Frame(Frame::PrivateLatch)]);
                    if let Some(room) = &v.living {
                        walk(&mut ops, room.route.iter().copied(), 1);
                        ops.push_back(Stop::Frame(Frame::LivingRoom));
                        walk(&mut ops, room.route.iter().rev().copied(), 1);
                    }
                }
            }
            ops.push_back(Stop::Frame(Frame::Flat));
            if let Some(rear) = &v.rear {
                walk(&mut ops, rear.kitchen.iter().copied(), 1);
                ops.push_back(Stop::Frame(Frame::Kitchen));
                walk(&mut ops, rear.kitchen.iter().rev().copied(), 1);
            }
            if let Some(t) = three {
                walk(&mut ops, t.bath.iter().copied(), 1);
                ops.push_back(Stop::Frame(Frame::PrivateBath));
                walk(&mut ops, t.bath.iter().rev().copied(), 1);
            }
            ops.push_back(Stop::Save);
        } else {
            ops.push_back(Stop::Cold);
        }
        ops.push_back(Stop::Frame(Frame::Restored));
        for &p in v.apartment.iter().rev().skip(1) {
            ops.push_back(Stop::Walk(at(p, 1)));
            if v.gallery.as_ref().is_some_and(|g| p == g.side) {
                ops.push_back(Stop::Latch(false));
            }
            if let Some(t) = three {
                if p == t.approaches[2] {
                    ops.push_back(Stop::CloseVisited);
                    if t.gate.is_some() {
                        ops.push_back(Stop::Frame(Frame::ReclosedThreshold));
                    }
                }
                if t.gate.is_some_and(|g| g.outside == p) {
                    ops.push_back(Stop::CommonDoor(false));
                }
            }
        }
        if let Some(t) = three {
            ops.push_back(Stop::PublicAccess(t.gate.is_none()));
        }
        ops.push_back(Stop::Flight(false));
        walk(&mut ops, v.to_stair.iter().rev().copied(), 0);
        ops.push_back(Stop::Residential(false));
        if business {
            ops.push_back(Stop::Door(false));
        }
        ops.push_back(Stop::Probe(false));
        walk(&mut ops, v.entry_walk.iter().rev().copied(), 0);
        ops.extend([Stop::Frame(Frame::Return), Stop::Finish]);
        let expected_photos = ops.iter().filter(|op| matches!(op, Stop::Frame(_))).count();
        Self {
            v,
            ops,
            positions: vec![initial],
            events: vec![],
            photos: vec![],
            fixture_views: vec![],
            expected: None,
            capture_started: SystemTime::now(),
            delay: 0.85,
            finished: false,
            cold,
            residential: cold,
            saved: 0,
            expected_photos,
        }
    }
    pub(super) fn build(seed: u64, kind: Program, id: Option<Point>) -> Option<(Sandbox, Self)> {
        // Keep this evidence itinerary reproducible after subsequent regional additions.
        let world = if matches!(kind, Program::Gallery | Program::GalleryOther) {
            RegionalWorld::with_version(
                seed,
                worldgen::regional::SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
            )?
        } else if kind == Program::GalleryLiving {
            RegionalWorld::with_version(
                seed,
                worldgen::regional::GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION,
            )?
        } else if kind.three_homes() {
            RegionalWorld::with_version(
                seed,
                worldgen::regional::THREE_FLAT_SHOP_REGION_GENERATOR_VERSION,
            )?
        } else {
            RegionalWorld::new(seed)?
        };
        let v = path::choose(&world, kind, id)?;
        let w = Sandbox::from_region_at(world, v.street)?;
        let initial = here(&w);
        Some((w, Self::arrange(v, false, initial)))
    }
    pub(super) fn resume(kind: Program, p: &Path) -> Option<(Sandbox, Self)> {
        let w = load_world(p).ok()?;
        let id = w.active_building_plan()?.id;
        let sandbox_world::WorldSource::Region(r) = w.worldgen() else {
            return None;
        };
        let v = path::choose(r, kind, Some(id))?;
        let initial = here(&w);
        if initial != v.bed {
            return None;
        }
        Some((w, Self::arrange(v, true, initial)))
    }
    pub(super) fn finished(&self) -> bool {
        self.finished
    }
    pub(super) fn initial_camera(&self) -> (Vec3, Vec3, f32) {
        self.camera(
            if self.cold {
                Frame::Restored
            } else {
                Frame::Street
            },
            self.positions[0],
        )
    }
    fn camera(&self, f: Frame, p: At) -> (Vec3, Vec3, f32) {
        let v = &self.v;
        let shop = ground(v.access.shop_entrance);
        let toe = ground(v.stairs.lower.point);
        let top = ground(v.stairs.upper.point);
        let street = (ground(v.shop_outside) - shop).normalize();
        let door_side = self.door_side();
        let outward = if street.dot(door_side).abs() > 0.8 {
            (top - toe).normalize_or(Vec3::X)
        } else {
            door_side
        };
        let elevation = |level| assembly_view::storey_elevation(BuildingKind::Shop, level);
        let actor = ground(p.point) + Vec3::Y * elevation(p.level);
        if f == Frame::LivingRoom {
            let room = v
                .living
                .as_ref()
                .expect("living room stop requires a fitted room");
            let front = ground(room.aisle) - ground(room.table);
            let side = Vec3::new(-front.z, 0., front.x);
            let offset = front * 12. + side * 7. + Vec3::Y * 14.;
            let focus =
                room.center.lerp(ground(room.table), 0.22) + Vec3::Y * (elevation(1) + 0.46);
            return (offset, focus, 0.47);
        }
        if let Some(g) = &v.gallery {
            if let Some(t) = &g.three
                && let Some(camera) = t.camera(f, actor, street, ground(v.furnishing), elevation(1))
            {
                return camera;
            }
            if f == Frame::SharedGallery {
                return (
                    -street * 12. + (top - toe).normalize_or(Vec3::X) * 4. + Vec3::Y * 7.,
                    ground(g.neighbor.point).midpoint(ground(v.door.point))
                        + Vec3::Y * (elevation(1) + 0.85),
                    0.81,
                );
            }
            if f == Frame::PrivateLatch {
                return (
                    street * 7. + (top - toe).normalize_or(Vec3::X) * 4. + Vec3::Y * 6.,
                    actor.midpoint(ground(v.door.point) + Vec3::Y * elevation(1)) + Vec3::Y * 0.45,
                    0.46,
                );
            }
        }
        if let Some(display) = v.display {
            if f == Frame::Equipment {
                let n = ground(display.outward);
                let tangent = Vec3::new(-n.z, 0., n.x);
                let focus = display.base() + Vec3::Y * 0.37;
                return (n * 3.9 + tangent * 0.9 + Vec3::Y * 1.4, focus, 0.17);
            }
            if f == Frame::Stock {
                let goods = ground(display.goods);
                let side = (ground(p.point) - goods).normalize_or(Vec3::X);
                return (
                    side * 9. + Vec3::new(-side.z, 0., side.x) * 18. + Vec3::Y * 14.,
                    goods + Vec3::Y * 0.39,
                    0.17,
                );
            }
        }
        if v.access.is_transverse_rear_court()
            && matches!(f, Frame::Lower | Frame::Landing | Frame::RearTurn)
        {
            let from_toe = (toe - top).normalize_or(Vec3::X);
            let (focus, zoom) = match f {
                Frame::Landing => (top + Vec3::Y * (elevation(1) - 0.08), 0.54),
                Frame::RearTurn => (actor.midpoint(toe.midpoint(top)) + Vec3::Y, 0.95),
                _ => (toe.midpoint(top) + Vec3::Y * (elevation(1) * 0.52), 0.61),
            };
            return (-street * 28. + from_toe * 12. + Vec3::Y * 16., focus, zoom);
        }
        if let Some(rear) = &v.rear {
            let lane = ground(v.to_stair[rear.lane]);
            let yard = ground(v.to_stair[rear.turn]);
            let lateral = (lane - shop) - street * (lane - shop).dot(street);
            let flank = lateral.normalize_or(Vec3::X);
            let rear_eye = flank * 30. + street * 9. + Vec3::Y * 18.;
            let pose = match f {
                Frame::Street | Frame::Return => Some((
                    street * 31. + flank * 19. + Vec3::Y * 22.,
                    shop.lerp(lane, 0.16) + Vec3::Y,
                    1.33,
                )),
                Frame::Closed => Some((
                    street * 29. + flank * 15. + Vec3::Y * 16.,
                    shop.lerp(lane, 0.17) + Vec3::Y,
                    0.84,
                )),
                Frame::Lane => Some((
                    flank * 25. + street * 19. + Vec3::Y * 19.,
                    actor.lerp(yard, 0.17) + Vec3::Y * 0.8,
                    1.02,
                )),
                Frame::RearTurn => Some((
                    flank * 26. - street * 7. + Vec3::Y * 27.,
                    yard.lerp(lane, 0.27) + Vec3::Y,
                    1.08,
                )),
                Frame::FlankStreet => Some((
                    flank * 12. - street * 24. + Vec3::Y * 24.,
                    actor.midpoint(toe) + Vec3::Y,
                    1.04,
                )),
                Frame::Lower => Some((
                    rear_eye,
                    toe.midpoint(top) + Vec3::Y * (elevation(1) * 0.53),
                    0.64,
                )),
                Frame::Landing => Some((
                    flank * 28. + street * 9. + Vec3::Y * 17.,
                    top + Vec3::Y * (elevation(1) - 0.15),
                    0.59,
                )),
                Frame::Kitchen => Some((
                    -street * 22. - flank * 12. + Vec3::Y * 12.,
                    actor.midpoint(ground(rear.counter) + Vec3::Y * elevation(1)) + Vec3::Y * 0.65,
                    0.49,
                )),
                _ => None,
            };
            if let Some(camera) = pose {
                return camera;
            }
        }
        // A gallery along the shopfront is visible from the road and the toe
        // of the flight. Looking along its outer end puts the shop shell in
        // front of the upper landing.
        if v.access.is_frontage_stair() && matches!(f, Frame::Lower | Frame::Landing) {
            let from_toe = (toe - top).normalize_or(Vec3::X);
            let focus = if f == Frame::Lower {
                toe.midpoint(top) + Vec3::Y * (elevation(1) * 0.5)
            } else {
                top + street * 0.67 + Vec3::Y * (elevation(1) - 0.16)
            };
            return (street * 27. + from_toe * 13. + Vec3::Y * 13., focus, 0.59);
        }
        match f {
            Frame::Lane
            | Frame::RearTurn
            | Frame::FlankStreet
            | Frame::Kitchen
            | Frame::Stock
            | Frame::Equipment
            | Frame::SharedGallery
            | Frame::PrivateLatch
            | Frame::ClosedThreshold
            | Frame::OpenThreshold
            | Frame::ReclosedThreshold
            | Frame::HallEntrance
            | Frame::CommonHall
            | Frame::ThreeEntrances
            | Frame::LivingRoom
            | Frame::PrivateBath => {
                unreachable!("rear landmarks require an exterior rear approach")
            }
            Frame::Street | Frame::Return => (
                street * 30. + outward * 17. + Vec3::Y * 24.,
                shop.midpoint(toe) + Vec3::Y * 1.25,
                1.52,
            ),
            Frame::Closed => (
                street * 30. + outward * 5. + Vec3::Y * 19.,
                shop.lerp(toe, 0.30) + Vec3::Y * 0.8,
                0.89,
            ),
            Frame::Lower => (
                outward * 25. + street * 14. + Vec3::Y * 13.,
                toe.midpoint(top) + Vec3::Y * (elevation(1) * 0.56),
                0.67,
            ),
            Frame::Landing => (
                outward * 22. - street * 9. + Vec3::Y * 12.,
                top + street * 1.2 + Vec3::Y * (elevation(1) - 0.26),
                0.66,
            ),
            Frame::Sales => (
                street * 19. + outward * 13. + Vec3::Y * 14.,
                actor.midpoint(ground(v.counter)) + Vec3::Y * 0.55,
                0.46,
            ),
            Frame::Flat | Frame::Restored => (
                street * 17. + outward * 12. + Vec3::Y * 16.,
                actor.midpoint(ground(v.furnishing) + Vec3::Y * elevation(1)) + Vec3::Y * 0.6,
                0.53,
            ),
        }
    }
    fn check_gates(&self, w: &Sandbox) -> bool {
        w.door_open(self.v.access.shop_entrance)
            == (self.v.access.kind == ShopAccessKind::ThroughSales)
            && (if let Some(g) = &self.v.gallery {
                w.door_locked_at(self.v.door)
                    && !w.door_open_at(self.v.door)
                    && !w.door_open_at(g.neighbor)
                    && !w.door_locked_at(g.neighbor)
                    && g.three.as_ref().is_none_or(|t| t.checkpoint(w))
            } else {
                w.door_open_at(self.v.door)
            })
            && !w.door_open(self.v.access.stockroom_door)
    }
    fn apply(
        &mut self,
        exp: &mut Expedition,
        cmd: &mut Commands,
        stop: Stop,
        fixture_view: &fixtures::FixtureView,
    ) -> Result<(), &'static str> {
        let h = here(&exp.world);
        let v = &self.v;
        let access = &v.access;
        let shop = access.shop_entrance;
        self.delay = match stop {
            Stop::Walk(q) => {
                if h.level != q.level || manhattan(h.point, q.point) != 1 {
                    return Err("noncardinal planned walk");
                }
                if !exp.world.can_step_between(h.point, q.point) {
                    if self.residential
                        && q.point == shop
                        && access.kind == ShopAccessKind::ExteriorStair
                    {
                        return Err("closed shop encountered on exterior route");
                    }
                    if exp.world.interaction_feature_between(h.point, q.point)
                        != Some(Feature::Door)
                        || interact(exp, q.point) != ActionResult::DoorOpened
                        || !exp.world.can_step_between(h.point, q.point)
                    {
                        eprintln!("Shop blocked {h:?} -> {q:?}");
                        return Err("blocked planned crossing");
                    }
                    self.events
                        .push(json!({"type":"opened-on-route","from":h,"to":q}));
                }
                exp.path = VecDeque::from([q.point]);
                self.expected = Some(q);
                exp.camera_focus = None;
                exp.zoom = 0.77;
                0.
            }
            Stop::Door(open) => {
                if h != at(v.shop_outside, 0)
                    || exp.world.door_open(shop) == open
                    || interact(exp, shop)
                        != if open {
                            ActionResult::DoorOpened
                        } else {
                            ActionResult::DoorClosed
                        }
                    || exp.world.can_step_between(h.point, shop) != open
                {
                    return Err("shop entrance failed to change passability");
                }
                self.events
                    .push(json!({"type":"business-door","at":h,"open":open}));
                0.15
            }
            Stop::Probe(open) => {
                if h != at(v.shop_outside, 0) || exp.world.door_open(shop) != open {
                    return Err("wrong control position or business state");
                }
                let route =
                    route_in_rectangle(h.point, v.stairs.lower.point, false, v.bounds, |a, b| {
                        exp.world.can_step_between(a, b)
                    });
                if route.is_some() != (open || access.kind == ShopAccessKind::ExteriorStair) {
                    return Err("physical street-to-stair access disagrees with door control");
                }
                self.events.push(json!({"type":"street-to-stair","from":h,"to":v.stairs.lower,"businessOpen":open,"retailStairDoorOpen":access.sales_stair_door().map(|p|exp.world.door_open(p)),"reachable":route.is_some(),"metres":route.as_ref().map(VecDeque::len)}));
                0.12
            }
            Stop::PublicAccess(_)
            | Stop::CommonDoor(_)
            | Stop::CheckPrivate(_)
            | Stop::OpenVisited
            | Stop::CloseVisited => {
                let t = v
                    .gallery
                    .as_ref()
                    .and_then(|g| g.three.as_ref())
                    .ok_or("three-flat route missing")?;
                self.events.push(t.apply(exp, stop, v)?);
                0.28
            }
            Stop::CheckNeighbor => {
                let neighbor = v.gallery.as_ref().ok_or("missing shared gallery")?.neighbor;
                if h.level != 1
                    || manhattan(h.point, neighbor.point) != 1
                    || exp.world.can_step_between(h.point, neighbor.point)
                    || exp.world.door_open_at(neighbor)
                    || exp.world.toggle_door_lock(neighbor.point).is_some()
                {
                    return Err("neighbor threshold or public latch isolation failed");
                }
                self.events.push(json!({"type":"private-gallery-fork","at":h,"neighbor":neighbor,"neighborClosed":true,"publicLatchDenied":true}));
                0.15
            }
            Stop::Latch(lock) => {
                let g = v.gallery.as_ref().ok_or("missing shared gallery")?;
                if h != at(g.side, 1)
                    || exp.world.door_open_at(g.neighbor)
                    || exp.world.door_locked_at(g.neighbor)
                    || g.three
                        .as_ref()
                        .is_some_and(|t| !t.neighbors_shut(&exp.world))
                {
                    return Err("wrong private latch side or neighbor state");
                }
                if lock && interact(exp, v.door.point) != ActionResult::DoorClosed {
                    return Err("failed to shut private door");
                }
                if exp.world.toggle_door_lock(v.door.point) != Some(lock) {
                    return Err("failed to turn private latch");
                }
                let result = interact(exp, v.door.point);
                if result
                    != if lock {
                        ActionResult::DoorLocked
                    } else {
                        ActionResult::DoorOpened
                    }
                {
                    return Err("private latch failed physical use");
                }
                self.events.push(json!({"type":"private-gallery-latch","at":h,"door":v.door,"locked":lock,"result":format!("{result:?}"),"neighbor":g.neighbor,"neighborOpen":exp.world.door_open_at(g.neighbor)}));
                0.15
            }
            Stop::Residential(state) => {
                self.residential = state;
                0.
            }
            Stop::Flight(up) => {
                let (from, to) = if up {
                    (v.stairs.lower, v.stairs.upper)
                } else {
                    (v.stairs.upper, v.stairs.lower)
                };
                if h != from
                    || exp.world.stair_destination(up) != Some(to)
                    || !begin_stair(exp, up)
                    || here(&exp.world) != to
                {
                    return Err("stair landings failed ordinary action");
                }
                self.expected = Some(to);
                let (_, focus, zoom) = self.camera(Frame::Lower, from);
                exp.camera_focus = Some(focus);
                exp.zoom = zoom;
                self.events.push(json!({"type":"flight","from":from,"to":to,"treads":v.stairs.treads,"businessOpen":exp.world.door_open(shop)}));
                0.05
            }
            Stop::Frame(f) => {
                let (cam, focus, zoom) = self.camera(f, h);
                exp.camera_focus = Some(focus);
                exp.studio_camera_offset = Some(cam);
                exp.zoom = zoom;
                let three = v.gallery.as_ref().and_then(|g| g.three.as_ref());
                exp.status = match (f, three) {
                    (Frame::Landing, Some(t)) if t.gate.is_some() => {
                        "The outdoor landing leads to an enclosed residential hall."
                    }
                    (Frame::Landing, Some(_)) => "Three entrance doors open onto the shared deck.",
                    (Frame::PrivateLatch, Some(_)) => {
                        "The third flat is latched from inside. Both neighbors remain shut."
                    }
                    _ => f.label().1,
                }
                .into();
                self.ops.push_front(Stop::Photo(f));
                0.74
            }
            Stop::Photo(f) => {
                capture_frame(cmd, exp, f.label().0);
                if let Some(display) = v.display {
                    self.fixture_views.push(fixture_view.stage(
                        f.label().0,
                        display,
                        exp.render_origin,
                    ));
                }
                let active = exp.world.active_interior();
                let floor = active.and_then(|s| s.floor(h.level));
                let cell = floor.and_then(|f| f.cell(h.point));
                let outside = cell.is_none() || access.is_exterior_stair_cell(h.point, h.level);
                let upper_support = active.is_some_and(|s| {
                    s.floors.iter().any(|f| {
                        f.level > h.level && f.cell(h.point).is_some_and(|c| c != Cell::Opening)
                    })
                });
                let program_roof = active.and_then(|s| s.floors.last()).is_some_and(|f| {
                    f.level >= h.level
                        && f.cell(h.point).is_some_and(|c| c != Cell::Opening)
                        && !access.is_exterior_stair_cell(h.point, f.level)
                });
                let mut view = json!({"image":f.label().0,"player":h,"cell":floor.and_then(|f|f.cell(h.point)).map(|c|format!("{c:?}")),
            "soundFields":exp.world.shop_sound_fields().map(|s|json!({"insideFraction":s.inside_fraction,"wallSpan":s.wall_span,"exteriorWallClearance":s.exterior_wall_clearance})),
            "architecturalOutdoors":outside,"supportedStoreyAbove":upper_support,"programRoofAbove":program_roof,
            "upperCell":active.and_then(|s|s.floor(h.level+1)).and_then(|f|f.cell(h.point)).map(|c|format!("{c:?}")),"exteriorStairCell":access.is_exterior_stair_cell(h.point,h.level),
            "businessOpen":exp.world.door_open(shop),"flatOpen":exp.world.door_open_at(v.door),"camera":exp.studio_camera_offset.map(|v|v.to_array()),"focus":exp.camera_focus.map(|v|v.to_array()),"zoom":exp.zoom});
                if v.rear.is_some() {
                    view["shopFootstepSurface"] = json!(exp.world.rear_shop_surface());
                    view["terrain"] = json!(format!("{:?}", exp.world.tile(h.point).terrain));
                }
                if let Some(g) = &v.gallery {
                    view["visitedLocked"] = json!(exp.world.door_locked_at(v.door));
                    view["neighborOpen"] = json!(exp.world.door_open_at(g.neighbor));
                    view["neighborLocked"] = json!(exp.world.door_locked_at(g.neighbor));
                }
                if let Some(t) = v.gallery.as_ref().and_then(|g| g.three.as_ref()) {
                    view["entrances"] = t.states(&exp.world);
                    view["indoorCommonHall"] = json!(access.is_gallery_hall_cell(h.point, h.level));
                }
                if f == Frame::LivingRoom {
                    let room = v.living.as_ref().ok_or("missing living room visit")?;
                    if h != at(room.aisle, 1)
                        || cell != Some(Cell::Room(RoomKind::Living))
                        || !self.check_gates(&exp.world)
                    {
                        return Err("living room work side or private doors changed");
                    }
                    view["table"] = json!(room.table);
                    view["workSide"] = json!(room.aisle);
                }
                self.photos.push(view);
                0.20
            }
            Stop::Save | Stop::Cold => {
                if h != v.bed || !self.check_gates(&exp.world) {
                    return Err("unexpected bed or doors at save");
                }
                let before = exp.world.to_json().map_err(|_| "serialize shop-flat")?;
                let cold = matches!(stop, Stop::Cold);
                if !cold
                    && (!save_expedition(exp)
                        || !restore(cmd, exp)
                        || exp.world.to_json().ok().as_ref() != Some(&before))
                {
                    return Err("normal shop-flat save/reload changed state");
                }
                self.saved = before.len();
                self.events.push(json!({"type":if cold{"cold-resume"}else{"restore"},"at":h,"bytes":self.saved,"businessOpen":exp.world.door_open(shop),"flatOpen":exp.world.door_open_at(v.door),"stockOpen":exp.world.door_open(access.stockroom_door)}));
                0.25
            }
            Stop::Finish => {
                if self.saved == 0
                    || h != at(v.street, 0)
                    || exp.world.door_open(shop)
                    || self.photos.len() != self.expected_photos
                {
                    return Err("incomplete shop-flat tour");
                }
                let mut report = json!({"version":exp.world.generation_version(),"seed":exp.world.seed(),"form":format!("{:?}",access.kind),"business":shop,"stockroom":access.stockroom_door,"residentApproach":access.resident_approach,
                    "street":v.street,"frontageStair":access.is_frontage_stair(),"flatDoor":v.door,"bed":v.bed,"lower":v.stairs.lower,"upper":v.stairs.upper,"treads":v.stairs.treads,"bounds":v.bounds,
        "positions":self.positions,"operations":self.events,"views":self.photos,"saveBytes":self.saved,"cold":self.cold});
                if let Some(g) = &v.gallery {
                    report["sharedGallery"] = json!({"visited":v.door,"neighbor":g.neighbor,"insideLatch":g.side,"publicWalk":g.neighbor_walk,"checkpointLatchLocked":true});
                }
                if let Some(t) = v.gallery.as_ref().and_then(|g| g.three.as_ref()) {
                    report["threeHomes"] = json!({"commonDoor":t.gate.map(|g|g.door),"privateDoors":t.doors,"publicApproaches":t.approaches,"thirdPrivateBed":v.bed,"thirdPrivateBath":t.bath.last(),"statesAtReturn":t.states(&exp.world)});
                }
                if let Some(rear) = &v.rear {
                    if access.is_transverse_rear_court() {
                        report["transverseRearCourt"] = json!(true);
                    }
                    report["rearApproach"] = json!({"lane":v.to_stair[rear.lane],"return":v.to_stair[rear.turn],"lower":v.stairs.lower,"upper":v.stairs.upper,"streetFacing":v.shop_outside,"flankRoadWalk":rear.flank_road,"kitchenFixture":rear.counter,"kitchenWorkSquare":rear.kitchen.last()});
                }
                if v.display.is_some() {
                    std::fs::write(
                        exp.capture_dir.join("shop-flat-fixtures.json"),
                        serde_json::to_vec(&self.fixture_views)
                            .map_err(|_| "encode fixture observations")?,
                    )
                    .map_err(|_| "write fixture observations")?;
                }
                std::fs::write(
                    exp.capture_dir.join("shop-flat-tour.json"),
                    serde_json::to_vec(&report).map_err(|_| "encode route")?,
                )
                .map_err(|_| "save route")?;
                self.finished = true;
                10.
            }
        };
        Ok(())
    }
}
pub(super) fn advance(
    demo: Option<ResMut<ShopTour>>,
    mut exp: ResMut<Expedition>,
    mut cmd: Commands,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
    fixture_view: fixtures::FixtureView,
) {
    let Some(mut d) = demo else { return };
    let h = here(&exp.world);
    if d.positions.last() != Some(&h) {
        if d.expected.take() != Some(h) {
            eprintln!("Unexpected shop-flat move to {h:?}");
            exit.write(AppExit::error());
            return;
        }
        d.positions.push(h);
        if d.residential
            && d.v.rear.is_some()
            && h.level == 0
            && exp
                .world
                .active_interior()
                .and_then(|s| s.floor(0))
                .and_then(|f| f.cell(h.point))
                .is_some()
            && !d.v.access.is_exterior_stair_cell(h.point, 0)
        {
            eprintln!("Residential rear route entered a covered ground-floor room at {h:?}");
            exit.write(AppExit::error());
            return;
        }
    }
    if d.residential
        && exp.world.door_open(d.v.access.shop_entrance)
            != (d.v.access.kind == ShopAccessKind::ThroughSales)
    {
        eprintln!("Business state changed during residential route.");
        exit.write(AppExit::error());
        return;
    }
    if exp.stair_motion.is_some() || !exp.path.is_empty() {
        return;
    }
    d.delay -= time.delta_secs();
    if d.finished {
        if d.photos.iter().all(|v| {
            finished_demo_capture(
                &exp.capture_dir.join(v["image"].as_str().unwrap()),
                d.capture_started,
            )
        }) {
            exit.write(AppExit::Success);
        } else if d.delay <= 0. {
            exit.write(AppExit::error());
        }
    } else if d.delay <= 0. {
        if d.expected.is_some() {
            eprintln!("Shop-flat walk interrupted at {h:?}");
            exit.write(AppExit::error());
            return;
        }
        if let Some(op) = d.ops.pop_front()
            && let Err(msg) = d.apply(&mut exp, &mut cmd, op, &fixture_view)
        {
            eprintln!("Shop-flat {h:?}: {msg}");
            exit.write(AppExit::error());
        }
    }
}
