use super::super::assembly_view::{Cutaway, ForegroundCutaway, RegionalOccluder};
use super::{
    Expedition, HousingDemo, Stage, Visit, at_ground, capture_frame, clear, finished_demo_capture,
    manhattan, position, route_between, street_approach, visit_footprint, walk,
};
use bevy::{camera::primitives::Aabb, ecs::system::SystemParam, prelude::*};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, DetachedHouseFamily, Point, RoomKind, Terrain,
    region::{LandUse, SettlementKind},
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

pub(super) const CAPTURES: [&str; 4] = [
    "01-house-frontage.png",
    "02-ground-interior.png",
    "03-restored-bedroom.png",
    "04-back-on-street.png",
];
const DETACHED_GENERATOR_VERSION: u32 = 8;
const WINDOW_CHUNKS: i32 = 4;

struct GroundWalk {
    target: Point,
    room: Option<RoomKind>,
    doors: Vec<Point>,
}

pub(super) struct DetachedVisit {
    ground_walks: [GroundWalk; 3],
    pub(super) geometry: Value,
}

pub(super) fn choose(world: &RegionalWorld, family: DetachedHouseFamily) -> Option<Visit> {
    if world.version() < DETACHED_GENERATOR_VERSION {
        return None;
    }
    let artery = world.metro_survey_route();
    let suburban_probes = artery.iter().flat_map(|route| {
        route
            .points
            .iter()
            .rev()
            .copied()
            .take_while(|&point| point != route.edge)
            .step_by(144)
            .take(6)
    });
    let mut towns: Vec<_> = world
        .atlas()
        .settlements()
        .iter()
        .filter(|site| site.kind == SettlementKind::Town)
        .map(|site| (manhattan(world.spawn(), site.center), site.id, site.center))
        .collect();
    towns.sort_unstable();
    let probes = suburban_probes.chain(towns.into_iter().take(12).map(|(_, _, center)| center));
    let mut visited_chunks = BTreeSet::new();
    let mut visited_plans = BTreeSet::new();
    for probe in probes {
        let center = probe.chunk();
        let mut plans = Vec::new();
        for y in center.y - WINDOW_CHUNKS..=center.y + WINDOW_CHUNKS {
            for x in center.x - WINDOW_CHUNKS..=center.x + WINDOW_CHUNKS {
                let chunk = ChunkCoord::new(x, y);
                if visited_chunks.insert(chunk) {
                    plans.extend(world.buildings_in_chunk(chunk).into_iter().filter(|plan| {
                        plan.kind == BuildingKind::House
                            && plan.detached_family == Some(family)
                            && visited_plans.insert(plan.id)
                    }));
                }
            }
        }
        plans.sort_unstable_by_key(|plan| (manhattan(probe, plan.door), plan.id));
        if let Some(visit) = plans
            .iter()
            .find_map(|plan| select(world, plan, family, probe))
        {
            return Some(visit);
        }
    }
    None
}

