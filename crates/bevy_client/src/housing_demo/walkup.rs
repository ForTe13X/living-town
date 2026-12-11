//! Matched visits to one walk-up before and after its circulation changes.
use super::{
    BuildingKind, BuildingPlan, ChunkCoord, FloorCellKind, FloorPlan, HousingScene, LandUse, Point,
    RegionalWorld, RoomKind, Sandbox, SettlementKind, Stage, StoreyPosition, Value, Visit,
    at_ground, choose_room, clear, infill_belt_probes, json, manhattan, neighbors_are_closed,
    route, route_between, select_visit, visit_footprint, walk,
};
use std::collections::{BTreeSet, VecDeque};
use worldgen::regional::{INDUSTRY_REGION_GENERATOR_VERSION, WALKUP_REGION_GENERATOR_VERSION};

pub(super) const CAPTURES: [&str; 5] = [
    "01-walkup-street.png",
    "02-walkup-closed-threshold.png",
    "03-walkup-shared-circulation.png",
    "04-walkup-restored-dwelling.png",
    "05-walkup-returned-to-street.png",
];

#[derive(Clone, Copy)]
struct Vestibule {
    door: StoreyPosition,
    room: StoreyPosition,
    peer: StoreyPosition,
}

pub(super) struct WalkupVisit {
    vestibule: Option<Vestibule>,
    seam_target: StoreyPosition,
    peer_room: Point,
    comparison: Value,
    blocked_shared: bool,
    observed_vestibule: bool,
    blocked_private_step: bool,
    reloaded: bool,
    seam_steps: Vec<(StoreyPosition, StoreyPosition)>,
    flights: Vec<(StoreyPosition, StoreyPosition)>,
}

impl WalkupVisit {
    pub(super) fn shared_door(&self) -> Option<StoreyPosition> {
        self.vestibule.map(|vestibule| vestibule.door)
    }

    pub(super) fn record_walk(&mut self, mut from: StoreyPosition, path: &VecDeque<Point>) {
        for &point in path {
            let to = StoreyPosition { point, ..from };
            if to.point.chunk() != from.point.chunk() {
                self.seam_steps.push((from, to));
            }
            from = to;
        }
    }

    pub(super) fn record_stair(&mut self, from: StoreyPosition, to: StoreyPosition) {
        self.flights.push((from, to));
    }

