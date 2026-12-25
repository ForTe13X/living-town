//! Reverse-in delivery bays fitted to the existing compound's pavement.
use rustc_hash::FxHashMap;
use std::{
    collections::{BTreeMap, VecDeque, btree_map::Entry},
    f64::consts::{FRAC_PI_2, TAU},
};

use serde::{Deserialize, Serialize};

use super::{
    CompoundGrocery, GROCERY_DELIVERY_REGION_GENERATOR_VERSION, RegionalWorld, TractCompound,
};
use crate::{BuildingKind, BuildingPlan, ChunkCoord, Point, Terrain, district::Ground};

mod court;
pub(super) use court::GroceryCourtAtlas;
pub use court::{GroceryCourtSurface, GroceryServiceCourt};

const HALF_VAN_WIDTH: f64 = 0.95;
const HALF_VAN_LENGTH: f64 = 2.25;
const CLEARANCE: f64 = 0.20;
const BETWEEN_SAMPLES: f64 = 0.10;
const REAR_AXLE: f64 = 1.286;
const LOAD_REACH: f64 = 2.82;
const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GroceryVanPose {
    pub point: Point,
    pub offset_mm: [i16; 2],
    /// Vehicle forward axis, clockwise from north in 1/65536 turns.
    pub heading: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GroceryDeliveryKind {
    ServiceLane,
    SideReceiving,
    ServiceCourt,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CompoundGroceryDelivery {
    pub kind: GroceryDeliveryKind,
    /// Reverse from the road to the bay, then drive forward along the certified same sweep.
    pub route: Vec<GroceryVanPose>,
    pub bay_index: usize,
    /// Tiles touched by the stationary van and its clearance margin.
    pub bay_cells: Vec<Point>,
    pub unload_stand: Point,
    /// The rear cargo contact, apron, original rear door, and indoor receiving stand.
    pub unload_route: Vec<Point>,
    /// Public sidewalk cells touched by this service court's signed sweeps.
    pub crossing: Vec<Point>,
}

impl CompoundGroceryDelivery {
    /// Does the next signed vehicle segment use the player's crossing cell?
    pub fn vehicle_yield_at(&self, index: usize, player: Point) -> bool {
        self.crossing.binary_search(&player).is_ok()
            && self
                .route
                .get(index..=index.saturating_add(1))
                .is_some_and(|edge| {
                    segment_poses(edge[0], edge[1])
                        .any(|pose| pose.intersects(player, CLEARANCE + BETWEEN_SAMPLES, 0.5))
                })
    }

    /// Does the moving hull on the next signed segment overlap the player's body?
    pub fn vehicle_sweep_at(&self, index: usize, player: Point) -> bool {
        self.kind == GroceryDeliveryKind::ServiceCourt
            && self
                .route
                .get(index..=index.saturating_add(1))
                .is_some_and(|edge| {
                    segment_poses(edge[0], edge[1])
                        .any(|pose| pose.intersects(player, BETWEEN_SAMPLES, 0.30))
                })
    }

    /// Does the vehicle at this signed pose occupy the player's contact?
    pub fn vehicle_hull_at(&self, index: usize, player: Point) -> bool {
        self.kind == GroceryDeliveryKind::ServiceCourt
            && self
                .route
                .get(index)
                .is_some_and(|pose| pose.decode().intersects(player, 0., 0.30))
    }
}

impl RegionalWorld {
    pub fn compound_grocery_delivery(
        &self,
        plan: &BuildingPlan,
        grocery: &CompoundGrocery,
    ) -> Option<CompoundGroceryDelivery> {
        if self.version() < GROCERY_DELIVERY_REGION_GENERATOR_VERSION
            || plan.kind != BuildingKind::Shop
        {
            return None;
        }
        let compound = self.compound_for_building(plan.id)?;
        if compound.produce.entrance != plan.id || compound.produce.receiving != grocery.rear_door {
            return None;
        }
        let porch = *grocery.receiving_route.first()?;
        if compound.receiving_apron.binary_search(&porch).is_err()
            || grocery.receiving_route.get(1) != Some(&grocery.rear_door)
            || grocery.receiving_route.last() != Some(&grocery.receiving.stand)
        {
            return None;
        }
        if let Some(court) = self.grocery_service_court(plan.id) {
            return Some(court.delivery.clone());
        }
        let datum = self.atlas().sample(porch)?.elevation_m;
        let [fx, fy] = compound.forward;
        let front = front_access(self, compound, [-fx, -fy]);
        let side = side_access(compound, grocery.rear_door);
        [side, front]
            .into_iter()
            .flatten()
            .find_map(|access| fit_access(self, compound, grocery, datum, access))
    }
}

#[derive(Clone, Copy)]
struct Access {
    kind: GroceryDeliveryKind,
    road: Point,
    mouth: Point,
    outward: [i32; 2],
}

impl Access {
    fn across(self) -> [i32; 2] {
        let [x, y] = self.outward;
        [-y, x]
    }

    fn along(self, point: Point) -> i32 {
        project(self.road, point, self.outward)
    }

    fn crossing(self, point: Point) -> bool {
        project(self.road, point, self.across()).abs() <= 1
            && (self.along(self.mouth)..0).contains(&self.along(point))
    }

    fn pose(self, along: f64, across: f64, turn: f64) -> Pose {
        let [x, y] = self.outward.map(f64::from);
        let [sx, sy] = self.across().map(f64::from);
        Pose {
            x: f64::from(self.road.x) + along * x + across * sx,
            y: f64::from(self.road.y) + along * y + across * sy,
            heading: x.atan2(-y) + turn,
        }
    }
}

fn front_access(
    world: &RegionalWorld,
    compound: &TractCompound,
    outward: [i32; 2],
) -> Option<Access> {
    let first = *compound
        .service_lane
        .iter()
        .max_by_key(|&&p| project(compound.produce.entrance, p, outward))?;
    let [x, y] = outward;
    let lateral = [-y, x];
    let mut front: Vec<_> = compound
        .service_lane
        .iter()
        .copied()
        .filter(|&p| project(first, p, outward) == 0)
        .collect();
    front.sort_unstable_by_key(|&p| project(first, p, lateral));
    let [left, mouth, right] = front.as_slice() else {
        return None;
    };
    if project(*left, *right, lateral) != 2 {
        return None;
    }
    let road = (1..=8)
        .map(|n| step(*mouth, outward, n))
        .find(|&p| world.tile(p).terrain == Terrain::Road)?;
    Some(Access {
        kind: GroceryDeliveryKind::ServiceLane,
        road,
        mouth: *mouth,
        outward,
    })
}

fn side_access(compound: &TractCompound, rear_door: Point) -> Option<Access> {
    let side = compound
        .side_receiving
        .as_ref()
        .filter(|side| side.receiving_door == rear_door)?;
    let outward = [
        (side.street.x - side.apron.x).signum(),
        (side.street.y - side.apron.y).signum(),
    ];
    if !SIDES.contains(&outward) {
        return None;
    }
    Some(Access {
        kind: GroceryDeliveryKind::SideReceiving,
        road: side.street,
        mouth: side.apron,
        outward,
    })
}

struct Grade<'a> {
    world: &'a RegionalWorld,
    compound: &'a TractCompound,
    access: Access,
    datum: u16,
    available: FxHashMap<Point, bool>,
    parking: FxHashMap<ChunkCoord, Vec<super::ParkingBay>>,
}

impl Grade<'_> {
    fn private(&self, p: Point) -> bool {
        let c = self.compound;
        [&c.receiving_apron, &c.service_lane, &c.parking_pavement]
            .iter()
            .any(|area| area.binary_search(&p).is_ok())
    }

    fn public_sidewalk(&self, point: Point) -> bool {
        self.world.atlas().sample(point).is_some_and(|land| {
            land.settlement.is_some_and(|town| {
                let district = self.world.district(town);
                district.ground(district.block_at(point), point) == Ground::Sidewalk
            })
        })
    }

    fn marked_parking(&mut self, point: Point) -> bool {
        let min = Point::new(point.x - 2, point.y - 2).chunk();
        let max = Point::new(point.x + 2, point.y + 2).chunk();
        (min.x..=max.x).any(|x| {
            (min.y..=max.y).any(|y| {
                let coord = ChunkCoord::new(x, y);
                self.parking
                    .entry(coord)
                    .or_insert_with(|| self.world.parking_bays_in_chunk(coord))
                    .iter()
                    .any(|bay| {
                        let [x, y] = bay.forward;
                        project(bay.center, point, [x, y]).abs() <= 2
                            && project(bay.center, point, [y, -x]).abs() <= 1
                    })
            })
        })
    }

    fn available(&mut self, p: Point) -> bool {
        if let Some(&clear) = self.available.get(&p) {
            return clear;
        }
        let tile = self.world.tile(p);
        let side = self.compound.side_receiving.as_ref();
        let crossover = self.access.crossing(p)
            && (self.access.kind == GroceryDeliveryKind::ServiceLane
                || side.is_some_and(|s| {
                    s.paved(p) || project(s.sidewalk, p, self.access.outward) == 0
                }));
        let widened_sidewalk = self.access.kind == GroceryDeliveryKind::ServiceCourt
            && side.is_some_and(|side| {
                self.access.along(p) == self.access.along(side.sidewalk) + 1
                    && project(self.access.road, p, self.access.across()).abs() <= 2
                    && self.world.urban_crossing_at(p).is_none()
                    && self.world.urban_verge_plant_at(p).is_none()
                    && !self.world.parking_pavement_at(p)
                    && self.public_sidewalk(p)
            });
        let clear = (tile.terrain == Terrain::Road
            || tile.terrain == Terrain::Pavement
                && (self.private(p) || crossover || widened_sidewalk))
            && tile.feature.is_none()
            && self.compound.public_approach.binary_search(&p).is_err()
            && self.compound.parking_bays.iter().all(|&center| {
                let f = self.compound.forward;
                project(center, p, f).abs() > 2 || project(center, p, [f[1], -f[0]]).abs() > 1
            })
            && self.world.building_id_at(p).is_none()
            && !self.world.ground_detail_blocks_at(p)
            && self
                .world
                .atlas()
                .sample(p)
                .is_some_and(|cell| !cell.water && cell.elevation_m.abs_diff(self.datum) <= 1)
            && (self.access.kind != GroceryDeliveryKind::ServiceCourt
                || (self.compound.covered_landing.binary_search(&p).is_err()
                    && !self.marked_parking(p)));
        self.available.insert(p, clear);
        clear
    }

    fn walk(&mut self, start: Point, end: Point, bay: Pose) -> Option<Vec<Point>> {
        let walkable = |grade: &mut Self, point| {
            grade.private(point) && grade.available(point) && !bay.intersects(point, 0.34, 0.)
        };
        if !walkable(self, start) || !walkable(self, end) {
            return None;
        }
        let mut parents = BTreeMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            if p == end {
                let mut road = vec![end];
                let mut p = end;
                while p != start {
                    p = parents[&p];
                    road.push(p);
                }
                road.reverse();
                return Some(road);
            }
            for side in SIDES {
                let next = step(p, side, 1);
                if let Entry::Vacant(parent) = parents.entry(next)
                    && walkable(self, next)
                {
                    parent.insert(p);
                    queue.push_back(next);
                }
            }
        }
        None
    }
}