fn select(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    family: DetachedHouseFamily,
    probe: Point,
) -> Option<Visit> {
    let atlas = world.atlas().sample(plan.door)?;
    let settlement = atlas.settlement?;
    if !matches!(atlas.land_use, LandUse::Suburban | LandUse::Town) {
        return None;
    }
    let (center, chunks) = visit_footprint(plan);
    if chunks.len() < 2 {
        return None;
    }
    let start = street_approach(world, plan)?;
    let structure = plan.resolved_storeys.as_deref()?;
    let stairs = *structure
        .stairs
        .iter()
        .find(|flight| flight.lower.level == 0)?;
    let lower = structure.floor(0)?;
    let upper = structure.floor(stairs.upper.level)?;
    if stairs.lower.level != 0 || stairs.upper.level != 1 || plan.dwellings.len() != 1 {
        return None;
    }

    let mut opened = BTreeSet::from([plan.door]);
    let ground_doors: Vec<_> = floor_doors(lower).collect();
    let living = ground_room(
        lower,
        plan.door,
        RoomKind::Living,
        &ground_doors,
        &mut opened,
    )?;
    let kitchen = ground_room(
        lower,
        living.target,
        RoomKind::Kitchen,
        &ground_doors,
        &mut opened,
    )?;
    let to_stair = route_between(kitchen.target, stairs.lower.point, false, |point| {
        clear(lower, point, &ground_doors)
    })?;
    let landing = ground_walk(stairs.lower.point, None, &to_stair, lower, &mut opened);
    let (bedroom_door, bedroom) = sleeping_route(upper, stairs.upper.point)?;
    let neighbors = floor_doors(upper)
        .filter(|&door| door != bedroom_door)
        .map(|point| StoreyPosition {
            point,
            level: upper.level,
        })
        .collect();

    // Query the same complete plan through each affected chunk and compare the
    // streamed ground cells with the point API before recording the tour.
    for &coord in &chunks {
        let streamed = world.chunk(coord);
        if !world
            .buildings_in_chunk(coord)
            .iter()
            .any(|candidate| candidate == plan)
            || !plan
                .tiles
                .iter()
                .filter(|point| point.chunk() == coord)
                .all(|&point| {
                    let tile = world.tile(point);
                    tile.terrain == Terrain::Floor && streamed.tile(point) == Some(tile)
                })
        {
            return None;
        }
    }

    let upper_support = upper
        .cells
        .iter()
        .filter(|cell| cell.kind != FloorCellKind::Opening)
        .count();
    let lower_support = lower
        .cells
        .iter()
        .filter(|cell| cell.kind != FloorCellKind::Opening)
        .count();
    let ground_only = lower
        .cells
        .iter()
        .filter(|cell| upper.cell(cell.point).is_none())
        .count();
    let geometry = json!({
        "family": format!("{family:?}"),
        "settlement": settlement.id,
        "settlementKind": format!("{:?}", settlement.kind),
        "landUse": format!("{:?}", atlas.land_use),
        "entrance": plan.door,
        "startTerrain": world.tile(start).terrain,
        "siteProbe": probe,
        "verifiedFootprintChunks": chunks,
        "groundFootprintTiles": lower.cells.len(),
        "groundSupportTiles": lower_support,
        "upperFootprintTilesIncludingOpening": upper.cells.len(),
        "upperSupportTiles": upper_support,
        "upperOpeningTiles": upper.cells.len() - upper_support,
        "groundTilesOutsideUpperFootprint": ground_only,
        "groundDoorsRequiredByPlan": opened,
    });
    Some(Visit {
        id: plan.id,
        center,
        start,
        entry: plan.door,
        exit: start,
        stairs,
        unit: StoreyPosition {
            point: bedroom_door,
            level: upper.level,
        },
        furnished_room: bedroom,
        neighbors,
        footprint_chunks: chunks.len(),
        floor_count: structure.above_ground_floors(),
        dwellings: plan.dwellings.len(),
        private_cells: plan.dwellings[0].cells.len(),
        retail: None,
        infill: None,
        detached: Some(DetachedVisit {
            ground_walks: [living, kitchen, landing],
            geometry,
        }),
    })
}

fn floor_doors(floor: &FloorPlan) -> impl Iterator<Item = Point> + '_ {
    floor
        .cells
        .iter()
        .filter_map(|cell| (cell.kind == FloorCellKind::Door).then_some(cell.point))
}

fn ground_room(
    floor: &FloorPlan,
    start: Point,
    role: RoomKind,
    doors: &[Point],
    opened: &mut BTreeSet<Point>,
) -> Option<GroundWalk> {
    let mut targets: Vec<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Room(role) && clear(floor, cell.point, doors))
        .map(|cell| cell.point)
        .collect();
    targets.sort_unstable_by_key(|&point| (manhattan(start, point), point));
    targets.into_iter().find_map(|target| {
        let path = route_between(start, target, false, |point| clear(floor, point, doors))?;
        Some(ground_walk(target, Some(role), &path, floor, opened))
    })
}

fn ground_walk(
    target: Point,
    room: Option<RoomKind>,
    path: &VecDeque<Point>,
    floor: &FloorPlan,
    opened: &mut BTreeSet<Point>,
) -> GroundWalk {
    let doors = path
        .iter()
        .copied()
        .filter(|&point| floor.cell(point) == Some(FloorCellKind::Door) && opened.insert(point))
        .collect();
    GroundWalk {
        target,
        room,
        doors,
    }
}