    pub(super) fn check_shared(
        &mut self,
        world: &mut Sandbox,
        current: StoreyPosition,
        visit: &Visit,
    ) -> Result<(), &'static str> {
        let entry = self.vestibule.ok_or("missing shared vestibule")?;
        if route(world, entry.room.point, false).is_some()
            || !neighbors_are_closed(world, &[entry.door, entry.peer, visit.unit])
            || !blocked_step(world, current, entry.door)
        {
            return Err("the closed shared door did not block access to its vestibule");
        }
        self.blocked_shared = true;
        Ok(())
    }

    pub(super) fn observe_vestibule(
        &mut self,
        world: &Sandbox,
        current: StoreyPosition,
        visit: &Visit,
    ) -> Result<(), &'static str> {
        let entry = self.vestibule.ok_or("missing shared vestibule")?;
        let cell = world
            .active_storeys()
            .and_then(|plan| plan.floor(current.level))
            .and_then(|floor| floor.cell(current.point));
        if current != entry.room
            || cell != Some(FloorCellKind::Room(RoomKind::Circulation))
            || !world.door_open_at(entry.door)
            || !neighbors_are_closed(world, &[entry.peer, visit.unit])
            || !neighbors_are_closed(world, &visit.neighbors)
            || route(world, visit.furnished_room, false).is_some()
        {
            return Err("opening the shared door did not preserve private access");
        }
        self.observed_vestibule = true;
        Ok(())
    }

    pub(super) fn check_privacy(
        &mut self,
        world: &mut Sandbox,
        current: StoreyPosition,
        visit: &Visit,
    ) -> Result<(), &'static str> {
        if !blocked_step(world, current, visit.unit) {
            return Err("normal movement accepted a closed private door");
        }
        self.blocked_private_step = true;
        Ok(())
    }

    pub(super) fn verify_reload(
        &mut self,
        world: &Sandbox,
        before: &str,
    ) -> Result<(), &'static str> {
        let after = world
            .to_json()
            .map_err(|_| "could not serialize the restored walk-up")?;
        if before != after {
            return Err("the restored walk-up did not preserve its checkpoint bytes");
        }
        if route(world, self.peer_room, false).is_some() {
            return Err("the restored open dwelling reached a closed neighboring dwelling");
        }
        if let Some(vestibule) = self.vestibule
            && (!world.door_open_at(vestibule.door) || world.door_open_at(vestibule.peer))
        {
            return Err("shared door isolation changed when loading the walk-up save");
        }
        self.reloaded = true;
        Ok(())
    }

    pub(super) fn report(&self, world: &Sandbox) -> Result<Value, &'static str> {
        let upstairs_seam = self
            .seam_steps
            .iter()
            .any(|(from, _)| from.level == self.seam_target.level);
        if !self.blocked_private_step
            || !self.reloaded
            || !upstairs_seam
            || self.flights.len() != 2
            || self.flights[0] != (self.flights[1].1, self.flights[1].0)
        {
            return Err("the visit did not prove private access, stairs, save, and a floor seam");
        }
        if let Some(vestibule) = self.vestibule
            && (!self.blocked_shared
                || !self.observed_vestibule
                || !world.door_open_at(vestibule.door)
                || world.door_open_at(vestibule.peer))
        {
            return Err("the visit did not prove shared-door access and isolation");
        }
        Ok(json!({
            "arrangement": if self.vestibule.is_some() { "paired vestibules" } else { "common hall" },
            "matchedBuilding": self.comparison,
            "sharedDoor": self.shared_door(),
            "peerSharedDoorStillClosed": self.vestibule.map(|entry| entry.peer),
            "vestibuleTileVisited": self.vestibule.map(|entry| entry.room),
            "sharedDoorBlockedBeforeOpening": self.vestibule.map(|_| self.blocked_shared),
            "walkedIntoVestibuleWithPrivateDoorsClosed": self.vestibule.map(|_| self.observed_vestibule),
            "privateDoorBlockedStepBeforeOpening": self.blocked_private_step,
            "closedNeighborRoomUnreachableAfterReload": self.peer_room,
            "chunkBoundarySteps": self.seam_steps.iter().map(|(from, to)| json!({
                "from": from, "to": to
            })).collect::<Vec<_>>(),
            "stairTransitions": self.flights.iter().map(|(from, to)| json!({
                "from": from, "to": to
            })).collect::<Vec<_>>(),
            "saveBytesRoundTrip": self.reloaded,
        }))
    }
}

fn blocked_step(world: &mut Sandbox, from: StoreyPosition, door: StoreyPosition) -> bool {
    from.level == door.level
        && manhattan(from.point, door.point) == 1
        && !world.step(door.point.x - from.point.x, door.point.y - from.point.y)
        && world.player() == from.point
        && world.player_level() == from.level
}

pub(super) fn build(seed: u64, scene: HousingScene) -> Option<(Sandbox, Visit, WalkupVisit)> {
    let version = match scene {
        HousingScene::WalkupHall => INDUSTRY_REGION_GENERATOR_VERSION,
        HousingScene::WalkupVestibule => WALKUP_REGION_GENERATOR_VERSION,
        _ => return None,
    };
    let hall_world = RegionalWorld::with_version(seed, INDUSTRY_REGION_GENERATOR_VERSION)?;
    let vestibule_world = RegionalWorld::with_version(seed, WALKUP_REGION_GENERATOR_VERSION)?;
    let metro = *vestibule_world
        .atlas()
        .settlements()
        .iter()
        .find(|settlement| settlement.kind == SettlementKind::Metro)?;
    let mut chunks = BTreeSet::new();
    let mut buildings = BTreeSet::new();
    let mut matches = infill_belt_probes(&vestibule_world, metro)
        .into_iter()
        .flat_map(|probe| {
            let center = probe.chunk();
            (-4..=4).flat_map(move |y| {
                (-4..=4).map(move |x| ChunkCoord::new(center.x + x, center.y + y))
            })
        })
        .filter(|&coord| chunks.insert(coord))
        .flat_map(|coord| vestibule_world.buildings_in_chunk(coord))
        .filter(|plan| plan.kind == BuildingKind::Apartment && buildings.insert(plan.id))
        .filter(|plan| {
            vestibule_world
                .atlas()
                .sample(plan.door)
                .is_some_and(|sample| {
                    sample.settlement == Some(metro) && sample.land_use == LandUse::Suburban
                })
        });
    let (visit, proof) =
        matches.find_map(|plan| pair(&hall_world, &vestibule_world, &plan, version))?;
    let world = Sandbox::new_region_at_version(seed, version, visit.start)?;
    Some((world, visit, proof))
}

