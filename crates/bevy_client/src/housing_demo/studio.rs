use super::*;
use worldgen::{
    PropRole,
    storeys::{DwellingPlan, FloorEdgeKind},
};

#[path = "studio/gallery.rs"]
mod gallery;
use gallery::Gallery;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StudioLayout {
    Straight,
    Branched,
    Transfer,
}

impl StudioLayout {
    pub(super) fn version(self) -> u32 {
        match self {
            Self::Straight => worldgen::regional::STUDIO_REGION_GENERATOR_VERSION,
            Self::Branched | Self::Transfer => {
                worldgen::regional::STUDIO_TRANSFER_REGION_GENERATOR_VERSION
            }
        }
    }
    pub(super) fn captures(self) -> &'static [&'static str] {
        match self {
            Self::Straight => &CAPTURES,
            _ => &BRANCHED_CAPTURES,
        }
    }
}

const BRANCHED_CAPTURES: [&str; 12] = [
    "01-studio-frontage.png",
    "02-branched-gallery-overview.png",
    "03-first-cross-hall.png",
    "04-second-cross-hall.png",
    "05-closed-threshold-from-hall.png",
    "06-open-threshold-from-studio.png",
    "07-studio-living-and-kitchen.png",
    "08-private-bath.png",
    "09-restored-upper-studio.png",
    "10-rooftop-stair-head.png",
    "11-back-on-sidewalk.png",
    "01b-enclosed-stair-door.png",
];

const CAPTURES: [&str; 7] = [
    "01-studio-frontage.png",
    "02-common-stair-hall.png",
    "03-studio-living-and-kitchen.png",
    "04-private-bath.png",
    "05-restored-upper-studio.png",
    "06-rooftop-stair-head.png",
    "07-back-on-sidewalk.png",
];

#[derive(Debug)]
pub(super) enum Action {
    Frame {
        zoom: f32,
        focus: Vec3,
        status: &'static str,
    },
    Private {
        door: StoreyPosition,
        inside: StoreyPosition,
    },
    Flight(StairFlight, bool),
    CheckFloor,
    CheckStairDoor(StairDoor),
    OpenStairDoor(StairDoor),
    ThresholdView {
        anchor: StoreyPosition,
        approach: Point,
        from_inside: bool,
    },
    SharedStop {
        at: StoreyPosition,
        label: &'static str,
    },
    Entered {
        inside: StoreyPosition,
        outside: Point,
    },
}

#[derive(Clone, Copy, Debug)]
struct Portal {
    anchor: StoreyPosition,
    approach: StoreyPosition,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StairDoor {
    pub(super) anchor: StoreyPosition,
    core: StoreyPosition,
    hall: StoreyPosition,
    landing: Point,
}

fn circulation(floor: &FloorPlan, at: Point) -> bool {
    floor.cell(at) == Some(FloorCellKind::Room(RoomKind::Circulation))
}

fn stair_door(floor: &FloorPlan, landing: Point) -> Option<StairDoor> {
    let mut gates = portals(floor)
        .filter(|p| circulation(floor, p.anchor.point) && circulation(floor, p.approach.point));
    let gate = gates.next()?;
    if gates.next().is_some() {
        return None;
    }
    let within = gallery::distances(floor, landing);
    let (core, hall) = match (
        within.contains_key(&gate.anchor.point),
        within.contains_key(&gate.approach.point),
    ) {
        (true, false) => (gate.anchor, gate.approach),
        (false, true) => (gate.approach, gate.anchor),
        _ => return None,
    };
    Some(StairDoor {
        anchor: gate.anchor,
        core,
        hall,
        landing,
    })
}

fn portals(floor: &FloorPlan) -> impl Iterator<Item = Portal> + '_ {
    floor.edges.iter().filter_map(|edge| {
        let FloorEdgeKind::Door { anchor } = edge.kind else {
            return None;
        };
        Some(Portal {
            anchor: StoreyPosition {
                point: anchor,
                level: floor.level,
            },
            approach: StoreyPosition {
                point: if edge.a == anchor { edge.b } else { edge.a },
                level: floor.level,
            },
        })
    })
}

struct Suite {
    door: Portal,
    living: StoreyPosition,
    kitchen: StoreyPosition,
    bath_door: Portal,
    bath: StoreyPosition,
    cot: Point,
}