fn sleeping_route(floor: &FloorPlan, landing: Point) -> Option<(Point, Point)> {
    let mut best = None;
    for door in floor_doors(floor) {
        if route_between(landing, door, true, |point| clear(floor, point, &[])).is_none() {
            continue;
        }
        for cell in floor
            .cells
            .iter()
            .filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Rest))
        {
            let target = cell.point;
            if !clear(floor, target, &[])
                || route_between(landing, target, false, |point| clear(floor, point, &[])).is_some()
            {
                continue;
            }
            let Some(path) =
                route_between(landing, target, false, |point| clear(floor, point, &[door]))
            else {
                continue;
            };
            let near_fixture = floor
                .props
                .iter()
                .any(|prop| manhattan(prop.point, target) <= 2);
            let rank = (near_fixture, path.len(), door, target);
            if path.len() >= 4 && best.as_ref().is_none_or(|(score, _)| rank > *score) {
                best = Some((rank, (door, target)));
            }
        }
    }
    best.map(|(_, route)| route)
}

pub(super) fn script(
    visit: &Visit,
    house: &DetachedVisit,
    foreground_evidence: bool,
) -> VecDeque<Stage> {
    use Stage::{CheckPrivacy, Frame, ObserveRoom, Open, SaveReload, Shot, Stair};

    let mut stages = VecDeque::from([
        Frame {
            zoom: 1.35,
            street: true,
            status: "The house entrance is reached from the street.",
        },
        Shot(CAPTURES[0]),
        walk(at_ground(visit.entry), true),
        Open(at_ground(visit.entry)),
        walk(at_ground(visit.entry), false),
    ]);
    for step in &house.ground_walks {
        for &door in &step.doors {
            stages.extend([walk(at_ground(door), true), Open(at_ground(door))]);
        }
        let at = at_ground(step.target);
        stages.push_back(walk(at, false));
        if let Some(kind) = step.room {
            stages.push_back(ObserveRoom { at, kind });
        }
        if step.room == Some(RoomKind::Kitchen) {
            stages.extend([
                Frame {
                    zoom: 1.06,
                    street: false,
                    status: "Reached the living room and kitchen through the ground-floor layout.",
                },
                Shot(CAPTURES[1]),
            ]);
            if foreground_evidence {
                stages.push_back(Stage::Foreground(ForegroundStage::Begin(
                    ForegroundSpot::Kitchen,
                )));
            }
        }
    }
    let bedroom = StoreyPosition {
        point: visit.furnished_room,
        level: visit.unit.level,
    };
    stages.push_back(Stair(true));
    if foreground_evidence {
        stages.extend([
            Frame {
                zoom: 1.38,
                street: false,
                status: "The stairs reach the upper landing beside the bedroom.",
            },
            Stage::Foreground(ForegroundStage::Begin(ForegroundSpot::Landing)),
        ]);
    }
    stages.extend([
        walk(visit.unit, true),
        CheckPrivacy,
        Open(visit.unit),
        walk(bedroom, false),
        SaveReload,
        ObserveRoom {
            at: bedroom,
            kind: RoomKind::Rest,
        },
        Frame {
            zoom: 1.0,
            street: false,
            status: "Reloaded upstairs in the bedroom with the same door states.",
        },
        Shot(CAPTURES[2]),
        walk(visit.stairs.upper, false),
        Stair(false),
        walk(at_ground(visit.exit), false),
        Frame {
            zoom: 1.35,
            street: true,
            status: "Returned to the street after descending the same stairs.",
        },
        Shot(CAPTURES[3]),
    ]);
    stages
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ForegroundSpot {
    Kitchen,
    Landing,
}

impl ForegroundSpot {
    fn file(self, enabled: bool) -> &'static str {
        match (self, enabled) {
            (Self::Kitchen, false) => "foreground-ground-disabled.png",
            (Self::Kitchen, true) => "foreground-ground-enabled.png",
            (Self::Landing, false) => "foreground-landing-disabled.png",
            (Self::Landing, true) => "foreground-landing-enabled.png",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ForegroundStage {
    Begin(ForegroundSpot),
    Capture(ForegroundSpot, bool),
    Await(ForegroundSpot, bool, u8),
}

type ProofCamera<'w, 's> = Query<
    'w,
    's,
    (
        &'static Camera,
        &'static GlobalTransform,
        &'static Projection,
    ),
    With<Camera3d>,
>;
type ExteriorPieces<'w, 's> = Query<
    'w,
    's,
    (
        &'static Cutaway,
        &'static RegionalOccluder,
        &'static Visibility,
        &'static Aabb,
        &'static GlobalTransform,
    ),
>;

#[derive(SystemParam)]
pub(crate) struct ForegroundView<'w, 's> {
    cutaway: Res<'w, ForegroundCutaway>,
    camera: ProofCamera<'w, 's>,
    pieces: ExteriorPieces<'w, 's>,
}

#[derive(Default)]
pub(super) struct ForegroundEvidence {
    pub(super) images: Vec<&'static str>,
    expected: BTreeMap<Point, i8>,
    disabled: Option<DisabledView>,
    comparisons: Vec<Value>,
    checked_buildings: BTreeSet<Point>,
}

#[derive(PartialEq)]
struct CapturePose {
    player: StoreyPosition,
    render_origin: Point,
    camera: Transform,
    scale: f32,
    projection_area: Rect,
}

struct DisabledView {
    pose: CapturePose,
    snapshot: String,
    pieces: BTreeMap<Point, BTreeMap<i8, PieceCount>>,
    witnesses: Vec<Point>,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
struct PieceCount {
    displayed: usize,
    hidden: usize,
}

impl ForegroundView<'_, '_> {
    fn capture_pose(&self, expedition: &Expedition) -> Result<CapturePose, &'static str> {
        let Ok((_, transform, Projection::Orthographic(projection))) = self.camera.single() else {
            return Err("foreground comparison requires the orthographic camera");
        };
        Ok(CapturePose {
            player: position(expedition),
            render_origin: expedition.render_origin,
            camera: transform.compute_transform(),
            scale: projection.scale,
            projection_area: projection.area,
        })
    }

    fn exterior_counts(&self, active: Point) -> BTreeMap<Point, BTreeMap<i8, PieceCount>> {
        let mut counts: BTreeMap<Point, BTreeMap<i8, PieceCount>> = BTreeMap::new();
        for (cutaway, occluder, visibility, _, _) in &self.pieces {
            if cutaway.inside || cutaway.building == active {
                continue;
            }
            let count = counts
                .entry(cutaway.building)
                .or_default()
                .entry(occluder.level)
                .or_default();
            if *visibility == Visibility::Hidden {
                count.hidden += 1;
            } else {
                count.displayed += 1;
            }
        }
        counts
    }

    fn witnesses(
        &self,
        active: Point,
        expected: &BTreeMap<Point, i8>,
        player: Point,
    ) -> Vec<Point> {
        let Ok((camera, view, _)) = self.camera.single() else {
            return Vec::new();
        };
        let Some(viewport) = camera.logical_viewport_rect() else {
            return Vec::new();
        };
        let mut nearby: Vec<_> = self
            .pieces
            .iter()
            .filter_map(|(cutaway, _, visibility, bounds, transform)| {
                let id = cutaway.building;
                let distance = manhattan(player, id);
                (!cutaway.inside
                    && id != active
                    && distance <= 36
                    && *visibility != Visibility::Hidden
                    && !expected.contains_key(&id)
                    && intersects_view(camera, view, viewport, transform, bounds))
                .then_some((distance, id))
            })
            .collect();
        nearby.sort_unstable();
        nearby.dedup();
        nearby.into_iter().take(3).map(|(_, id)| id).collect()
    }
}

fn intersects_view(
    camera: &Camera,
    view: &GlobalTransform,
    viewport: Rect,
    transform: &GlobalTransform,
    bounds: &Aabb,
) -> bool {
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                let corner = Vec3::from(bounds.center)
                    + Vec3::from(bounds.half_extents) * Vec3::new(x, y, z);
                if let Ok(px) = camera.world_to_viewport(view, transform.transform_point(corner)) {
                    min = min.min(px);
                    max = max.max(px);
                }
            }
        }
    }
    min.x < viewport.max.x
        && min.y < viewport.max.y
        && max.x > viewport.min.x
        && max.y > viewport.min.y
}

