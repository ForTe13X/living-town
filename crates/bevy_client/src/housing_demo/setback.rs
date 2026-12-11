use super::super::assembly_view::storey_elevation;
use super::{
    HousingScene, Sandbox, Stage, Visit, at_ground, choose_room, clear, manhattan, route_between,
    street_approach, visit_footprint, walk,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, Terrain,
    region::{LandUse, SettlementKind},
    regional::RegionalWorld,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

pub(super) const CAPTURES: [&str; 5] = [
    "01-setback-frontage.png",
    "02-setback-lower-landing.png",
    "03-setback-upper-landing.png",
    "04-setback-restored-dwelling.png",
    "05-setback-returned-to-sidewalk.png",
];
pub(super) const TOWER_CAPTURES: [&str; 6] = [
    "01-tower-skyline.png",
    "02-tower-plinth.png",
    "03-tower-lower-landing.png",
    "04-tower-upper-landing.png",
    "05-tower-restored-dwelling.png",
    "06-tower-returned-to-sidewalk.png",
];
const TOWER_MIN_STOREYS: usize = 7;
const DOWNTOWN_RADIUS_METRES: i32 = 1_050;
const ADJACENT: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Edge {
    inside: Point,
    wall: Point,
    roof: Point,
}

impl Edge {
    fn faces_camera(self) -> bool {
        self.roof.x > self.wall.x || self.roof.y > self.wall.y
    }
}

#[derive(Default)]
struct Walking {
    steps: usize,
    seams: usize,
}

pub(super) struct SetbackVisit {
    flights: Vec<StairFlight>,
    structure: BuildingStoreys,
    edge: Edge,
    checked_edge: bool,
    transitions: Vec<(StoreyPosition, StoreyPosition)>,
    walks: BTreeMap<i8, Walking>,
    context: Value,
}

impl SetbackVisit {
    pub(super) fn record_walk(&mut self, from: StoreyPosition, path: &VecDeque<Point>) {
        let counts = self.walks.entry(from.level).or_default();
        counts.steps += path.len();
        let mut previous = from.point.chunk();
        for point in path {
            let next = point.chunk();
            counts.seams += usize::from(previous != next);
            previous = next;
        }
    }

    pub(super) fn record_flight(&mut self, from: StoreyPosition, to: StoreyPosition) {
        self.transitions.push((from, to));
    }

    pub(super) fn check_edge(
        &mut self,
        world: &mut Sandbox,
        current: StoreyPosition,
    ) -> Result<(), &'static str> {
        let top = self
            .flights
            .last()
            .expect("setback has flights")
            .upper
            .level;
        let edge = self.edge;
        if current
            != (StoreyPosition {
                point: edge.inside,
                level: top,
            })
            || world.active_storeys() != Some(&self.structure)
            || world.is_walkable(edge.roof)
            || world.is_walkable(edge.wall)
            || world.step(edge.wall.x - current.point.x, edge.wall.y - current.point.y)
            || world.player() != current.point
        {
            return Err("the upper exterior wall did not block a step toward the exposed roof");
        }
        self.checked_edge = true;
        Ok(())
    }

    pub(super) fn verify_reload(&self, world: &Sandbox) -> Result<(), &'static str> {
        if !self.checked_edge
            || world.active_storeys() != Some(&self.structure)
            || world.is_walkable(self.edge.roof)
            || world.is_walkable(self.edge.wall)
        {
            return Err("the setback floor or roof boundary changed after loading");
        }
        Ok(())
    }

    pub(super) fn report(
        &self,
        world: &Sandbox,
        saved: Option<StoreyPosition>,
    ) -> Result<Value, &'static str> {
        let top = self
            .flights
            .last()
            .expect("setback has flights")
            .upper
            .level;
        let expected = self
            .flights
            .iter()
            .map(|f| (f.lower, f.upper))
            .chain(self.flights.iter().rev().map(|f| (f.upper, f.lower)));
        if !self.checked_edge
            || !self.transitions.iter().copied().eq(expected)
            || saved.is_none_or(|position| position.level != top)
            || self.walks.get(&top).is_none_or(|walk| walk.steps == 0)
            || world.player_level() != 0
            || world.tile(world.player()).terrain != Terrain::Pavement
            || world.active_interior().is_some()
        {
            return Err(
                "the setback route did not traverse the changed storey and return to the sidewalk",
            );
        }
        let mut details = self.context.clone();
        details["physicalRoofBoundaryVerified"] = json!(self.checked_edge);
        details["stairTransitions"] = json!(
            self.transitions
                .iter()
                .map(|(from, to)| json!({"from": from, "to": to}))
                .collect::<Vec<_>>()
        );
        details["walksByStorey"] = json!(
            self.walks
                .iter()
                .map(|(level, walk)| json!({
                    "level": level, "steps": walk.steps, "chunkBoundarySteps": walk.seams,
                }))
                .collect::<Vec<_>>()
        );
        Ok(details)
    }
}