impl Suite {
    fn from_plan(floor: &FloorPlan, dwelling: &DwellingPlan) -> Option<Self> {
        let at = |point| StoreyPosition {
            point,
            level: floor.level,
        };
        let furnished = |room, role| {
            let slot = floor.props.iter().find(|p| {
                p.role == role
                    && dwelling.cells.binary_search(&p.point).is_ok()
                    && floor.cell(p.point) == Some(FloorCellKind::Room(room))
            })?;
            let standing = dwelling
                .cells
                .iter()
                .copied()
                .filter(|&point| {
                    floor.cell(point) == Some(FloorCellKind::Room(room)) && clear(floor, point, &[])
                })
                .min_by_key(|&point| {
                    (
                        manhattan(point, slot.point),
                        manhattan(point, dwelling.entrance.point),
                        point,
                    )
                })?;
            Some((at(standing), slot.point))
        };
        let (living, cot) = furnished(RoomKind::Living, PropRole::Cot)?;
        let (kitchen, _) = furnished(RoomKind::Kitchen, PropRole::Counter)?;
        let (bath, _) = furnished(RoomKind::Bath, PropRole::Counter)?;
        let door = portals(floor).find(|p| p.anchor == dwelling.entrance)?;
        let bath_door = portals(floor).find(|p| {
            dwelling.cells.binary_search(&p.anchor.point).is_ok()
                && floor.cell(p.anchor.point) == Some(FloorCellKind::Room(RoomKind::Bath))
        })?;
        Some(Self {
            door,
            living,
            kitchen,
            bath_door,
            bath,
            cot,
        })
    }
}

pub(super) struct StudioVisit {
    lower: Suite,
    upper: Suite,
    flights: Vec<StairFlight>,
    front: Portal,
    private: Vec<Portal>,
    checked_on_floor: Vec<Value>,
    layout: StudioLayout,
    gallery: Option<Gallery>,
    stair_doors: Vec<StairDoor>,
    other_common_doors: Vec<StoreyPosition>,
    stair_door_checks: Vec<Value>,
    transfer: Option<Value>,
    gallery_stops: Vec<Value>,
    entered: Vec<Value>,
    threshold_views: Vec<Value>,
    street: Point,
    sidewalk: Point,
    walks: Vec<Value>,
    transitions: Vec<Value>,
    locked: Vec<StoreyPosition>,
    pub(super) saved_bytes: Option<usize>,
}

