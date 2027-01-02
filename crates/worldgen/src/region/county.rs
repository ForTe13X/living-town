//! Low-order rural roads on a warped survey grid.
//!
//! Collector spines cross every fifth grid line. Each remaining intersection
//! chooses a north or west feeder, so every node reaches a spine. Optional
//! cross-links increase circulation on flatter and drier ground.

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::{CHUNK_SIZE, ChunkCoord, Point, landscape::noise, sample};

use super::{
    LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, RoadClass,
    Water, countryside, elevation, in_corridor,
};

const PITCH: i32 = 1_500;
const COLUMNS: i32 = REGION_WIDTH / PITCH;
const ROWS: i32 = REGION_HEIGHT / PITCH;
const SPINE_INTERVAL: i32 = 5;
const MAX_WARP: i32 = 210;
const ROAD_HALF_WIDTH: i32 = RoadClass::Local.half_width_metres();
const ROAD_BIN_METRES: i32 = 2_048;
const WARP_X: u64 = 0x0363_409f_e1ab_f621;
const WARP_Y: u64 = 0x57a3_f99d_49e7_9612;
const BRANCH: u64 = 0xc064_2d9a_59d7_27e4;
const CONNECTION: u64 = 0x7dc8_b3e6_08ca_fa9c;

pub(super) struct CountySegmentIndex {
    pub(super) segments: Vec<CountyRoadSegment>,
    pub(super) road_bins: FxHashMap<Point, Vec<u32>>,
}

impl CountySegmentIndex {
    pub(super) fn build(atlas: &RegionAtlas) -> Self {
        let rows: Vec<Vec<CountyRoadSegment>> = (0..ROWS)
            .into_par_iter()
            .map(|row| {
                let mut row_segments = Vec::with_capacity(COLUMNS as usize * 2);
                for column in 0..COLUMNS {
                    for axis in [Axis::Horizontal, Axis::Vertical] {
                        if let Some(segment) = (Edge { column, row, axis }).retained_segment(atlas)
                        {
                            row_segments.push(segment);
                        }
                    }
                }
                row_segments
            })
            .collect();
        let total: usize = rows.iter().map(Vec::len).sum();
        let mut segments = Vec::with_capacity(total);
        for row_segments in rows {
            segments.extend(row_segments);
        }
        Self::from_segments(segments)
    }

