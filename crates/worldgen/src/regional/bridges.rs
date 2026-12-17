//! Bridge axes where trunk or rural county roads cross river/creek capsules.

use rustc_hash::FxHashMap;

use crate::{
    CHUNK_SIZE, ChunkCoord, Point,
    region::{CountyRoadSegment, RiverSegment},
};

use super::roads::{Leg, bin_at};

/// The deck runs between these global metre coordinates. Its ramps extend a
/// short distance beyond either endpoint, outside the collision model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeSpan {
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub half_width: f64,
}

/// Bridge metadata distinguishing rural county crossings from trunk highway bridges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeCrossing {
    pub span: BridgeSpan,
    pub is_county: bool,
    pub deck_cm: i32,
}

impl BridgeSpan {
    pub const RAMP_LENGTH: f64 = 1.5;

    /// A tile can use the river surface beneath the analytic deck when its
    /// center is under that deck. Unmatched bridge tiles retain the fallback.
    pub fn covers_tile(self, point: Point) -> bool {
        let axis = Axis::new(self.start, self.end);
        let relative = subtract(coordinates(point), self.start);
        let along = dot(relative, axis.direction);
        let lateral = cross(relative, axis.direction).abs();
        along >= 0.0 && along <= axis.length && lateral <= self.half_width
    }

    fn bounds(self) -> Bounds {
        Bounds::new(self.start, self.end, self.half_width + Self::RAMP_LENGTH)
    }
}

#[derive(Default)]
pub(super) struct BridgeIndex {
    bins: FxHashMap<Point, Vec<BridgeSpan>>,
}