pub(super) fn choose(region: &RegionalWorld, layout: StudioLayout) -> Option<(Visit, StudioVisit)> {
    let (site, transfer) = if layout == StudioLayout::Transfer {
        let focus = match region.seed() {
            101 => Some(Point::new(43571, -205167)),
            42 => Some(Point::new(51615, -215155)),
            _ => None,
        };
        let t = focus
            .and_then(|p| {
                region
                    .studio_transfers_near(p)
                    .iter()
                    .min_by_key(|t| manhattan(p, t.receiver.site.entrance))
            })
            .or_else(|| {
                region
                    .studio_transfer_centers()
                    .find_map(|center| region.studio_transfers_near(center).first())
            })?;
        let donor_units: u32 = t.donors.iter().map(|d| u32::from(d.units)).sum();
        if donor_units != u32::from(t.receiver.site.units) {
            return None;
        }
        let donors: Vec<_> = t
            .donors
            .iter()
            .map(|d| {
                json!({
                    "entrance":d.door, "units":d.units, "walkingMetres":d.walking_metres,
                    "route":d.route
                })
            })
            .collect();
        (
            &t.receiver,
            Some(json!({
                "receiver":t.receiver.site.entrance, "receiverUnits":t.receiver.site.units,
                "donorBuildings":donors.len(), "donorUnits":donor_units, "donors":donors
            })),
        )
    } else if region.seed() == 42 {
        (region.studio_building_at(Point::new(51921, -212423))?, None)
    } else if layout == StudioLayout::Branched && region.seed() == 101 {
        (region.studio_building_at(Point::new(42404, -205908))?, None)
    } else {
        let sites = region.studio_buildings();
        (
            sites
                .iter()
                .find(|b| b.site.units == 52)
                .or_else(|| sites.first())?,
            None,
        )
    };
    let plan = region
        .buildings_in_chunk(site.site.entrance.chunk())
        .into_iter()
        .find(|b| b.id == site.site.entrance)?;
    let stack = plan.resolved_storeys.as_ref()?;
    let top = plan.dwellings.iter().map(|d| d.entrance.level).max()?;
    let (gallery, stair_doors) = if layout == StudioLayout::Straight {
        (None, Vec::new())
    } else {
        let doors = stack
            .stairs
            .iter()
            .map(|s| stair_door(stack.floor(s.lower.level)?, s.lower.point))
            .collect::<Option<Vec<_>>>()?;
        (
            Some(Gallery::find(
                stack.floor(1)?,
                doors.get(1)?.hall.point,
                site.site.inward,
            )?),
            doors,
        )
    };
    let choose_suite = |level, opposite: Option<Portal>| {
        let landing = stack
            .stairs
            .iter()
            .find(|s| s.upper.level == level)?
            .upper
            .point;
        let floor = stack.floor(level)?;
        let mut floor_suites = plan
            .dwellings
            .iter()
            .filter(|d| d.entrance.level == level)
            .collect::<Vec<_>>();
        let branch_paths =
            gallery.map(|g| gallery::distances(floor, g.tips[usize::from(level == 1)]));
        if let Some(distances) = branch_paths {
            let approaches = portals(floor)
                .map(|p| (p.anchor, p.approach.point))
                .collect::<std::collections::BTreeMap<_, _>>();
            floor_suites.sort_by_key(|d| {
                let steps = approaches
                    .get(&d.entrance)
                    .and_then(|p| distances.get(p))
                    .copied()
                    .unwrap_or(usize::MAX);
                (steps, d.cells.len(), d.entrance.point)
            });
        } else {
            floor_suites.sort_by_key(|d| (manhattan(d.entrance.point, landing), d.entrance.point));
        }
        floor_suites.into_iter().find_map(|d| {
            let suite = Suite::from_plan(floor, d)?;
            if let Some(first) = opposite
                && gallery.is_some()
                && first.anchor.point == suite.door.anchor.point
            {
                return None;
            }
            if let Some(first) = opposite
                && gallery.is_none()
            {
                let direction = |p: Portal| {
                    (
                        p.anchor.point.x - p.approach.point.x,
                        p.anchor.point.y - p.approach.point.y,
                    )
                };
                let (dx, dy) = direction(first);
                if direction(suite.door) != (-dx, -dy) {
                    return None;
                }
            }
            Some((suite, d.cells.len()))
        })
    };
    let (lower, _) = choose_suite(1, None)?;
    let (upper, upper_area) = choose_suite(top, Some(lower.door))?;
    if top <= lower.door.anchor.level || stack.stairs.last()?.upper.level != top + 1 {
        return None;
    }
    let (center, chunks) = visit_footprint(&plan);
    let neighbors = plan
        .dwellings
        .iter()
        .map(|d| d.entrance)
        .filter(|&d| d != lower.door.anchor && d != upper.door.anchor)
        .collect::<Vec<_>>();
    let visit = Visit {
        id: plan.id,
        center,
        start: site.sidewalk,
        entry: plan.door,
        exit: site.sidewalk,
        stairs: *stack.stairs.first()?,
        unit: upper.door.anchor,
        furnished_room: upper.living.point,
        neighbors,
        footprint_chunks: chunks.len(),
        floor_count: stack.above_ground_floors(),
        dwellings: plan.dwellings.len(),
        private_cells: upper_area,
        retail: None,
        infill: None,
        detached: None,
    };
    let mut other_common_doors = Vec::new();
    if gallery.is_some() {
        for floor in &stack.floors {
            other_common_doors.extend(
                portals(floor)
                    .filter(|p| {
                        floor.cell(p.approach.point).is_some()
                            && floor.cell(p.anchor.point).is_some()
                            && (circulation(floor, p.approach.point)
                                || circulation(floor, p.anchor.point))
                            && !stair_doors.iter().any(|d| d.anchor == p.anchor)
                            && !plan.dwellings.iter().any(|d| d.entrance == p.anchor)
                    })
                    .map(|p| p.anchor),
            );
        }
    }
    let study = StudioVisit {
        lower,
        upper,
        flights: stack.stairs.clone(),
        front: portals(stack.floor(0)?).find(|p| p.anchor.point == plan.door)?,
        private: plan
            .dwellings
            .iter()
            .map(|d| portals(stack.floor(d.entrance.level)?).find(|p| p.anchor == d.entrance))
            .collect::<Option<Vec<_>>>()?,
        checked_on_floor: Vec::new(),
        layout,
        gallery,
        stair_doors,
        other_common_doors,
        stair_door_checks: Vec::new(),
        transfer,
        gallery_stops: Vec::new(),
        entered: Vec::new(),
        threshold_views: Vec::new(),
        street: site.street,
        sidewalk: site.sidewalk,
        walks: Vec::new(),
        transitions: Vec::new(),
        locked: Vec::new(),
        saved_bytes: None,
    };
    Some((visit, study))
}