fn pair(
    hall_world: &RegionalWorld,
    vestibule_world: &RegionalWorld,
    plan: &BuildingPlan,
    version: u32,
) -> Option<(Visit, WalkupVisit)> {
    let current = plan.resolved_storeys.as_ref()?;
    let upper = current.floor(1)?;
    let private_doors = dwelling_entries(plan, 1);
    let level_doors = floor_doors(upper);
    let shared: Vec<_> = level_doors
        .iter()
        .copied()
        .filter(|door| !private_doors.contains(door))
        .collect();
    if shared.len() != 2 || private_doors.len() != 2 {
        return None;
    }

    let hall_plan = hall_world
        .buildings_in_chunk(plan.id.chunk())
        .into_iter()
        .find(|other| other.id == plan.id)?;
    let hall = hall_plan.resolved_storeys.as_ref()?;
    let hall_upper = hall.floor(1)?;
    let hall_doors = floor_doors(hall_upper);
    let hall_entries = dwelling_entries(&hall_plan, 1);
    if hall_doors != hall_entries
        || hall_doors != shared
        || hall.floor(0) != current.floor(0)
        || hall.stairs != current.stairs
        || hall_plan.tiles != plan.tiles
        || hall_plan.dwellings.len() != plan.dwellings.len()
        || hall.floors.len() != current.floors.len()
        || !hall.floors.iter().zip(&current.floors).all(|(old, new)| {
            old.level == new.level
                && old
                    .cells
                    .iter()
                    .map(support)
                    .eq(new.cells.iter().map(support))
        })
    {
        return None;
    }

    let mut visit = select_visit(hall_world, &hall_plan, HousingScene::Infill)?;
    let (shared_door, peer) = (
        visit.unit.point,
        *shared.iter().find(|&&door| door != visit.unit.point)?,
    );
    let hall_peer = peer_room(&hall_plan, hall_upper, visit.unit)?;
    let hall_seam = seam_target(hall_upper, visit.furnished_room, &[visit.unit.point])?;
    let (private, middle) = private_doors.iter().find_map(|&door| {
        upper.cells.iter().find_map(|cell| {
            if cell.kind != FloorCellKind::Room(RoomKind::Circulation)
                || manhattan(cell.point, door) != 1
                || manhattan(cell.point, shared_door) != 1
                || route_between(visit.stairs.upper.point, cell.point, false, |point| {
                    clear(upper, point, &[])
                })
                .is_some()
            {
                return None;
            }
            let path = route_between(visit.stairs.upper.point, cell.point, false, |point| {
                clear(upper, point, &[shared_door])
            })?;
            path.contains(&shared_door).then_some((door, cell.point))
        })
    })?;
    let new_units = &plan.dwellings;
    let private_unit = new_units
        .iter()
        .find(|unit| unit.entrance == on_level(private, 1))?;
    let new_room = choose_room(upper, private, &private_unit.cells)?;
    let vestibule_peer = peer_room(plan, upper, private_unit.entrance)?;
    let vestibule_seam = seam_target(upper, new_room, &[shared_door, private])?;

    let (_, footprint) = visit_footprint(plan);
    if !footprint.iter().all(|&coord| {
        vestibule_world.buildings_in_chunk(coord).contains(plan)
            && hall_world.buildings_in_chunk(coord).contains(&hall_plan)
    }) {
        return None;
    }

    let comparison = json!({
        "building": plan.id,
        "hallGeneratorVersion": hall_world.version(),
        "vestibuleGeneratorVersion": vestibule_world.version(),
        "floorMasksAndSupportsMatch": true,
        "stairEndpointsAndTreadsMatch": true,
        "groundFloorMatches": true,
        "dwellingYieldMatches": true,
        "verifiedFootprintChunks": footprint,
        "visitedLevel": 1,
        "commonHallPrivateDoors": hall_doors,
        "vestibuleSharedDoors": shared,
        "vestibulePrivateDoors": private_doors,
    });
    let (vestibule, seam_target, peer_room) = if version == WALKUP_REGION_GENERATOR_VERSION {
        visit.unit = private_unit.entrance;
        visit.furnished_room = new_room;
        visit.private_cells = private_unit.cells.len();
        visit.neighbors = private_doors
            .iter()
            .copied()
            .filter(|&door| door != private)
            .map(|door| on_level(door, 1))
            .collect();
        (
            Some(Vestibule {
                door: on_level(shared_door, 1),
                room: on_level(middle, 1),
                peer: on_level(peer, 1),
            }),
            vestibule_seam,
            vestibule_peer,
        )
    } else {
        (None, hall_seam, hall_peer)
    };
    Some((
        visit,
        WalkupVisit {
            vestibule,
            seam_target: on_level(seam_target, 1),
            peer_room,
            comparison,
            blocked_shared: false,
            observed_vestibule: false,
            blocked_private_step: false,
            reloaded: false,
            seam_steps: Vec::new(),
            flights: Vec::new(),
        },
    ))
}