pub(super) fn choose(world: &RegionalWorld, scene: HousingScene) -> Option<(Visit, SetbackVisit)> {
    let tower = matches!(scene, HousingScene::Tower);
    let metro = world.spawn();
    let center = metro.chunk();
    let mut sampled = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut fallback = None;
    let rings: &[i32] = if tower {
        &[5, 11, 18, 27, 36, 44]
    } else {
        &[5, 11, 16]
    };
    for &radius in rings {
        let mut plans: Vec<_> = (center.y - radius..=center.y + radius)
            .flat_map(|y| {
                (center.x - radius..=center.x + radius).map(move |x| ChunkCoord::new(x, y))
            })
            .filter(|&coord| sampled.insert(coord))
            .flat_map(|coord| world.buildings_in_chunk(coord))
            .filter(|plan| plan.kind == BuildingKind::Apartment && seen.insert(plan.id))
            .filter(|plan| (usize::from(plan.storeys) >= TOWER_MIN_STOREYS) == tower)
            .filter(|plan| {
                !tower
                    || distance_squared(metro, plan.door)
                        <= i64::from(DOWNTOWN_RADIUS_METRES).pow(2)
            })
            .filter(|plan| {
                plan.resolved_storeys
                    .as_deref()
                    .and_then(|structure| footprint_reduction(structure, tower))
                    .is_some()
            })
            .collect();
        plans.sort_unstable_by_key(|plan| (manhattan(world.spawn(), plan.door), plan.id));
        for plan in plans {
            let Some((visit, mut proof)) = select(world, &plan, tower) else {
                continue;
            };
            let top = proof.structure.floor(visit.unit.level)?;
            let top_chunk = top.cells.first()?.point.chunk();
            let seam = top.cells.iter().any(|cell| cell.point.chunk() != top_chunk);
            let shows_sidewalk = visit.start.y > visit.entry.y;
            let shows_inset = proof.edge.faces_camera();
            let shows_both = shows_sidewalk && shows_inset;
            let paired_dwelling = !visit.neighbors.is_empty();
            let preferred_height = !tower || (8..=12).contains(&visit.floor_count);
            let rank = (
                !preferred_height,
                !shows_both,
                !shows_inset,
                !seam,
                !paired_dwelling,
                manhattan(world.spawn(), visit.start),
                visit.id,
            );
            if preferred_height && shows_both && seam && (paired_dwelling || tower) {
                proof.context["neighborhood"] = context(world, &plan, tower);
                return Some((visit, proof));
            }
            if fallback
                .as_ref()
                .is_none_or(|(previous, _, _)| rank < *previous)
            {
                proof.context["neighborhood"] = context(world, &plan, tower);
                fallback = Some((rank, visit, proof));
            }
        }
        if tower
            && radius >= 18
            && fallback
                .as_ref()
                .is_some_and(|(rank, _, _)| !rank.0 && !rank.1)
        {
            break;
        }
    }
    fallback.map(|(_, visit, proof)| (visit, proof))
}