fn fit_access(
    world: &RegionalWorld,
    compound: &TractCompound,
    grocery: &CompoundGrocery,
    datum: u16,
    access: Access,
) -> Option<CompoundGroceryDelivery> {
    let court = match access.kind {
        GroceryDeliveryKind::ServiceLane => &compound.parking_pavement,
        GroceryDeliveryKind::SideReceiving | GroceryDeliveryKind::ServiceCourt => {
            &compound.receiving_apron
        }
    };
    let mut positions: Vec<_> = court
        .iter()
        .copied()
        .filter(|&p| project(access.road, p, access.across()) == 0)
        .collect();
    positions.sort_unstable_by_key(|&p| match access.kind {
        GroceryDeliveryKind::ServiceLane => (access.along(p), 0),
        GroceryDeliveryKind::SideReceiving | GroceryDeliveryKind::ServiceCourt => {
            (distance(p, grocery.rear_door) as i32, access.along(p))
        }
    });
    let mut grade = Grade {
        world,
        compound,
        access,
        datum,
        available: FxHashMap::default(),
        parking: FxHashMap::default(),
    };
    for unload_stand in positions {
        let at = f64::from(access.along(unload_stand)) + LOAD_REACH;
        let bay = access.pose(at, 0., 0.);
        let bay_cells = bay.tiles(CLEARANCE);
        if bay_cells.iter().any(|p| {
            court.binary_search(p).is_err()
                || compound.service_lane.binary_search(p).is_ok()
                || !grade.available(*p)
        }) {
            continue;
        }
        let Some(mut unload_route) = grade.walk(unload_stand, grocery.receiving_route[0], bay)
        else {
            continue;
        };
        let Some(outbound) = pullout(&mut grade, at) else {
            continue;
        };
        unload_route.extend(grocery.receiving_route.iter().skip(1).copied());
        let bay_index = outbound.len() - 1;
        let route = outbound
            .iter()
            .rev()
            .chain(outbound.iter().skip(1))
            .copied()
            .collect();
        return Some(CompoundGroceryDelivery {
            kind: access.kind,
            route,
            bay_index,
            bay_cells,
            unload_stand,
            unload_route,
            crossing: Vec::new(),
        });
    }
    None
}