pub(super) fn compare_foreground(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut HousingDemo,
    view: &ForegroundView,
    stage: ForegroundStage,
) -> Result<f32, &'static str> {
    let evidence = &mut demo.foreground;
    let active = demo.visit.id;
    match stage {
        ForegroundStage::Begin(spot) => {
            if !expedition.foreground_cutaways_enabled
                || expedition.world.active_storeys().map(|plan| plan.id) != Some(active)
                || !evidence.expected.is_empty()
            {
                return Err("foreground comparison started outside the selected interior");
            }
            let limits = view.cutaway.limits();
            if limits.is_empty() {
                return if spot == ForegroundSpot::Kitchen {
                    Err("no foreground building obstructed the kitchen view")
                } else {
                    Ok(0.0)
                };
            }
            if limits.contains_key(&active) {
                return Err("a foreground cap targeted the active house");
            }
            if spot == ForegroundSpot::Landing
                && view
                    .witnesses(active, limits, expedition.world.player())
                    .is_empty()
            {
                return Ok(0.0);
            }
            evidence.expected.clone_from(limits);
            expedition.foreground_cutaways_enabled = false;
            expedition.camera_snap = true;
            demo.stages
                .push_front(Stage::Foreground(ForegroundStage::Capture(spot, false)));
            Ok(0.45)
        }
        ForegroundStage::Capture(spot, enabled) => {
            let pose = view.capture_pose(expedition)?;
            let snapshot = expedition
                .world
                .to_json()
                .map_err(|_| "could not read the save state for the comparison")?;
            let pieces = view.exterior_counts(active);
            if expedition.foreground_cutaways_enabled != enabled {
                return Err("foreground capture was taken in the wrong mode");
            }
            if enabled {
                let disabled = evidence
                    .disabled
                    .take()
                    .ok_or("the disabled comparison capture is missing")?;
                if pose != disabled.pose
                    || snapshot != disabled.snapshot
                    || view.cutaway.limits() != &evidence.expected
                {
                    return Err(
                        "foreground comparison changed the camera, player, save state, or cap selection",
                    );
                }
                let caps = evidence.expected.iter().map(|(&id, &level)| {
                    let before = disabled.pieces.get(&id).ok_or("missing uncapped foreground geometry")?;
                    let after = pieces.get(&id).ok_or("missing capped foreground geometry")?;
                    let hidden = verified_cap(before, after, level).ok_or("rendered foreground levels did not match the cap")?;
                    Ok(json!({"building": id, "lowestHiddenStorey": level, "hiddenExteriorPieces": hidden}))
                }).collect::<Result<Vec<_>, &'static str>>()?;
                if disabled
                    .witnesses
                    .iter()
                    .any(|id| disabled.pieces.get(id) != pieces.get(id))
                {
                    return Err("an uncapped neighboring building changed visibility");
                }
                evidence
                    .checked_buildings
                    .extend(evidence.expected.keys().copied());
                evidence.comparisons.push(json!({
                    "spot": format!("{spot:?}"),
                    "disabledImage": spot.file(false),
                    "enabledImage": spot.file(true),
                    "player": pose.player,
                    "cameraRenderOrigin": pose.render_origin,
                    "cameraTranslation": pose.camera.translation.to_array(),
                    "cameraRotation": pose.camera.rotation.to_array(),
                    "orthographicScale": pose.scale,
                    "unchangedSaveBytes": true,
                    "caps": caps,
                    "retainedNearbyBuildings": disabled.witnesses,
                }));
            } else {
                if !view.cutaway.limits().is_empty() {
                    return Err("foreground caps remained while the cutaway was disabled");
                }
                let witnesses = view.witnesses(active, &evidence.expected, pose.player.point);
                if witnesses.is_empty() {
                    return Err(
                        "the comparison could not identify an uncapped neighboring exterior in view",
                    );
                }
                evidence.disabled = Some(DisabledView {
                    pose,
                    snapshot,
                    pieces,
                    witnesses,
                });
            }
            capture_frame(commands, expedition, spot.file(enabled));
            evidence.images.push(spot.file(enabled));
            demo.stages
                .push_front(Stage::Foreground(ForegroundStage::Await(spot, enabled, 0)));
            Ok(0.30)
        }
        ForegroundStage::Await(spot, enabled, attempts) => {
            if !finished_demo_capture(
                &expedition.capture_dir.join(spot.file(enabled)),
                demo.started,
            ) {
                if attempts >= 40 {
                    return Err("the foreground comparison capture did not finish");
                }
                demo.stages
                    .push_front(Stage::Foreground(ForegroundStage::Await(
                        spot,
                        enabled,
                        attempts + 1,
                    )));
                return Ok(0.15);
            }
            if enabled {
                evidence.expected.clear();
                Ok(0.0)
            } else {
                expedition.foreground_cutaways_enabled = true;
                expedition.camera_snap = true;
                demo.stages
                    .push_front(Stage::Foreground(ForegroundStage::Capture(spot, true)));
                Ok(0.45)
            }
        }
    }
}