fn select(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    tower: bool,
) -> Option<(Visit, SetbackVisit)> {
    let structure = plan.resolved_storeys.as_deref()?;
    let (below, top) = footprint_reduction(structure, tower)?;
    let sample = world.atlas().sample(plan.door)?;
    let settlement = sample.settlement?;
    if sample.water || sample.land_use != LandUse::Urban || settlement.kind != SettlementKind::Metro
    {
        return None;
    }
    let start = street_approach(world, plan)?;
    if world.tile(start).terrain != Terrain::Pavement {
        return None;
    }
    let flights: Vec<_> = (0..top.level)
        .map(|level| {
            structure
                .stairs
                .iter()
                .find(|f| f.lower.level == level && f.upper.level == level + 1)
                .copied()
        })
        .collect::<Option<_>>()?;
    let first = *flights.first()?;
    let last = *flights.last()?;
    let ground = structure.floor(0)?;
    route_between(plan.door, first.lower.point, false, |point| {
        clear(ground, point, &[])
    })?;
    for pair in flights.windows(2) {
        let floor = structure.floor(pair[0].upper.level)?;
        route_between(pair[0].upper.point, pair[1].lower.point, false, |point| {
            clear(floor, point, &[])
        })?;
    }
    let (dwelling, room, edge) = plan
        .dwellings
        .iter()
        .filter_map(|dwelling| {
            let door = dwelling.entrance.point;
            if dwelling.entrance.level != top.level
                || top.cell(door) != Some(FloorCellKind::Door)
                || !top
                    .props
                    .iter()
                    .any(|prop| dwelling.cells.contains(&prop.point))
            {
                return None;
            }
            route_between(last.upper.point, door, true, |point| clear(top, point, &[]))?;
            let room = choose_room(top, door, &dwelling.cells)?;
            if route_between(last.upper.point, room, false, |point| {
                clear(top, point, &[])
            })
            .is_some()
            {
                return None;
            }
            let edge = edges(below, top)
                .filter(|edge| {
                    route_between(last.upper.point, edge.inside, false, |point| {
                        clear(top, point, &[door])
                    })
                    .is_some()
                        && route_between(edge.inside, room, false, |point| {
                            clear(top, point, &[door])
                        })
                        .is_some()
                })
                .min_by_key(|edge| {
                    (
                        !edge.faces_camera(),
                        !clear(below, edge.roof, &[]),
                        manhattan(edge.inside, room),
                        edge.roof,
                    )
                })?;
            Some((dwelling, room, edge))
        })
        .min_by_key(|(dwelling, room, edge)| {
            (
                !edge.faces_camera(),
                manhattan(edge.inside, *room),
                dwelling.entrance,
            )
        })?;
    let neighbors = plan
        .dwellings
        .iter()
        .map(|unit| unit.entrance)
        .filter(|door| door.level == top.level && *door != dwelling.entrance)
        .collect();
    let (center, chunks) = visit_footprint(plan);
    if !verify_chunks(world, plan, &chunks) {
        return None;
    }
    let grade = structure.floor(0)?;
    let omitted: Vec<_> = below
        .cells
        .iter()
        .filter(|cell| top.cell(cell.point).is_none())
        .map(|cell| cell.point)
        .collect();
    let top_chunks = top
        .cells
        .iter()
        .map(|cell| cell.point.chunk())
        .collect::<BTreeSet<_>>();
    let mut context = json!({
        "settlement": settlement.id,
        "landUse": "Urban",
        "changedStorey": top.level,
        "precedingStorey": below.level,
        "floors": structure.floors.iter().map(floor_summary).collect::<Vec<_>>(),
        "removedFootprint": omitted,
        "roofExposureTiles": below.cells.iter().filter(|cell| cell.kind != FloorCellKind::Opening && top.cell(cell.point).is_none()).count(),
        "topFootprintChunks": top_chunks,
        "verifiedPlanChunks": chunks,
        "roofEdge": {"wall": edge.wall, "supportedBelow": edge.roof, "standingInside": edge.inside, "facesCamera": edge.faces_camera()},
        "groundFootprintTiles": grade.cells.len(),
    });
    if tower {
        context["changedStorey"] = json!(below.level + 1);
        context["topStorey"] = json!(top.level);
        context["roofSupportStorey"] = json!(below.level);
        context["storeyTiers"] = json!(tiers(structure));
        context["distanceFromMetroCenterMetres"] = json!(
            (distance_squared(settlement.center, plan.door) as f64)
                .sqrt()
                .round() as u32
        );
        context["topStoreyBaseHeightMetres"] =
            json!(storey_elevation(BuildingKind::Apartment, top.level));
    }
    Some((
        Visit {
            id: plan.id,
            center,
            start,
            entry: plan.door,
            exit: start,
            stairs: first,
            unit: dwelling.entrance,
            furnished_room: room,
            neighbors,
            footprint_chunks: chunks.len(),
            floor_count: structure.above_ground_floors(),
            dwellings: plan.dwellings.len(),
            private_cells: dwelling.cells.len(),
            retail: None,
            infill: None,
            detached: None,
        },
        SetbackVisit {
            flights,
            structure: structure.clone(),
            edge,
            checked_edge: false,
            transitions: Vec::new(),
            walks: BTreeMap::new(),
            context,
        },
    ))
}