impl BridgeIndex {
    pub(super) fn new(rivers: &[RiverSegment], legs: impl Iterator<Item = Leg>) -> Self {
        use rayon::prelude::*;
        let waterways: Vec<_> = rivers
            .iter()
            .map(|river| {
                let start = coordinates(river.from);
                let end = coordinates(river.to);
                let radius = f64::from(river.width_m.div_ceil(2));
                (
                    Axis::new(start, end),
                    radius,
                    Bounds::new(start, end, radius),
                )
            })
            .collect();
        let mut index = Self::default();
        if waterways.is_empty() {
            return index;
        }
        let mut river_bins: FxHashMap<Point, Vec<usize>> = FxHashMap::default();
        for (i, &(_, _, b)) in waterways.iter().enumerate() {
            let min = bin_at(Point::new(b.min[0].floor() as i32, b.min[1].floor() as i32));
            let max = bin_at(Point::new(b.max[0].ceil() as i32, b.max[1].ceil() as i32));
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    river_bins.entry(Point::new(x, y)).or_default().push(i);
                }
            }
        }
        let legs: Vec<Leg> = legs.collect();
        let per_leg_spans: Vec<Vec<BridgeSpan>> = legs
            .into_par_iter()
            .map(|leg| {
                let road = Axis::new(coordinates(leg.from), coordinates(leg.to));
                let half_width = f64::from(leg.half_width) + 0.10;
                let bounds = Bounds::new(road.start, road.end, half_width);
                let bmin = bin_at(Point::new(
                    bounds.min[0].floor() as i32,
                    bounds.min[1].floor() as i32,
                ));
                let bmax = bin_at(Point::new(
                    bounds.max[0].ceil() as i32,
                    bounds.max[1].ceil() as i32,
                ));
                let mut candidate_indices = Vec::new();
                for y in bmin.y..=bmax.y {
                    for x in bmin.x..=bmax.x {
                        if let Some(list) = river_bins.get(&Point::new(x, y)) {
                            candidate_indices.extend_from_slice(list);
                        }
                    }
                }
                if candidate_indices.is_empty() {
                    return Vec::new();
                }
                candidate_indices.sort_unstable();
                candidate_indices.dedup();

                let mut channels = Vec::new();
                for &wi in &candidate_indices {
                    let (channel, radius, water_bounds) = waterways[wi];
                    if bounds.intersects(water_bounds)
                        && capsule_interval(road, channel, radius).is_some()
                        && let Some(interval) = capsule_interval(road, channel, radius + half_width)
                    {
                        channels.push(interval);
                    }
                }
                if channels.is_empty() {
                    return Vec::new();
                }
                channels.sort_unstable_by(|a, b| a.start.total_cmp(&b.start));
                let mut spans = Vec::new();
                for interval in merged_intervals(channels) {
                    if interval.end - interval.start >= 0.5 {
                        spans.push(BridgeSpan {
                            start: road.at(interval.start),
                            end: road.at(interval.end),
                            half_width,
                        });
                    }
                }
                spans
            })
            .collect();
        for spans in per_leg_spans {
            for span in spans {
                let bounds = span.bounds();
                let min = bin_at(Point::new(
                    bounds.min[0].floor() as i32,
                    bounds.min[1].floor() as i32,
                ));
                let max = bin_at(Point::new(
                    bounds.max[0].ceil() as i32,
                    bounds.max[1].ceil() as i32,
                ));
                for y in min.y..=max.y {
                    for x in min.x..=max.x {
                        index.bins.entry(Point::new(x, y)).or_default().push(span);
                    }
                }
            }
        }
        index
    }

    pub(super) fn from_county_segments(
        rivers: &[RiverSegment],
        segments: impl Iterator<Item = CountyRoadSegment>,
    ) -> Self {
        Self::new(
            rivers,
            segments.map(|seg| Leg {
                from: seg.from,
                to: seg.to,
                half_width: crate::region::RoadClass::Local.half_width_metres(),
            }),
        )
    }

    pub(super) fn in_chunk(&self, coord: ChunkCoord) -> Vec<BridgeSpan> {
        let first = coord.origin();
        let last = Point::new(
            first.x.saturating_add(CHUNK_SIZE),
            first.y.saturating_add(CHUNK_SIZE),
        );
        let min = bin_at(first);
        let max = bin_at(last);
        let first = coordinates(first).map(|value| value - 0.5);
        let last = first.map(|value| value + f64::from(CHUNK_SIZE));
        let bounds = Bounds::new(first, last, 0.0);
        let mut spans = Vec::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                if let Some(bin) = self.bins.get(&Point::new(x, y)) {
                    for &span in bin {
                        if span.bounds().intersects(bounds) && !spans.contains(&span) {
                            spans.push(span);
                        }
                    }
                }
            }
        }
        spans
    }

    pub(super) fn at(&self, point: Point) -> Option<BridgeSpan> {
        self.bins
            .get(&bin_at(point))?
            .iter()
            .copied()
            .find(|span| span.covers_tile(point))
    }
}

fn merged_intervals(intervals: Vec<Interval>) -> Vec<Interval> {
    let mut merged: Vec<Interval> = Vec::new();
    for interval in intervals {
        if let Some(last) = merged.last_mut()
            && interval.start <= last.end + 2.0 * BridgeSpan::RAMP_LENGTH
        {
            last.end = last.end.max(interval.end);
        } else {
            merged.push(interval);
        }
    }
    merged
}

#[derive(Clone, Copy)]
struct Interval {
    start: f64,
    end: f64,
}

impl Interval {
    fn intersect(self, other: Self) -> Option<Self> {
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);
        (start <= end).then_some(Self { start, end })
    }

    fn restrict(self, origin: f64, slope: f64, min: f64, max: f64) -> Option<Self> {
        if slope.abs() < 1.0e-10 {
            (min <= origin && origin <= max).then_some(self)
        } else {
            let a = (min - origin) / slope;
            let b = (max - origin) / slope;
            self.intersect(Self {
                start: a.min(b),
                end: a.max(b),
            })
        }
    }
}

#[derive(Clone, Copy)]
struct Axis {
    start: [f64; 2],
    end: [f64; 2],
    direction: [f64; 2],
    length: f64,
}