impl StudioVisit {
    pub(super) fn street_view(&self) -> Vec3 {
        let outward = (ground(self.street) - ground(self.sidewalk)).normalize();
        let along = Vec3::new(outward.z, 0.0, -outward.x);
        outward * 43.0 + along * 32.0 + Vec3::Y * 43.0
    }

    pub(super) fn script(&self, visit: &Visit) -> VecDeque<Stage> {
        let captures = self.layout.captures();
        let shot = |zoom, focus, status, idx: usize| {
            [
                Stage::Studio(Action::Frame {
                    zoom,
                    focus,
                    status,
                }),
                Stage::Shot(captures[idx]),
            ]
        };
        let frame = |legacy: usize| {
            if self.gallery.is_some() && legacy >= 2 {
                legacy + 4
            } else {
                legacy
            }
        };
        let room = |at, kind| [walk(at, false), Stage::ObserveRoom { at, kind }];
        let private = |s: &Suite| {
            Stage::Studio(Action::Private {
                door: s.door.anchor,
                inside: s.living,
            })
        };
        let portal = self.front;
        let last = self.flights.last().unwrap().upper;
        let facade = visit.center + Vec3::Y * (f32::from(last.level + 1) * 1.30);
        let mut stages = VecDeque::from(shot(
            2.50,
            facade,
            "The studio building and its shared street entrance.",
            0,
        ));
        stages.extend([
            walk(portal.approach, false),
            Stage::Open(portal.anchor),
            walk(portal.anchor, false),
        ]);
        let expose_stair = |stages: &mut VecDeque<Stage>, level: i8| {
            if let Some(&door) = self.stair_doors.iter().find(|d| d.anchor.level == level) {
                let (from, to) = if level == 0 {
                    (door.hall, door.core)
                } else {
                    (door.core, door.hall)
                };
                stages.extend([
                    walk(from, false),
                    Stage::Studio(Action::CheckStairDoor(door)),
                ]);
                if level == 1 {
                    stages.extend(shot(
                        0.64,
                        ground(door.core.point),
                        "The enclosed stair has a shared door before the apartment galleries.",
                        11,
                    ));
                }
                stages.extend([Stage::Studio(Action::OpenStairDoor(door)), walk(to, false)]);
            }
            stages.push_back(Stage::Studio(Action::CheckFloor));
        };
        expose_stair(&mut stages, 0);
        for &flight in &self.flights {
            stages.extend([
                walk(flight.lower, false),
                Stage::Studio(Action::Flight(flight, true)),
            ]);
            let level = flight.upper.level;
            if level < last.level {
                expose_stair(&mut stages, level);
            }
            if level == self.lower.door.anchor.level {
                let s = &self.lower;
                if let Some(g) = self.gallery {
                    let at = |point| StoreyPosition { point, level };
                    let stop = |p, label| {
                        [
                            walk(at(p), false),
                            Stage::Studio(Action::SharedStop { at: at(p), label }),
                        ]
                    };
                    stages.extend(stop(g.junctions[0], "first junction"));
                    stages.extend(shot(
                        2.07,
                        visit.center,
                        "Two cross halls open from the shared stair corridor.",
                        1,
                    ));
                    stages.extend(stop(g.tips[0], "first cross hall"));
                    stages.extend(shot(
                        0.98,
                        ground(g.junctions[0]).midpoint(ground(g.tips[0])),
                        "The first cross hall serves this wing.",
                        2,
                    ));
                    stages.extend(stop(g.junctions[0], "return to first junction"));
                    stages.extend(stop(g.junctions[1], "second junction"));
                    stages.extend(stop(g.tips[1], "second cross hall"));
                    stages.extend(shot(
                        0.98,
                        ground(g.junctions[1]).midpoint(ground(g.tips[1])),
                        "The second cross hall reaches a different set of private doors.",
                        3,
                    ));
                    stages.extend([walk(s.door.approach, false), private(s)]);
                    let threshold_view = |from_inside| {
                        Stage::Studio(Action::ThresholdView {
                            anchor: s.door.anchor,
                            approach: s.door.approach.point,
                            from_inside,
                        })
                    };
                    stages.extend([
                        threshold_view(false),
                        Stage::Shot(captures[4]),
                        Stage::Open(s.door.anchor),
                        walk(s.door.anchor, false),
                        Stage::Studio(Action::Entered {
                            inside: s.door.anchor,
                            outside: s.door.approach.point,
                        }),
                        threshold_view(true),
                        Stage::Shot(captures[5]),
                    ]);
                } else {
                    stages.extend(shot(
                        0.93,
                        ground(flight.upper.point),
                        "The shared landing serves independently closed studios.",
                        1,
                    ));
                    stages.extend([
                        walk(s.door.approach, false),
                        private(s),
                        Stage::Open(s.door.anchor),
                    ]);
                }
                stages.extend(room(s.kitchen, RoomKind::Kitchen));
                stages.extend(room(s.living, RoomKind::Living));
                stages.extend(shot(
                    0.62,
                    ground(s.cot).midpoint(ground(s.kitchen.point)),
                    "The bed and kitchenette share the studio living space.",
                    frame(2),
                ));
                stages.extend([
                    walk(s.bath_door.approach, false),
                    Stage::Open(s.bath_door.anchor),
                ]);
                stages.extend(room(s.bath, RoomKind::Bath));
                stages.extend(shot(
                    0.56,
                    ground(s.bath.point),
                    "A second door encloses the studio bathroom.",
                    frame(3),
                ));
            } else if level == self.upper.door.anchor.level {
                let s = &self.upper;
                stages.extend([
                    walk(s.door.approach, false),
                    private(s),
                    Stage::Open(s.door.anchor),
                ]);
                if self.gallery.is_some() {
                    stages.extend([
                        walk(s.door.anchor, false),
                        Stage::Studio(Action::Entered {
                            inside: s.door.anchor,
                            outside: s.door.approach.point,
                        }),
                    ]);
                }
                stages.extend(room(s.kitchen, RoomKind::Kitchen));
                stages.extend(room(s.living, RoomKind::Living));
                stages.push_back(Stage::SaveReload);
                stages.extend(shot(
                    0.64,
                    ground(s.living.point).midpoint(ground(s.kitchen.point)),
                    "Reloaded the second studio with neighboring doors still closed.",
                    frame(4),
                ));
            } else if level == last.level {
                stages.extend(shot(
                    1.03,
                    ground(last.point),
                    "The final flight reaches the stair head above the residential floors.",
                    frame(5),
                ));
            }
        }
        for &flight in self.flights.iter().rev() {
            stages.extend([
                walk(flight.upper, false),
                Stage::Studio(Action::Flight(flight, false)),
            ]);
        }
        stages.push_back(walk(at_ground(visit.exit), false));
        stages.extend(shot(
            1.63,
            ground(visit.entry) + Vec3::Y * 3.5,
            "Back on the sidewalk at the same street entrance.",
            frame(6),
        ));
        stages
    }