fn pullout(grade: &mut Grade<'_>, bay: f64) -> Option<Vec<GroceryVanPose>> {
    let access = grade.access;
    // Turn around the rear axle. The 2.61 m wheelbase takes a 32-degree steering angle
    // at the tightest radius. Search the actual road lip before crossing into traffic.
    const STARTS: [f64; 10] = [0.75, 0.5, 1., 0.25, 1.25, 0., 1.5, -0.25, 1.75, 2.];
    let recessed = (access.kind == GroceryDeliveryKind::ServiceCourt).then_some(-3.);
    for start in STARTS.into_iter().chain(recessed) {
        for radius in [4.2_f64, 4.5, 4.8] {
            for side in [1., -1.] {
                let mut points = Vec::new();
                sample(&mut points, start - bay, |t| {
                    access.pose(bay + (start - bay) * t, 0., 0.)
                });
                sample(&mut points, (radius + REAR_AXLE) * FRAC_PI_2, |t| {
                    let angle = t * FRAC_PI_2;
                    access.pose(
                        start + radius * angle.sin() + REAR_AXLE * (angle.cos() - 1.),
                        side * (radius * (1. - angle.cos()) + REAR_AXLE * angle.sin()),
                        side * angle,
                    )
                });
                sample(&mut points, 3., |t| {
                    access.pose(
                        start + radius - REAR_AXLE,
                        side * (radius + REAR_AXLE + 3. * t),
                        side * FRAC_PI_2,
                    )
                });
                let road = points.last()?.decode().tiles(CLEARANCE);
                if road
                    .iter()
                    .all(|&p| grade.world.tile(p).terrain == Terrain::Road)
                    && clear_sweep(grade, &points)
                {
                    return Some(points);
                }
            }
        }
    }
    None
}