fn distance_squared(a: Point, b: Point) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

fn footprint_reduction(
    structure: &BuildingStoreys,
    tower: bool,
) -> Option<(&FloorPlan, &FloorPlan)> {
    if tower {
        tower_reduction(structure)
    } else {
        reduction(structure)
    }
}

fn tower_reduction(structure: &BuildingStoreys) -> Option<(&FloorPlan, &FloorPlan)> {
    let floors: Vec<_> = structure
        .floors
        .iter()
        .filter(|floor| floor.level >= 0)
        .collect();
    if floors.len() < TOWER_MIN_STOREYS
        || floors.first()?.level != 0
        || floors.windows(2).any(|pair| {
            let [lower, upper] = [pair[0], pair[1]];
            upper.level != lower.level + 1
                || upper.cells.len() > lower.cells.len()
                || upper
                    .cells
                    .iter()
                    .any(|cell| lower.cell(cell.point).is_none())
        })
    {
        return None;
    }
    let top = *floors.last()?;
    // The narrower tower can keep the same footprint for several levels.
    // Find the actual roof underneath its cap wall, even when the floor just
    // below the cap shares its footprint.
    let roof = floors.into_iter().rev().find(|floor| {
        floor
            .cells
            .iter()
            .any(|cell| cell.kind != FloorCellKind::Opening && top.cell(cell.point).is_none())
    })?;
    Some((roof, top))
}

fn tiers(structure: &BuildingStoreys) -> Vec<Value> {
    let mut bands: Vec<(i8, i8, usize)> = Vec::new();
    for floor in structure.floors.iter().filter(|floor| floor.level >= 0) {
        let area = floor.cells.len();
        if let Some(last) = bands.last_mut().filter(|band| band.2 == area) {
            last.1 = floor.level;
        } else {
            bands.push((floor.level, floor.level, area));
        }
    }
    bands
        .into_iter()
        .map(|(base, top, area)| {
            json!({
                "firstStorey": base, "lastStorey": top, "footprintTiles": area,
            })
        })
        .collect()
}

fn reduction(structure: &BuildingStoreys) -> Option<(&FloorPlan, &FloorPlan)> {
    let top = structure.floors.iter().max_by_key(|floor| floor.level)?;
    if top.level < 2 {
        return None;
    }
    let below = structure.floor(top.level - 1)?;
    (top.cells.len() < below.cells.len()
        && top
            .cells
            .iter()
            .all(|cell| below.cell(cell.point).is_some())
        && below
            .cells
            .iter()
            .any(|cell| cell.kind != FloorCellKind::Opening && top.cell(cell.point).is_none()))
    .then_some((below, top))
}

fn edges<'a>(below: &'a FloorPlan, upper: &'a FloorPlan) -> impl Iterator<Item = Edge> + 'a {
    upper
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Wall)
        .flat_map(move |cell| {
            ADJACENT.into_iter().filter_map(move |(dx, dy)| {
                let wall = cell.point;
                let roof = Point::new(wall.x + dx, wall.y + dy);
                let inside = Point::new(wall.x - dx, wall.y - dy);
                (upper.cell(roof).is_none()
                    && clear(upper, inside, &[])
                    && below
                        .cell(roof)
                        .is_some_and(|kind| kind != FloorCellKind::Opening))
                .then_some(Edge { inside, wall, roof })
            })
        })
}

fn floor_summary(floor: &FloorPlan) -> Value {
    let openings = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Opening)
        .count();
    let bounds = floor.cells.first().map(|first| {
        floor
            .cells
            .iter()
            .map(|cell| cell.point)
            .fold([first.point; 2], |[min, max], p| {
                [
                    Point::new(min.x.min(p.x), min.y.min(p.y)),
                    Point::new(max.x.max(p.x), max.y.max(p.y)),
                ]
            })
    });
    json!({"level": floor.level, "footprintTiles": floor.cells.len(),
        "supportTiles": floor.cells.len() - openings, "openingTiles": openings, "boundsInclusive": bounds})
}