fn verified_cap(
    before: &BTreeMap<i8, PieceCount>,
    after: &BTreeMap<i8, PieceCount>,
    cap: i8,
) -> Option<usize> {
    if before.len() != after.len() {
        return None;
    }
    let mut hidden = 0;
    for (&level, count) in before {
        let current = after.get(&level)?;
        if level >= cap {
            if count.hidden != 0 || current.displayed != 0 || current.hidden != count.displayed {
                return None;
            }
            hidden += current.hidden;
        } else if current != count {
            return None;
        }
    }
    (hidden != 0).then_some(hidden)
}

impl ForegroundEvidence {
    pub(super) fn finish(
        &self,
        view: &ForegroundView,
        expedition: &Expedition,
        active: Point,
    ) -> Result<Option<Value>, &'static str> {
        if self.comparisons.is_empty() {
            return Ok(None);
        }
        let counts = view.exterior_counts(active);
        if !expedition.foreground_cutaways_enabled
            || !view.cutaway.limits().is_empty()
            || self.checked_buildings.iter().any(|id| {
                !counts.get(id).is_some_and(|levels| {
                    !levels.is_empty() && levels.values().all(|count| count.hidden == 0)
                })
            })
        {
            return Err("foreground geometry was not restored on the street");
        }
        Ok(Some(json!({
            "comparisons": self.comparisons,
            "restoredExteriorBuildingsOnStreet": self.checked_buildings,
            "streetCaps": [],
            "solver": view.cutaway.stats(),
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    #[test]
    fn foreground_proof_requires_exterior_pieces_to_follow_the_cap() {
        let visible = PieceCount {
            displayed: 2,
            hidden: 0,
        };
        let hidden = PieceCount {
            displayed: 0,
            hidden: 2,
        };
        let before = BTreeMap::from([(0, visible), (1, visible), (2, visible)]);
        let after = BTreeMap::from([(0, visible), (1, hidden), (2, hidden)]);
        assert_eq!(verified_cap(&before, &after, 1), Some(4));
        assert_eq!(verified_cap(&before, &after, 2), None);
        assert_eq!(verified_cap(&before, &before, 1), None);
    }

    #[test]
    fn sleeping_route_requires_a_closed_portal_between_landing_and_room() {
        let at = |x| Point::new(x, -5);
        let mut floor = FloorPlan {
            edges: Vec::new(),
            level: 1,
            cells: (0..=5)
                .map(|x| FloorCell {
                    point: at(x),
                    kind: match x {
                        0 | 1 => FloorCellKind::Room(RoomKind::Circulation),
                        2 => FloorCellKind::Door,
                        _ => FloorCellKind::Room(RoomKind::Rest),
                    },
                })
                .collect(),
            props: Vec::new(),
        };
        assert_eq!(sleeping_route(&floor, at(0)), Some((at(2), at(5))));
        floor.cells[2].kind = FloorCellKind::Room(RoomKind::Circulation);
        assert_eq!(sleeping_route(&floor, at(0)), None);
    }
}