fn sample(points: &mut Vec<GroceryVanPose>, length: f64, ray: impl Fn(f64) -> Pose) {
    let steps = length.ceil() as u32;
    let first = u32::from(!points.is_empty());
    points.extend((first..=steps).map(|n| ray(f64::from(n) / f64::from(steps)).encode()));
}

fn clear_sweep(grade: &mut Grade<'_>, points: &[GroceryVanPose]) -> bool {
    points
        .windows(2)
        .flat_map(|edge| segment_poses(edge[0], edge[1]))
        .flat_map(|pose| pose.tiles(CLEARANCE + BETWEEN_SAMPLES))
        .all(|p| grade.available(p))
}

fn segment_poses(a: GroceryVanPose, b: GroceryVanPose) -> impl Iterator<Item = Pose> {
    let a = a.decode();
    let b = b.decode();
    let turn = ((b.heading - a.heading) + TAU * 1.5).rem_euclid(TAU) - TAU * 0.5;
    (0..=8).map(move |n| {
        let t = f64::from(n) / 8.;
        Pose {
            x: a.x + (b.x - a.x) * t,
            y: a.y + (b.y - a.y) * t,
            heading: a.heading + turn * t,
        }
    })
}

#[derive(Clone, Copy)]
struct Pose {
    x: f64,
    y: f64,
    heading: f64,
}

impl GroceryVanPose {
    fn decode(self) -> Pose {
        Pose {
            x: f64::from(self.point.x) + f64::from(self.offset_mm[0]) / 1000.,
            y: f64::from(self.point.y) + f64::from(self.offset_mm[1]) / 1000.,
            heading: f64::from(self.heading) * TAU / 65_536.,
        }
    }
}

impl Pose {
    fn encode(self) -> GroceryVanPose {
        let point = Point::new(self.x.round() as i32, self.y.round() as i32);
        GroceryVanPose {
            point,
            offset_mm: [
                ((self.x - f64::from(point.x)) * 1000.).round() as i16,
                ((self.y - f64::from(point.y)) * 1000.).round() as i16,
            ],
            heading: (self.heading.rem_euclid(TAU) * 65_536. / TAU).round() as u32 as u16,
        }
    }

    fn intersects(self, p: Point, margin: f64, cell_half: f64) -> bool {
        let (s, c) = self.heading.sin_cos();
        let [x, y] = [f64::from(p.x) - self.x, f64::from(p.y) - self.y];
        let (width, length) = (HALF_VAN_WIDTH + margin, HALF_VAN_LENGTH + margin);
        let support = cell_half * (s.abs() + c.abs());
        x.abs() < cell_half + length * s.abs() + width * c.abs()
            && y.abs() < cell_half + length * c.abs() + width * s.abs()
            && (x * s - y * c).abs() < length + support
            && (x * c + y * s).abs() < width + support
    }

    fn tiles(self, margin: f64) -> Vec<Point> {
        let mut points = Vec::new();
        for x in self.x.round() as i32 - 3..=self.x.round() as i32 + 3 {
            for y in self.y.round() as i32 - 3..=self.y.round() as i32 + 3 {
                let p = Point::new(x, y);
                if self.intersects(p, margin, 0.5) {
                    points.push(p);
                }
            }
        }
        points
    }
}

fn step(p: Point, [dx, dy]: [i32; 2], n: i32) -> Point {
    Point::new(p.x + dx * n, p.y + dy * n)
}

fn project(from: Point, into: Point, [dx, dy]: [i32; 2]) -> i32 {
    (into.x - from.x) * dx + (into.y - from.y) * dy
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