fn verify_chunks(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    chunks: &BTreeSet<ChunkCoord>,
) -> bool {
    chunks.iter().all(|&coord| {
        let chunk = world.chunk(coord);
        world
            .buildings_in_chunk(coord)
            .iter()
            .any(|candidate| candidate == plan)
            && plan
                .tiles
                .iter()
                .filter(|p| p.chunk() == coord)
                .all(|&point| chunk.tile(point) == Some(world.tile(point)))
    })
}

fn context(world: &RegionalWorld, plan: &BuildingPlan, tower: bool) -> Value {
    let radius = if tower { 54 } else { 44 };
    let min = Point::new(plan.door.x - radius, plan.door.y - radius).chunk();
    let max = Point::new(plan.door.x + radius, plan.door.y + radius).chunk();
    let mut seen = BTreeSet::new();
    let mut apartments = 0;
    let mut towers = 0;
    let mut tallest = 0;
    let mut nearby_lower = None;
    let mut nearest = None;
    for neighbor in (min.y..=max.y)
        .flat_map(|y| (min.x..=max.x).map(move |x| ChunkCoord::new(x, y)))
        .flat_map(|coord| world.buildings_in_chunk(coord))
    {
        let distance = manhattan(plan.door, neighbor.door);
        if distance == 0
            || distance > radius as u32
            || !seen.insert(neighbor.id)
            || neighbor.kind != BuildingKind::Apartment
        {
            continue;
        }
        apartments += 1;
        let storeys = neighbor.storeys;
        towers += usize::from(usize::from(storeys) >= TOWER_MIN_STOREYS);
        tallest = tallest.max(storeys);
        if storeys < plan.storeys
            && nearby_lower
                .as_ref()
                .is_none_or(|(rank, _)| (distance, neighbor.id) < *rank)
        {
            nearby_lower = Some((
                (distance, neighbor.id),
                json!({
                    "building": neighbor.id, "doorDistanceManhattanMetres": distance, "storeys": storeys,
                }),
            ));
        }
        if let Some((below, top)) = neighbor.resolved_storeys.as_deref().and_then(reduction)
            && nearest
                .as_ref()
                .is_none_or(|(rank, _)| (distance, neighbor.id) < *rank)
        {
            nearest = Some((
                (distance, neighbor.id),
                json!({"building": neighbor.id, "doorDistanceManhattanMetres": distance,
                "changedStorey": top.level, "removedFootprintTiles": below.cells.len() - top.cells.len()}),
            ));
        }
    }
    let mut report = json!({"radiusManhattanMetres": radius, "otherApartments": apartments,
        "nearestApartmentWithSetback": nearest.map(|(_, neighbor)| neighbor)});
    if tower {
        report["otherTowers"] = json!(towers);
        report["tallestOtherApartmentStoreys"] = json!(tallest);
        report["nearestLowerApartment"] = json!(nearby_lower.map(|(_, neighbor)| neighbor));
    }
    report
}