    pub(super) fn from_segments(segments: Vec<CountyRoadSegment>) -> Self {
        let mut road_bins: FxHashMap<Point, Vec<u32>> = FxHashMap::default();
        for (index, &segment) in segments.iter().enumerate() {
            let idx = index as u32;
            let lo = road_bin(Point::new(
                segment.from.x.min(segment.to.x) - ROAD_HALF_WIDTH,
                segment.from.y.min(segment.to.y) - ROAD_HALF_WIDTH,
            ));
            let hi = road_bin(Point::new(
                segment.from.x.max(segment.to.x) + ROAD_HALF_WIDTH,
                segment.from.y.max(segment.to.y) + ROAD_HALF_WIDTH,
            ));
            for by in lo.y..=hi.y {
                for bx in lo.x..=hi.x {
                    road_bins.entry(Point::new(bx, by)).or_default().push(idx);
                }
            }
        }
        Self {
            segments,
            road_bins,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CountyRoadSegment {
    pub from: Point,
    pub to: Point,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CountyRoadSummary {
    pub segments: usize,
    /// Sum of vector segment lengths, rounded down to a metre per segment.
    pub centerline_metres: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    column: i32,
    row: i32,
    axis: Axis,
}

impl Edge {
    fn inside(self) -> bool {
        let (to_column, to_row) = self.to();
        self.column >= 0 && self.row >= 0 && to_column < COLUMNS && to_row < ROWS
    }

    fn to(self) -> (i32, i32) {
        match self.axis {
            Axis::Horizontal => (self.column + 1, self.row),
            Axis::Vertical => (self.column, self.row + 1),
        }
    }

    fn segment(self, seed: u64) -> CountyRoadSegment {
        let (to_column, to_row) = self.to();
        CountyRoadSegment {
            from: intersection(seed, self.column, self.row),
            to: intersection(seed, to_column, to_row),
        }
    }

    fn retained_segment(self, atlas: &RegionAtlas) -> Option<CountyRoadSegment> {
        if !self.inside() {
            return None;
        }
        let segment = self.segment(atlas.seed);
        self.retained(atlas, segment).then_some(segment)
    }

    fn retained(self, atlas: &RegionAtlas, segment: CountyRoadSegment) -> bool {
        let is_spine = match self.axis {
            Axis::Horizontal => self.row % SPINE_INTERVAL == 0,
            Axis::Vertical => self.column % SPINE_INTERVAL == 0,
        };
        if is_spine {
            return true;
        }

        let (to_column, to_row) = self.to();
        if to_column % SPINE_INTERVAL != 0
            && to_row % SPINE_INTERVAL != 0
            && self.axis == feeder(atlas, to_column, to_row, segment.to)
        {
            return true;
        }

        let axis = match self.axis {
            Axis::Horizontal => CONNECTION,
            Axis::Vertical => CONNECTION.rotate_left(13),
        };
        let roll = sample(atlas.seed, axis, self.column, self.row) % 100;
        let midpoint = midpoint(segment.from, segment.to);
        let water = atlas.water_at(midpoint, atlas.bin(midpoint));
        let height = elevation(atlas.seed, midpoint, water != Water::Dry);
        let percent = match countryside(atlas.seed, midpoint, height, water) {
            LandUse::Cropland => 88,
            LandUse::Pasture => 64,
            LandUse::Woodland => 38,
            LandUse::Wetland => 22,
            _ => unreachable!("countryside uses rural land classes"),
        };
        roll < if water == Water::Channel { 15 } else { percent }
    }
}

pub(super) fn covers(atlas: &RegionAtlas, point: Point) -> bool {
    // A warped grid line stays within its own strip. Almost half the
    // map can skip even the bin lookup.
    let outside = |p: i32| (p.rem_euclid(PITCH) - PITCH / 2).abs() > MAX_WARP + ROAD_HALF_WIDTH;
    if outside(point.x - REGION_MIN_X) && outside(point.y - REGION_MIN_Y) {
        return false;
    }
    // The atlas retains these edges once, including the choice of
    // feeders and cross-links. Bins already include the road shoulder.
    segments_in_road_bin(atlas, road_bin(point))
        .any(|s| in_corridor(point, s.from, s.to, ROAD_HALF_WIDTH))
}

fn road_bin(p: Point) -> Point {
    Point::new(
        p.x.div_euclid(ROAD_BIN_METRES),
        p.y.div_euclid(ROAD_BIN_METRES),
    )
}

pub(super) fn segments(atlas: &RegionAtlas) -> impl Iterator<Item = CountyRoadSegment> + '_ {
    atlas.county_index.segments.iter().copied()
}

pub(super) fn segments_in_road_bin(
    atlas: &RegionAtlas,
    bin: Point,
) -> impl Iterator<Item = CountyRoadSegment> + '_ {
    atlas
        .county_index
        .road_bins
        .get(&bin)
        .into_iter()
        .flatten()
        .map(|&index| atlas.county_index.segments[index as usize])
}

pub(super) fn segments_in_chunk(atlas: &RegionAtlas, coord: ChunkCoord) -> Vec<CountyRoadSegment> {
    let origin = coord.origin();
    if !RegionAtlas::contains(origin) {
        return Vec::new();
    }
    // Include the one-metre terrain halo, half a cell, and a narrow shoulder.
    let margin = ROAD_HALF_WIDTH + 2;
    let min = Point::new(origin.x - margin, origin.y - margin);
    let max = Point::new(
        origin.x + CHUNK_SIZE - 1 + margin,
        origin.y + CHUNK_SIZE - 1 + margin,
    );
    // Filter the same retained segments as the point survey. Most
    // chunks fit inside one bin. Across a seam, combine by atlas
    // index to preserve construction order and visit each road once.
    let first = road_bin(min);
    let last = road_bin(max);
    let overlaps = |s: &CountyRoadSegment| {
        s.from.x.min(s.to.x) <= max.x
            && s.from.x.max(s.to.x) >= min.x
            && s.from.y.min(s.to.y) <= max.y
            && s.from.y.max(s.to.y) >= min.y
    };
    if first == last {
        return segments_in_road_bin(atlas, first)
            .filter(overlaps)
            .collect();
    }
    let index = &atlas.county_index;
    let mut ids = Vec::new();
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            if let Some(bin) = index.road_bins.get(&Point::new(x, y)) {
                ids.extend_from_slice(bin);
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .map(|id| index.segments[id as usize])
        .filter(overlaps)
        .collect()
}

fn intersection(seed: u64, column: i32, row: i32) -> Point {
    let nominal = Point::new(
        REGION_MIN_X + column * PITCH + PITCH / 2,
        REGION_MIN_Y + row * PITCH + PITCH / 2,
    );
    let warp = |salt| (noise(seed, salt, nominal, 7_800) - 128) * MAX_WARP / 128;
    Point::new(nominal.x + warp(WARP_X), nominal.y + warp(WARP_Y))
}

fn feeder(atlas: &RegionAtlas, column: i32, row: i32, from: Point) -> Axis {
    let west = intersection(atlas.seed, column - 1, row);
    let north = intersection(atlas.seed, column, row - 1);
    let cost = |to| {
        let middle = midpoint(from, to);
        let water = atlas.water_at(middle, atlas.bin(middle));
        let height = |point| elevation(atlas.seed, point, false);
        let grade = i32::from(height(from).abs_diff(height(to)));
        grade
            + match water {
                Water::Dry => 0,
                Water::Floodplain => 12,
                Water::Channel => 64,
            }
    };
    let prefer_north = sample(atlas.seed, BRANCH, column, row) & 1 == 0;
    if (cost(north), !prefer_north) < (cost(west), prefer_north) {
        Axis::Vertical
    } else {
        Axis::Horizontal
    }
}

fn midpoint(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    use super::*;

    #[test]
    fn every_county_intersection_belongs_to_the_rasterized_network() {
        let atlas = RegionAtlas::new(731);
        let mut roads: BTreeMap<Point, Vec<Point>> = BTreeMap::new();
        for segment in atlas.county_segments() {
            assert!(RegionAtlas::contains(segment.from));
            assert!(RegionAtlas::contains(segment.to));
            assert!(atlas.county_road(segment.from));
            assert!(atlas.county_road(segment.to));
            assert!(atlas.county_road(midpoint(segment.from, segment.to)));
            roads.entry(segment.from).or_default().push(segment.to);
            roads.entry(segment.to).or_default().push(segment.from);
        }
        let start = intersection(atlas.seed, 0, 0);
        let mut reached = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            queue.extend(roads[&node].iter().filter(|&&next| reached.insert(next)));
        }
        assert_eq!(reached.len(), (COLUMNS * ROWS) as usize);
        assert_eq!(reached.len(), roads.len());
    }

    #[test]
    fn county_inventory_is_repeatable_and_distinct_from_trunk_routes() {
        let atlas = RegionAtlas::new(42);
        let equal = RegionAtlas::new(42);
        let changed = RegionAtlas::new(43);
        let summary = atlas.county_road_summary();
        assert_eq!(summary, equal.county_road_summary());
        assert_ne!(summary, changed.county_road_summary());
        assert!((150_000_000..190_000_000).contains(&summary.centerline_metres));
        assert!(summary.centerline_metres > atlas.summary().road_metres * 10);
        assert!(atlas.county_segments().eq(equal.county_segments()));

        for point in [
            Point::new(i32::MIN, i32::MAX),
            Point::new(REGION_MIN_X, REGION_MIN_Y),
            Point::new(REGION_MIN_X + REGION_WIDTH, 0),
        ] {
            assert!(!atlas.county_road(point));
        }
    }

    #[test]
    fn retained_axes_share_chunk_halos_at_bends_and_bin_seams() {
        for (seed, bends) in [
            (
                42,
                &[
                    (Point::new(-95_185, -12_668), 2),
                    (Point::new(-111_776, -38_289), 3),
                ][..],
            ),
            (731, &[(Point::new(-93_789, -23_460), 2)][..]),
        ] {
            let atlas = RegionAtlas::with_connected_lakes(seed);
            let all: Vec<_> = atlas.county_segments().collect();
            for &(bend, arm_count) in bends {
                let coord = bend.chunk();
                let bend_axes: Vec<_> = atlas
                    .county_segments_in_chunk(coord)
                    .into_iter()
                    .filter(|axis| axis.from == bend || axis.to == bend)
                    .collect();
                assert_eq!(bend_axes.len(), arm_count, "seed {seed}, {bend:?}");
            }
            // Discover a retained road at a negative bin seam. Its
            // halo must see the axis once in the same order as the
            // full survey, including the diagonal neighbours.
            let seam = all
                .iter()
                .map(|s| midpoint(s.from, s.to))
                .find(|p| p.x < 0 && p.x.rem_euclid(ROAD_BIN_METRES) <= 1 && atlas.county_road(*p))
                .unwrap();
            for coord in bends.iter().map(|(p, _)| p.chunk()).chain([seam.chunk()]) {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        let next = ChunkCoord::new(coord.x + dx, coord.y + dz);
                        let origin = next.origin();
                        let axes = atlas.county_segments_in_chunk(next);
                        let expected: Vec<_> = all
                            .iter()
                            .copied()
                            .filter(|axis| {
                                let margin = ROAD_HALF_WIDTH + 2;
                                axis.from.x.min(axis.to.x) <= origin.x + CHUNK_SIZE - 1 + margin
                                    && axis.from.x.max(axis.to.x) >= origin.x - margin
                                    && axis.from.y.min(axis.to.y)
                                        <= origin.y + CHUNK_SIZE - 1 + margin
                                    && axis.from.y.max(axis.to.y) >= origin.y - margin
                            })
                            .collect();
                        assert_eq!(axes, expected);
                        for z in -1..=CHUNK_SIZE {
                            for x in -1..=CHUNK_SIZE {
                                let point = Point::new(origin.x + x, origin.y + z);
                                assert_eq!(
                                    atlas.county_road(point),
                                    !atlas.is_lake(point)
                                        && !atlas.is_inland_water(point)
                                        && axes.iter().any(|axis| in_corridor(
                                            point,
                                            axis.from,
                                            axis.to,
                                            ROAD_HALF_WIDTH,
                                        )),
                                    "seed {seed}, {point:?}",
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