fn support(cell: &worldgen::storeys::FloorCell) -> (Point, bool) {
    (cell.point, cell.kind != FloorCellKind::Opening)
}

fn peer_room(plan: &BuildingPlan, floor: &FloorPlan, entered: StoreyPosition) -> Option<Point> {
    let peer = plan
        .dwellings
        .iter()
        .find(|unit| unit.entrance.level == entered.level && unit.entrance != entered)?;
    peer.cells
        .iter()
        .copied()
        .find(|&point| clear(floor, point, &[]))
}

fn dwelling_entries(plan: &BuildingPlan, level: i8) -> Vec<Point> {
    let mut doors: Vec<_> = plan
        .dwellings
        .iter()
        .filter(|unit| unit.entrance.level == level)
        .map(|unit| unit.entrance.point)
        .collect();
    doors.sort_unstable();
    doors
}

fn floor_doors(floor: &FloorPlan) -> Vec<Point> {
    floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
        .map(|cell| cell.point)
        .collect()
}

fn seam_target(floor: &FloorPlan, from: Point, open: &[Point]) -> Option<Point> {
    floor
        .cells
        .iter()
        .filter_map(|cell| {
            let point = cell.point;
            if point.chunk() == from.chunk() || !matches!(cell.kind, FloorCellKind::Room(_)) {
                return None;
            }
            let path = route_between(from, point, false, |point| clear(floor, point, open))?;
            Some((path.len(), point))
        })
        .min()
        .map(|(_, point)| point)
}

pub(super) fn script(visit: &Visit, proof: &WalkupVisit) -> VecDeque<Stage> {
    use Stage::{
        CheckPrivacy, CheckSharedDoor, Frame, ObserveVestibule, Open, SaveReload, Shot, Stair,
    };
    const FLOOR_VIEW_ZOOM: f32 = 1.36;
    let mut stages = VecDeque::from([
        Frame {
            zoom: 1.40,
            street: true,
            status: "Both visits use this walk-up and the same street entrance.",
        },
        Shot(CAPTURES[0]),
        walk(at_ground(visit.entry), true),
        Open(at_ground(visit.entry)),
        walk(visit.stairs.lower, false),
        Stair(true),
    ]);
    if let Some(vestibule) = proof.vestibule {
        stages.extend([
            walk(vestibule.door, true),
            CheckSharedDoor,
            Frame {
                zoom: FLOOR_VIEW_ZOOM,
                street: false,
                status: "The closed shared door blocks the way from the landing.",
            },
            Shot(CAPTURES[1]),
            Open(vestibule.door),
            walk(vestibule.room, false),
            ObserveVestibule,
            Frame {
                zoom: FLOOR_VIEW_ZOOM,
                street: false,
                status: "The shared door opens to a vestibule with its own private entrance.",
            },
        ]);
    } else {
        stages.extend([
            Frame {
                zoom: FLOOR_VIEW_ZOOM,
                street: false,
                status: "On this floor, the stair landing opens directly to a common hall.",
            },
            Shot(CAPTURES[1]),
            walk(visit.unit, true),
            Frame {
                zoom: FLOOR_VIEW_ZOOM,
                street: false,
                status: "The common hall serves the two private doors.",
            },
        ]);
    }
    let furnished = on_level(visit.furnished_room, visit.unit.level);
    stages.extend([
        CheckPrivacy,
        Shot(CAPTURES[2]),
        Open(visit.unit),
        walk(furnished, false),
        walk(proof.seam_target, false),
        walk(furnished, false),
        SaveReload,
        Frame {
            zoom: 1.02,
            street: false,
            status: "The restored dwelling remains open while the neighboring entrance stays closed.",
        },
        Shot(CAPTURES[3]),
        walk(visit.stairs.upper, false),
        Stair(false),
        walk(at_ground(visit.exit), false),
        Frame {
            zoom: 1.40,
            street: true,
            status: "Returned from the upper dwelling to the same street.",
        },
        Shot(CAPTURES[4]),
    ]);
    stages
}

fn on_level(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