pub(super) fn script(visit: &Visit, proof: &SetbackVisit, scene: HousingScene) -> VecDeque<Stage> {
    use Stage::{
        CheckPrivacy, CheckSetbackEdge, Frame, Open, SaveReload, SetbackFlight, Shot, TowerSkyline,
    };
    let tower = matches!(scene, HousingScene::Tower);
    let captures: &[&str] = if tower {
        &TOWER_CAPTURES[1..]
    } else {
        &CAPTURES
    };
    let entry = at_ground(visit.entry);
    let mut stages = VecDeque::new();
    if tower {
        let height = storey_elevation(BuildingKind::Apartment, visit.unit.level + 1);
        stages.extend([TowerSkyline { height }, Shot(TOWER_CAPTURES[0])]);
    }
    stages.extend([
        Frame {
            zoom: if tower { 1.15 } else { 1.65 },
            street: true,
            status: if tower {
                "The wide base meets the sidewalk at the tower's residential entrance."
            } else {
                "A recessed top floor leaves a lower roof exposed along the apartment facade."
            },
        },
        Shot(captures[0]),
        walk(entry, true),
        Open(entry),
    ]);
    for (index, &flight) in proof.flights.iter().enumerate() {
        stages.extend([walk(flight.lower, false), SetbackFlight(flight, true)]);
        if index == 0 {
            stages.extend([
                Frame {
                    zoom: 1.12,
                    street: false,
                    status: "The lower apartment floor surrounds the shared stair and landing.",
                },
                Shot(captures[1]),
            ]);
        }
    }
    let at_top = |point| StoreyPosition {
        point,
        level: visit.unit.level,
    };
    stages.extend([
        Frame {
            zoom: 1.12,
            street: false,
            status: if tower {
                "The top landing opens onto the tower's narrower floor."
            } else {
                "The upper landing opens onto the smaller apartment floor."
            },
        },
        Shot(captures[2]),
        walk(visit.unit, true),
        CheckPrivacy,
        Open(visit.unit),
        walk(at_top(proof.edge.inside), false),
        CheckSetbackEdge,
        walk(at_top(visit.furnished_room), false),
        SaveReload,
        Frame {
            zoom: 1.00,
            street: false,
            status: if tower {
                "Reloaded the furnished dwelling at the top of the tower."
            } else {
                "Reloaded the furnished dwelling on the recessed floor."
            },
        },
        Shot(captures[3]),
    ]);
    for &flight in proof.flights.iter().rev() {
        stages.extend([walk(flight.upper, false), SetbackFlight(flight, false)]);
    }
    stages.extend([
        walk(at_ground(visit.exit), false),
        Frame {
            zoom: 1.65,
            street: true,
            status: "Returned to the same sidewalk after descending every stair flight.",
        },
        Shot(captures[4]),
    ]);
    stages
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{RoomKind, storeys::FloorCell};

    #[test]
    fn only_missing_upper_footprint_exposes_the_supported_roof() {
        let at = |x| Point::new(x, -1);
        let cell = |x, kind| FloorCell { point: at(x), kind };
        let floor = |level, cells| FloorPlan {
            edges: Vec::new(),
            level,
            cells,
            props: Vec::new(),
        };
        let room = FloorCellKind::Room(RoomKind::Living);
        let mut building = BuildingStoreys {
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            upper_home: Default::default(),
            lodging: Default::default(),
            seating: Default::default(),
            id: at(0),
            floors: vec![
                floor(0, Vec::new()),
                floor(1, vec![cell(-1, room), cell(0, room), cell(1, room)]),
                floor(2, vec![cell(-1, room), cell(0, FloorCellKind::Wall)]),
            ],
            stairs: Vec::new(),
        };
        let (below, top) = reduction(&building).unwrap();
        assert_eq!(
            edges(below, top).collect::<Vec<_>>(),
            vec![Edge {
                inside: at(-1),
                wall: at(0),
                roof: at(1),
            }]
        );
        building.floors[2]
            .cells
            .push(cell(1, FloorCellKind::Opening));
        assert!(reduction(&building).is_none());
    }

    #[test]
    fn tower_tier_support_can_start_below_matching_highest_floors() {
        let at = |x| Point::new(x, -1);
        let building = BuildingStoreys {
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            upper_home: Default::default(),
            lodging: Default::default(),
            seating: Default::default(),
            id: at(0),
            floors: (0..=7)
                .map(|level| FloorPlan {
                    edges: Vec::new(),
                    level,
                    cells: (-2..=if level < 3 { 2 } else { 0 })
                        .map(|x| FloorCell {
                            point: at(x),
                            kind: FloorCellKind::Room(RoomKind::Living),
                        })
                        .collect(),
                    props: Vec::new(),
                })
                .collect(),
            stairs: Vec::new(),
        };
        assert!(reduction(&building).is_none());
        let (roof, top) = tower_reduction(&building).unwrap();
        assert_eq!((roof.level, top.level), (2, 7));
        assert_eq!(
            tiers(&building),
            vec![
                json!({"firstStorey": 0, "lastStorey": 2, "footprintTiles": 5}),
                json!({"firstStorey": 3, "lastStorey": 7, "footprintTiles": 3}),
            ]
        );
    }
}
