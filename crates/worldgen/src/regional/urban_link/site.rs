//! Two occupied blocks between four perimeter streets and a cross street.

use std::collections::BTreeSet;

use super::{UrbanApproachCurve, UrbanCrossing, density::DenseFrontage};
use crate::{
    BuildingKind, Point,
    district::BuildingLot,
    region::SettlementKind,
    sample,
    storeys::{FloorCellKind, StoreyPosition},
};

use super::super::{
    EstateBuilding, EstateBuildingKind, TractParcel, TractParcelKind, TractTile,
    fringe::compact::CompactHouse, tract::site::within,
};

pub(super) const HALF: i32 = 3;
const WALK_EDGE: i32 = 5;
const ADDRESS: u64 = 0x2b9c_24f6_7b87_114a;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanBlock {
    pub index: usize,
    pub min: Point,
    /// Exclusive upper corner, inside the surrounding sidewalks.
    pub max: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UrbanBlockCoverage {
    pub min: Point,
    /// Exclusive maximum of the entire road-edge face, including sidewalks.
    pub max: Point,
    pub face_m2: usize,
    pub footprint_m2: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanDwellingRelocation {
    pub building: Point,
    pub entrance: StoreyPosition,
    pub donor: Point,
    pub(super) lot: BuildingLot,
}

impl UrbanDwellingRelocation {
    pub(super) fn new(building: Point, entrance: StoreyPosition, lot: BuildingLot) -> Self {
        Self {
            building,
            entrance,
            donor: lot.door,
            lot,
        }
    }

    pub fn donor_tiles(self) -> impl Iterator<Item = Point> {
        self.lot.footprint_tiles()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Grid {
    pub origin: Point,
    pub forward: [i32; 2],
    pub half_width: i32,
    pub block_depth: i32,
    pub front: i32,
    pub shoulders: [[i32; 7]; 2],
}

impl Grid {
    pub(super) fn at(self, x: i32, y: i32) -> Point {
        oriented(self.origin, self.forward, x, y)
    }

    pub(super) fn local(self, point: Point) -> (i32, i32) {
        let x = point.x - self.origin.x;
        let y = point.y - self.origin.y;
        let [dx, dy] = self.forward;
        (dy * x - dx * y, dx * x + dy * y)
    }

    fn tap(self, index: usize) -> i32 {
        [-self.half_width, self.half_width][index]
    }

    pub(super) fn rect(self, x: i32, y: i32, end_x: i32, end_y: i32) -> (Point, Point) {
        let a = self.at(x, y);
        let b = self.at(end_x, end_y);
        (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }

    pub(super) fn bounds(self) -> (Point, Point) {
        let bottom = self.shoulders.into_iter().flatten().min().unwrap_or(0) + 1;
        self.rect(
            -self.half_width - WALK_EDGE,
            bottom,
            self.half_width + WALK_EDGE,
            self.back() + WALK_EDGE,
        )
    }

    fn trunk(self, x: i32, y: i32) -> bool {
        for (i, tap) in [self.tap(0), self.tap(1)].into_iter().enumerate() {
            let dx = x - tap;
            if dx.abs() <= HALF
                && (self.shoulders[i][(dx + HALF) as usize] + 1..self.front).contains(&y)
            {
                return true;
            }
        }
        false
    }

    fn loop_area(self, x: i32, y: i32) -> bool {
        x.abs() <= self.half_width + WALK_EDGE
            && (self.front - WALK_EDGE..=self.back() + WALK_EDGE).contains(&y)
    }

    fn distance_to_street(self, x: i32, y: i32) -> i32 {
        let end = (self.front - y).max(y - self.back()).max(0);
        let side = (x.abs() - self.half_width).abs().max(end);
        let outside = (x.abs() - self.half_width).max(0);
        let across = [self.front, self.front + self.block_depth, self.back()]
            .into_iter()
            .map(|row| (row - y).abs())
            .min()
            .unwrap_or(0)
            .max(outside);
        side.min(across)
    }

    pub(super) fn back(self) -> i32 {
        self.front + self.block_depth * 2
    }

    pub(super) fn points(self) -> impl Iterator<Item = Point> {
        let (min, max) = self.bounds();
        (min.y..max.y).flat_map(move |y| {
            (min.x..max.x).filter_map(move |x| {
                let p = Point::new(x, y);
                let (x, y) = self.local(p);
                (self.loop_area(x, y) || self.trunk(x, y)).then_some(p)
            })
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanDistrict {
    pub id: Point,
    pub settlement: u32,
    pub tier: SettlementKind,
    pub road: [u32; 2],
    /// Two different last public road points. Each joins a different loop corner.
    pub accesses: [Point; 2],
    pub forward: [i32; 2],
    pub min: Point,
    pub max: Point,
    pub blocks: [UrbanBlock; 2],
    pub parcels: Vec<TractParcel>,
    /// Original field cells covered by this exact fit, including all owned surfaces.
    pub converted_crop_m2: usize,
    pub park: Option<crate::regional::NeighborhoodPark>,
    pub(super) pocket_green: Option<crate::regional::NeighborhoodPark>,
    pub(super) crossings: Vec<UrbanCrossing>,
    pub(super) civic_crossing: Option<super::CivicPedestrianCrossing>,
    pub(super) curves: Vec<UrbanApproachCurve>,
    pub(super) grid: Grid,
    pub(super) density: Option<DenseFrontage>,
    pub(super) infill_paths: BTreeSet<Point>,
    approaches: [Vec<Point>; 2],
}

impl UrbanDistrict {
    pub(super) fn compile(
        seed: u64,
        grid: Grid,
        road: [u32; 2],
        tier: SettlementKind,
        donors: Vec<BuildingLot>,
        approaches: [Vec<Point>; 2],
        converted_crop_m2: usize,
    ) -> Option<Self> {
        let (min, max) = grid.bounds();
        let accesses = [0, 1].map(|i| grid.at(grid.tap(i), grid.shoulders[i][HALF as usize]));
        let blocks = [0, 1].map(|index| {
            let row = grid.front + (index as i32) * grid.block_depth;
            let (min, max) = grid.rect(
                -grid.half_width + 6,
                row + 6,
                grid.half_width - 6,
                row + grid.block_depth - 6,
            );
            UrbanBlock { index, min, max }
        });
        let mut parcels = Vec::new();
        let [dx, dy] = grid.forward;
        let positions: &[i32] = if grid.block_depth > 38 {
            &[-20, 4, 28]
        } else {
            &[-9, 15]
        };
        debug_assert_eq!(donors.len(), 2 * positions.len());
        for (index, donor) in donors.into_iter().enumerate() {
            let near = index < positions.len();
            let side = if near { 1 } else { -1 };
            let base = if near { grid.front } else { grid.back() };
            let x = positions[index % positions.len()];
            let (min, max) = grid.rect(x - 10, base + side * 6, x + 10, base + side * 32);
            let forward = [side * dx, side * dy];
            let roll = sample(seed, ADDRESS, grid.origin.x, grid.origin.y + index as i32);
            let first = x + (roll % 5) as i32 - 2;
            let (id, position, family, plan) = [first, x].into_iter().find_map(|position| {
                let id = grid.at(position, base + side * 9);
                let compact = CompactHouse::new(seed, id, 25);
                let plan = compact.plan(id, forward);
                plan.tiles.iter().all(|&p| within(p, min, max)).then_some((
                    id,
                    position,
                    compact.family,
                    plan,
                ))
            })?;
            parcels.push(TractParcel {
                id,
                kind: TractParcelKind::Home,
                donor: Some(donor.door),
                approach: grid.at(position, base + side * 8),
                forward,
                min,
                max,
                compact: Some(family),
                plan: Some(plan),
                donor_lot: Some(donor),
                path: grid.rect(position - 1, base + side * 6, position + 1, base + side * 8),
            });
        }
        let left = -grid.half_width;
        let upper = grid.front + grid.block_depth / 2;
        let forward = [dy, -dx];
        let id = grid.at(left + 8, upper);
        let origin = oriented(id, forward, -7, 0);
        let mut service =
            EstateBuilding::new(EstateBuildingKind::Office, origin, forward, 14, 9, false).plan();
        service.kind = BuildingKind::Civic;
        let (plot_min, plot_max) = grid.rect(left + 6, upper - 8, left + 18, upper + 8);
        if !service.tiles.iter().all(|&p| within(p, plot_min, plot_max)) {
            return None;
        }
        parcels.push(TractParcel {
            id,
            kind: TractParcelKind::Service,
            donor: None,
            approach: grid.at(left + 7, upper),
            forward,
            min: plot_min,
            max: plot_max,
            compact: None,
            plan: Some(service),
            donor_lot: None,
            path: grid.rect(left + 6, upper - 1, left + 7, upper + 1),
        });
        let right = grid.half_width;
        let lower = grid.front + grid.block_depth * 3 / 2;
        let park_edge = positions.last().copied().unwrap_or(0) + 11;
        let (plot_min, plot_max) = grid.rect(park_edge, lower - 10, right - 6, lower + 9);
        let plaza = grid.at(park_edge + 1, lower);
        parcels.push(TractParcel {
            id: plaza,
            kind: TractParcelKind::Commons,
            donor: None,
            approach: plaza,
            forward: [-dy, dx],
            min: plot_min,
            max: plot_max,
            compact: None,
            plan: None,
            donor_lot: None,
            path: grid.rect(park_edge + 1, lower - 1, right - 6, lower + 1),
        });
        Some(Self {
            id: grid.at(0, grid.front),
            settlement: road[0],
            tier,
            road,
            accesses,
            forward: grid.forward,
            min,
            max,
            blocks,
            parcels,
            converted_crop_m2,
            grid,
            park: None,
            pocket_green: None,
            crossings: Vec::new(),
            civic_crossing: None,
            curves: Vec::new(),
            density: None,
            infill_paths: BTreeSet::new(),
            approaches,
        })
    }

    pub fn dense_block(&self) -> Option<usize> {
        self.density.as_ref().map(|density| density.block)
    }

    /// A deeper service parcel may reserve two unclaimed rear rows within its
    /// own block. Its street-facing boundary and approach stay at the same address.
    pub(in crate::regional) fn deeper_service_bounds(
        &self,
        parcel: &TractParcel,
        clear: impl Fn(Point) -> bool,
    ) -> Option<(Point, Point)> {
        if parcel.kind != TractParcelKind::Service {
            return None;
        }
        let [dx, dy] = parcel.forward;
        let min = Point::new(parcel.min.x + 2 * dx.min(0), parcel.min.y + 2 * dy.min(0));
        let max = Point::new(parcel.max.x + 2 * dx.max(0), parcel.max.y + 2 * dy.max(0));
        let corner = Point::new(max.x - 1, max.y - 1);
        if !self
            .blocks
            .iter()
            .any(|block| within(min, block.min, block.max) && within(corner, block.min, block.max))
            || self.parcels.iter().any(|other| {
                other.id != parcel.id && super::overlaps(min, max, other.min, other.max)
            })
        {
            return None;
        }
        for x in min.x..max.x {
            for y in min.y..max.y {
                let point = Point::new(x, y);
                if !within(point, parcel.min, parcel.max) && !clear(point) {
                    return None;
                }
            }
        }
        Some((min, max))
    }

    pub fn block_coverage(&self, index: usize) -> Option<UrbanBlockCoverage> {
        self.blocks.get(index)?;
        let grid = self.grid;
        let row = grid.front + index as i32 * grid.block_depth;
        let edge = grid.half_width - HALF - 1;
        let (min, max) = grid.rect(
            -edge,
            row + HALF + 1,
            edge,
            row + grid.block_depth - HALF - 1,
        );
        let face_m2 = ((max.x - min.x) * (max.y - min.y)) as usize;
        let footprint_m2 = self
            .parcels
            .iter()
            .filter(|parcel| within(parcel.id, min, max))
            .filter_map(TractParcel::plan_ref)
            .map(|plan| plan.tiles.len())
            .sum();
        Some(UrbanBlockCoverage {
            min,
            max,
            face_m2,
            footprint_m2,
        })
    }

    pub fn dwelling_relocations(&self) -> impl Iterator<Item = UrbanDwellingRelocation> + '_ {
        self.parcels
            .iter()
            .filter_map(|parcel| {
                let lot = parcel.donor_lot()?;
                let entrance = parcel.plan_ref()?.dwellings.first()?.entrance;
                Some(UrbanDwellingRelocation::new(parcel.id, entrance, lot))
            })
            .chain(self.density.iter().flat_map(DenseFrontage::relocations))
    }

    pub fn dense_walk(&self) -> impl Iterator<Item = Point> + '_ {
        self.density.iter().flat_map(DenseFrontage::walk)
    }

    pub fn road_approach(&self, index: usize) -> Option<&[Point]> {
        self.approaches.get(index).map(Vec::as_slice)
    }

    pub fn road_connection(&self, index: usize) -> Option<Vec<Point>> {
        if let Some(curve) = self.curves.iter().find(|curve| curve.tap == index) {
            return Some(curve.centerline().to_vec());
        }
        let shoulder = self.grid.shoulders.get(index)?[HALF as usize];
        let x = self.grid.tap(index);
        Some(
            (shoulder + 1..=self.grid.front)
                .map(|y| self.grid.at(x, y))
                .collect(),
        )
    }

    pub fn street_loop(&self) -> Vec<Point> {
        let grid = self.grid;
        let [left, right] = [-grid.half_width, grid.half_width];
        let [front, back] = [grid.front, grid.back()];
        (left..=right)
            .map(|x| grid.at(x, front))
            .chain((front + 1..=back).map(|y| grid.at(right, y)))
            .chain((left..right).rev().map(|x| grid.at(x, back)))
            .chain((front..back).rev().map(|y| grid.at(left, y)))
            .collect()
    }

    pub fn street_centerline(&self) -> Vec<Point> {
        let grid = self.grid;
        self.street_loop()
            .into_iter()
            .chain(
                (-grid.half_width..=grid.half_width)
                    .map(|x| grid.at(x, grid.front + grid.block_depth)),
            )
            .chain((0..2).filter_map(|i| self.road_connection(i)).flatten())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn tile(&self, point: Point) -> Option<TractTile> {
        use TractTile::*;
        if let Some(role) = self.parks().find_map(|park| park.tile(point)) {
            return Some(role);
        }
        if !within(point, self.min, self.max) {
            return None;
        }
        if self.approach_curve_at(point).is_some() {
            return Some(Street);
        }
        if self
            .curves
            .iter()
            .any(|curve| curve.retired_cells().binary_search(&point).is_ok())
        {
            return None;
        }
        let grid = self.grid;
        let (x, y) = grid.local(point);
        if grid.trunk(x, y) {
            return Some(Street);
        }
        if !grid.loop_area(x, y) {
            return None;
        }
        match grid.distance_to_street(x, y) {
            0..=HALF => return Some(Street),
            4..=WALK_EDGE => return Some(Sidewalk),
            _ => {}
        }
        if self
            .density
            .as_ref()
            .is_some_and(|density| density.walk_contains(point))
        {
            return Some(Path);
        }
        for parcel in &self.parcels {
            if !within(point, parcel.min, parcel.max) {
                continue;
            }
            if let Some(cell) = parcel.floor_cell(point) {
                return Some(match cell {
                    FloorCellKind::Wall => Wall,
                    FloorCellKind::Door => Door,
                    FloorCellKind::Room(room) => Room(room),
                    FloorCellKind::Opening => Room(crate::RoomKind::Circulation),
                });
            }
            if within(point, parcel.path.0, parcel.path.1) || self.infill_paths.contains(&point) {
                return Some(Path);
            }
            return Some(Lawn);
        }
        Some(Meadow)
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Point, TractTile)> + '_ {
        let new_ground = self
            .curves
            .iter()
            .flat_map(UrbanApproachCurve::asphalt_cells)
            .copied()
            .filter(|&p| {
                let (x, y) = self.grid.local(p);
                !self.grid.trunk(x, y) && !self.grid.loop_area(x, y)
            });
        self.grid
            .points()
            .chain(new_ground)
            .filter_map(|p| self.tile(p).map(|tile| (p, tile)))
    }

    pub(super) fn parcel_at(&self, point: Point) -> Option<&TractParcel> {
        self.parcels.iter().find(|parcel| {
            within(point, parcel.min, parcel.max) && parcel.floor_cell(point).is_some()
        })
    }
}

fn oriented(origin: Point, [dx, dy]: [i32; 2], x: i32, y: i32) -> Point {
    Point::new(origin.x + dy * x + dx * y, origin.y - dx * x + dy * y)
}