impl Axis {
    fn new(start: [f64; 2], end: [f64; 2]) -> Self {
        let [x, y] = subtract(end, start);
        let length = x.hypot(y);
        let direction = if length > 0.0 {
            [x / length, y / length]
        } else {
            [1.0, 0.0]
        };
        Self {
            start,
            end,
            direction,
            length,
        }
    }

    fn at(self, distance: f64) -> [f64; 2] {
        std::array::from_fn(|i| self.start[i] + self.direction[i] * distance)
    }
}

// A capsule is the union of an oriented rectangle and two endpoint circles.
// It is convex, so its intersection with a line is one continuous interval.
fn capsule_interval(road: Axis, river: Axis, radius: f64) -> Option<Interval> {
    let visible = Interval {
        start: 0.0,
        end: road.length,
    };
    let origin = subtract(road.start, river.start);
    let central = visible
        .restrict(
            dot(origin, river.direction),
            dot(road.direction, river.direction),
            0.0,
            river.length,
        )
        .and_then(|interval| {
            interval.restrict(
                cross(origin, river.direction),
                cross(road.direction, river.direction),
                -radius,
                radius,
            )
        });
    let endpoint = |point| {
        let offset = subtract(point, road.start);
        let perpendicular = cross(offset, road.direction);
        let square = radius * radius - perpendicular * perpendicular;
        if square < 0.0 {
            return None;
        }
        let center = dot(offset, road.direction);
        let reach = square.sqrt();
        visible.intersect(Interval {
            start: center - reach,
            end: center + reach,
        })
    };
    [central, endpoint(river.start), endpoint(river.end)]
        .into_iter()
        .flatten()
        .reduce(|a, b| Interval {
            start: a.start.min(b.start),
            end: a.end.max(b.end),
        })
}

#[derive(Clone, Copy)]
struct Bounds {
    min: [f64; 2],
    max: [f64; 2],
}

impl Bounds {
    fn new(a: [f64; 2], b: [f64; 2], margin: f64) -> Self {
        Self {
            min: std::array::from_fn(|i| a[i].min(b[i]) - margin),
            max: std::array::from_fn(|i| a[i].max(b[i]) + margin),
        }
    }

    fn intersects(self, other: Self) -> bool {
        (0..2).all(|i| self.min[i] <= other.max[i] && self.max[i] >= other.min[i])
    }
}

fn coordinates(point: Point) -> [f64; 2] {
    [f64::from(point.x), f64::from(point.y)]
}

fn subtract(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Terrain, regional::RegionalWorld};

    #[test]
    fn diagonal_span_stays_identical_in_adjacent_signed_chunks() {
        let leg = Leg {
            from: Point::new(-40, -34),
            to: Point::new(40, 30),
            half_width: 4,
        };
        let river = RiverSegment {
            from: Point::new(-26, 28),
            to: Point::new(19, -32),
            width_m: 26,
        };
        let index = BridgeIndex::new(&[river], [leg].into_iter());
        let left = index.in_chunk(ChunkCoord::new(-1, -1));
        let right = index.in_chunk(ChunkCoord::new(0, 0));
        assert_eq!(left.len(), 1);
        assert_eq!(left, right);
        let span = left[0];
        assert!(span.covers_tile(Point::new(0, 0)));
        assert!(!span.covers_tile(Point::new(-12, 8)));
        assert!(cross(subtract(span.end, span.start), [80.0, 64.0]).abs() < 1.0e-9);
    }

    #[test]
    fn road_survey_crossings_have_vector_decks_and_unchanged_bridge_tiles() {
        for seed in [731, 20261117] {
            let world = RegionalWorld::new(seed).unwrap();
            let crossing = world.survey_route().unwrap().bridge.unwrap();
            assert_eq!(world.tile(crossing).terrain, Terrain::Bridge);
            assert!(
                world
                    .bridge_spans_in_chunk(crossing.chunk())
                    .iter()
                    .any(|span| span.covers_tile(crossing))
            );
        }
    }
}