    pub(super) fn record_walk(&mut self, from: StoreyPosition, route: &VecDeque<Point>) {
        if !route.is_empty() {
            self.walks.push(json!({"from":from,"tiles":route}));
        }
    }

    pub(super) fn act(
        &mut self,
        expedition: &mut Expedition,
        current: StoreyPosition,
        action: &Action,
    ) -> Result<f32, &'static str> {
        match *action {
            Action::Frame {
                zoom,
                focus,
                status,
            } => {
                expedition.studio_camera_offset = Some(self.street_view());
                expedition.zoom = zoom;
                expedition.camera_focus =
                    Some(focus + Vec3::Y * explorer_elevation(&expedition.world));
                expedition.status = status.into();
                Ok(0.9)
            }
            Action::Private { door, inside } => {
                if current.level != door.level
                    || manhattan(current.point, door.point) != 1
                    || expedition.world.door_open_at(door)
                    || expedition
                        .world
                        .interaction_feature_between(current.point, door.point)
                        != Some(Feature::Door)
                    || expedition.world.can_step_between(current.point, door.point)
                    || route(&expedition.world, inside.point, false).is_some()
                {
                    return Err("suite was reachable with the private entrance closed");
                }
                self.locked.push(door);
                Ok(0.15)
            }
            Action::CheckStairDoor(gate) => {
                let world = &expedition.world;
                let level = gate.anchor.level;
                let (from, to) = if level == 0 {
                    (gate.hall, gate.core)
                } else {
                    (gate.core, gate.hall)
                };
                let floor = world
                    .active_interior()
                    .and_then(|s| s.floor(level))
                    .ok_or("missing common stair floor")?;
                let seen = reachable(world, floor, current.point);
                let approaches = self
                    .private
                    .iter()
                    .filter(|p| p.anchor.level == level && seen.contains(&p.approach.point))
                    .count();
                if current != from
                    || world.door_open_at(gate.anchor)
                    || seen.contains(&to.point)
                    || world.can_step_between(from.point, to.point)
                    || world.can_step_between(to.point, from.point)
                    || world.interaction_feature_between(from.point, to.point)
                        != Some(Feature::Door)
                    || (level == 0 && seen.contains(&gate.landing))
                    || (level > 0 && (approaches != 0 || !seen.contains(&gate.landing)))
                {
                    return Err("the closed common door does not isolate the returning stair");
                }
                self.stair_door_checks
                    .push(json!({"anchor":gate.anchor,"from":from,"to":to,
                     "enclosedLanding":gate.landing,"approachesReachableBeforeOpening":approaches,
                     "reachableTilesBeforeOpening":seen.len()}));
                Ok(0.12)
            }
            Action::OpenStairDoor(gate) => {
                let target = if current == gate.core {
                    gate.hall
                } else if current == gate.hall {
                    gate.core
                } else {
                    return Err("outside the common door threshold");
                };
                if interact(expedition, target.point) != ActionResult::DoorOpened
                    || !expedition.world.door_open_at(gate.anchor)
                    || !expedition
                        .world
                        .can_step_between(current.point, target.point)
                {
                    return Err("could not open and cross the common stair door");
                }
                expedition.status = "Opened the shared stair door.".into();
                Ok(0.2)
            }
            Action::ThresholdView {
                anchor,
                approach,
                from_inside,
            } => {
                let world = &expedition.world;
                let expected = if from_inside { anchor.point } else { approach };
                if current.point != expected
                    || current.level != anchor.level
                    || world.door_open_at(anchor) != from_inside
                    || world.can_step_between(approach, anchor.point) != from_inside
                    || world.interaction_feature_between(approach, anchor.point)
                        != Some(Feature::Door)
                {
                    return Err("threshold picture disagrees with the entrance pose or door state");
                }
                let toward = (ground(anchor.point) - ground(approach)).normalize();
                let near = if from_inside { toward } else { -toward };
                let camera = near * 41.0 + Vec3::new(near.z, 0.0, -near.x) * 22.0 + Vec3::Y * 45.0;
                expedition.studio_camera_offset = Some(camera);
                expedition.zoom = 0.58;
                expedition.camera_focus = Some(
                    ground(anchor.point).midpoint(ground(approach))
                        + Vec3::Y * explorer_elevation(world),
                );
                expedition.status = if from_inside {
                    "Inside the studio, looking back through the opened door into the gallery."
                } else {
                    "On the common side, the closed studio door blocks the crossing."
                }
                .into();
                self.threshold_views.push(json!({"position":current,"open":from_inside,"viewFrom":if from_inside {"studio"}else{"gallery"}}));
                Ok(0.9)
            }
            Action::SharedStop { at, label } => {
                if current != at
                    || expedition
                        .world
                        .active_interior()
                        .and_then(|s| s.floor(at.level))
                        .and_then(|f| f.cell(at.point))
                        != Some(FloorCellKind::Room(RoomKind::Circulation))
                {
                    return Err(
                        "the observed junction or cross hall is outside shared circulation",
                    );
                }
                self.gallery_stops.push(json!({"role":label,"at":at}));
                Ok(0.10)
            }
            Action::Entered { inside, outside } => {
                let world = &expedition.world;
                if current != inside
                    || !world.door_open_at(inside)
                    || !world.can_step_between(inside.point, outside)
                    || world.interaction_feature_between(inside.point, outside)
                        != Some(Feature::Door)
                {
                    return Err("the private threshold was not entered from its shared hall");
                }
                self.entered
                    .push(json!({"inside":inside,"outside":outside}));
                Ok(0.10)
            }
            Action::CheckFloor => {
                self.check_floor(&expedition.world, current)?;
                Ok(0.10)
            }
            Action::Flight(flight, ascending) => {
                traverse_flight(expedition, current, flight, ascending)?;
                self.transitions
                    .push(json!({"from":current,"to":position(expedition)}));
                Ok(0.15)
            }
        }
    }

    fn check_floor(&mut self, world: &Sandbox, at: StoreyPosition) -> Result<(), &'static str> {
        let floor = world
            .active_interior()
            .and_then(|s| s.floor(at.level))
            .ok_or("missing occupied floor")?;
        let seen = reachable(world, floor, at.point);
        let mut doors = Vec::new();
        for portal in self.private.iter().filter(|p| p.anchor.level == at.level) {
            let (a, b) = (portal.approach.point, portal.anchor.point);
            if !seen.contains(&a)
                || seen.contains(&b)
                || world.door_open_at(portal.anchor)
                || [(a, b), (b, a)].into_iter().any(|(p, q)| {
                    world.can_step_between(p, q)
                        || world.interaction_feature_between(p, q) != Some(Feature::Door)
                })
            {
                return Err(
                    "closed private threshold is bypassable, asymmetric or inaccessible from its shared floor",
                );
            }
            doors.push(json!({"approach":a,"anchor":b}));
        }
        self.checked_on_floor
            .push(json!({"level":at.level,"reachableCommonTiles":seen.len(),"privateDoors":doors}));
        Ok(())
    }

    pub(super) fn neighbors_closed(&self, world: &Sandbox) -> bool {
        self.other_common_doors
            .iter()
            .all(|&door| !world.door_open_at(door))
            && self
                .private
                .iter()
                .filter(|p| {
                    p.anchor != self.lower.door.anchor && p.anchor != self.upper.door.anchor
                })
                .all(|p| {
                    !world.door_open_at(p.anchor)
                        && (p.anchor.level != world.player_level()
                            || !world.can_step_between(p.approach.point, p.anchor.point))
                })
    }

    pub(super) fn report(&self, rooms: &[Value]) -> Result<Value, &'static str> {
        if self.locked != [self.lower.door.anchor, self.upper.door.anchor]
            || self.checked_on_floor.len() != self.flights.len()
            || rooms.len() != 5
            || self.transitions.len() != self.flights.len() * 2
            || self.saved_bytes.is_none()
        {
            return Err("incomplete studio visit");
        }
        let mut report = json!({"street":self.street,"sidewalk":self.sidewalk,"privateDoorsChecked":self.locked,
            "floorChecks":self.checked_on_floor,"roomsVisited":rooms,"stairTransitions":self.transitions,"walks":self.walks,
            "byteIdenticalCheckpointBytes":self.saved_bytes,"roofStairHead":self.flights.last().unwrap().upper});
        if let Some(g) = self.gallery {
            if self.gallery_stops.len() != 5
                || self.entered.len() != 2
                || self.threshold_views.len() != 2
                || self.stair_door_checks.len() != self.flights.len()
            {
                return Err("incomplete cross-hall walk");
            }
            report["gallery"] = json!({"junctions":g.junctions,"tips":g.tips,"visits":self.gallery_stops,"crossedPrivateThresholds":self.entered,"thresholdViews":self.threshold_views});
            report["enclosedStair"] = json!({"closedThresholdChecks":self.stair_door_checks,"otherCommonDoorsStillClosed":self.other_common_doors});
        }
        if let Some(t) = &self.transfer {
            report["transfer"] = t.clone();
        }
        Ok(report)
    }
}

fn reachable(world: &Sandbox, floor: &FloorPlan, at: Point) -> BTreeSet<Point> {
    let mut seen = BTreeSet::from([at]);
    let mut queue = VecDeque::from([at]);
    while let Some(p) = queue.pop_front() {
        for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if !seen.contains(&q) && floor.cell(q).is_some() && world.can_step_between(p, q) {
                seen.insert(q);
                queue.push_back(q);
            }
        }
    }
    seen
}
