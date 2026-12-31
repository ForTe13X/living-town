use std::collections::BTreeMap;

use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    CHUNK_SIZE, ChunkCoord, Point,
    district::District,
    region::{RegionAtlas, RoadLink, Settlement},
};

use super::{BridgeSpan, RoadSpan, bridges::BridgeIndex, distance_squared};

mod junctions;
pub use junctions::{CountyJunction, HighwayAlignment};

const BIN_METRES: i32 = 2_048;

pub(super) struct StitchedRoads {
    links: BTreeMap<(u32, u32), Vec<Leg>>,
    bins: FxHashMap<Point, Vec<BinnedLeg>>,
    bridges: BridgeIndex,
    extra_legs: Vec<Leg>,
    extra_bridges: Option<BridgeIndex>,
}

// Keep the road key with the local geometry. Extra approaches have no
// continuous through route. The index is rebuilt when the atlas loads.
struct BinnedLeg {
    leg: Leg,
    link: Option<(u32, u32)>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Leg {
    pub(super) from: Point,
    pub(super) to: Point,
    pub(super) half_width: i32,
}

impl StitchedRoads {
    pub(super) fn new(atlas: &RegionAtlas, version: u32) -> Self {
        let sites: FxHashMap<_, _> = atlas
            .settlements()
            .iter()
            .map(|site| (site.id, *site))
            .collect();
        let seed = atlas.seed();
        let links = atlas
            .roads()
            .par_iter()
            .map(|link| {
                let legs = stitch(seed, version, link, sites[&link.from], sites[&link.to]);
                ((link.from, link.to), legs)
            })
            .collect();
        Self::from_links(atlas.rivers(), links)
    }

    pub(super) fn from_links(
        rivers: &[crate::region::RiverSegment],
        links: BTreeMap<(u32, u32), Vec<Leg>>,
    ) -> Self {
        let mut bins: FxHashMap<Point, Vec<BinnedLeg>> = FxHashMap::default();
        for (&key, legs) in &links {
            for &leg in legs {
                for bin in leg.bins() {
                    bins.entry(bin).or_default().push(BinnedLeg {
                        leg,
                        link: Some(key),
                    });
                }
            }
        }
        let mut seen = FxHashSet::default();
        let bridges = BridgeIndex::new(
            rivers,
            links.values().flatten().copied().filter(|leg| {
                seen.insert((leg.from.min(leg.to), leg.from.max(leg.to), leg.half_width))
            }),
        );
        Self {
            links,
            bins,
            bridges,
            extra_legs: Vec::new(),
            extra_bridges: None,
        }
    }

    pub(super) fn encode_links(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.links.len() as u32).to_le_bytes());
        for (&(from_id, to_id), legs) in &self.links {
            out.extend_from_slice(&from_id.to_le_bytes());
            out.extend_from_slice(&to_id.to_le_bytes());
            out.extend_from_slice(&(legs.len() as u32).to_le_bytes());
            for leg in legs {
                out.extend_from_slice(&leg.from.x.to_le_bytes());
                out.extend_from_slice(&leg.from.y.to_le_bytes());
                out.extend_from_slice(&leg.to.x.to_le_bytes());
                out.extend_from_slice(&leg.to.y.to_le_bytes());
                out.extend_from_slice(&leg.half_width.to_le_bytes());
            }
        }
    }

    pub(super) fn decode_links(cur: &mut &[u8]) -> Result<BTreeMap<(u32, u32), Vec<Leg>>, String> {
        let read_u32 = |c: &mut &[u8]| -> Result<u32, String> {
            let (b, rest) = c
                .split_first_chunk::<4>()
                .ok_or_else(|| "EOF decoding StitchedRoads u32".to_string())?;
            *c = rest;
            Ok(u32::from_le_bytes(*b))
        };
        let read_i32 = |c: &mut &[u8]| -> Result<i32, String> {
            let (b, rest) = c
                .split_first_chunk::<4>()
                .ok_or_else(|| "EOF decoding StitchedRoads i32".to_string())?;
            *c = rest;
            Ok(i32::from_le_bytes(*b))
        };
        let count = read_u32(cur)? as usize;
        if count > 200_000 {
            return Err("StitchedRoads link count exceeds cap".into());
        }
        let mut links = BTreeMap::new();
        for _ in 0..count {
            let a = read_u32(cur)?;
            let b = read_u32(cur)?;
            let leg_count = read_u32(cur)? as usize;
            if leg_count > 100_000 {
                return Err("StitchedRoads leg count exceeds cap".into());
            }
            let mut legs = Vec::with_capacity(leg_count);
            for _ in 0..leg_count {
                let fx = read_i32(cur)?;
                let fy = read_i32(cur)?;
                let tx = read_i32(cur)?;
                let ty = read_i32(cur)?;
                let hw = read_i32(cur)?;
                legs.push(Leg {
                    from: Point::new(fx, fy),
                    to: Point::new(tx, ty),
                    half_width: hw,
                });
            }
            links.insert((a, b), legs);
        }
        Ok(links)
    }

    pub(super) fn extend_extra_legs(
        &mut self,
        rivers: &[crate::region::RiverSegment],
        extra: impl IntoIterator<Item = (Point, Point, i32)>,
    ) {
        let prev_len = self.extra_legs.len();
        for (from, to, half_width) in extra {
            if from == to {
                continue;
            }
            let leg = Leg {
                from,
                to,
                half_width: half_width.max(1),
            };
            for bin in leg.bins() {
                self.bins
                    .entry(bin)
                    .or_default()
                    .push(BinnedLeg { leg, link: None });
            }
            self.extra_legs.push(leg);
        }
        if self.extra_legs.len() > prev_len {
            self.extra_bridges = Some(BridgeIndex::new(rivers, self.extra_legs.iter().copied()));
        }
    }

    pub(super) fn legs_in_bin(&self, bin: Point) -> impl Iterator<Item = Leg> + '_ {
        self.bins.get(&bin).into_iter().flatten().map(|b| b.leg)
    }

    pub(super) fn covers(&self, point: Point) -> bool {
        self.legs_in_bin(bin_at(point)).any(|leg| leg.covers(point))
    }
    pub(super) fn link_covers(&self, from: u32, to: u32, p: Point) -> bool {
        self.links
            .get(&(from.min(to), from.max(to)))
            .is_some_and(|legs| legs.iter().any(|leg| leg.covers(p)))
    }

    pub(super) fn legs(&self) -> impl Iterator<Item = Leg> + '_ {
        self.links.values().flatten().copied()
    }

    pub(super) fn all_legs(&self) -> impl Iterator<Item = Leg> + '_ {
        self.legs().chain(self.extra_legs.iter().copied())
    }

    pub(super) fn set_crossings(&mut self, index: BridgeIndex) {
        self.bridges = index;
        self.extra_bridges = None;
    }

    /// Settlement order and travel direction are part of the route.
    pub(super) fn link_legs(&self) -> impl Iterator<Item = ((u32, u32), &[Leg])> + '_ {
        self.links
            .iter()
            .map(|(&pair, path)| (pair, path.as_slice()))
    }

    pub(super) fn near_axis(&self, point: Point, reach: i32) -> bool {
        let min = bin_at(Point::new(point.x - reach, point.y - reach));
        let max = bin_at(Point::new(point.x + reach, point.y + reach));
        (min.y..=max.y).any(|y| {
            (min.x..=max.x).any(|x| {
                self.bins.get(&Point::new(x, y)).is_some_and(|legs| {
                    legs.iter().any(|row| {
                        Leg {
                            half_width: reach,
                            ..row.leg
                        }
                        .covers(point)
                    })
                })
            })
        })
    }

    #[inline]
    pub(super) fn near_deck(&self, point: Point) -> bool {
        self.bridges.near_deck(point)
            || self
                .extra_bridges
                .as_ref()
                .is_some_and(|extra| extra.near_deck(point))
    }

    pub(super) fn bridge_spans_in_chunk(&self, coord: ChunkCoord) -> Vec<BridgeSpan> {
        let first = coord.origin();
        self.bridge_spans_in_window(
            first,
            Point::new(first.x + crate::CHUNK_SIZE, first.y + crate::CHUNK_SIZE),
        )
    }

    pub(super) fn bridge_spans_in_window(&self, first: Point, last: Point) -> Vec<BridgeSpan> {
        let mut spans = self.bridges.in_window(first, last);
        if let Some(extra) = &self.extra_bridges {
            for span in extra.in_window(first, last) {
                if !spans.contains(&span) {
                    spans.push(span);
                }
            }
        }
        spans
    }

    /// Visit only the bins intersecting a local driving query. Duplicate
    /// segments on bin edges are harmless to a nearest-segment query.
    pub(super) fn visit_near(&self, at: Point, radius: i32, mut visit: impl FnMut(Point, Point)) {
        let lo = bin_at(Point::new(at.x - radius, at.y - radius));
        let hi = bin_at(Point::new(at.x + radius, at.y + radius));
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                if let Some(legs) = self.bins.get(&Point::new(x, y)) {
                    for BinnedLeg { leg, .. } in legs {
                        visit(leg.from, leg.to);
                    }
                }
            }
        }
    }

    pub(super) fn road_spans_in_chunk(
        &self,
        coord: ChunkCoord,
        diagonal_only: bool,
    ) -> Vec<RoadSpan> {
        let origin = coord.origin();
        let min = Point::new(origin.x.saturating_sub(2), origin.y.saturating_sub(2));
        let max = Point::new(
            origin.x.saturating_add(CHUNK_SIZE + 1),
            origin.y.saturating_add(CHUNK_SIZE + 1),
        );
        let first = bin_at(min);
        let last = bin_at(max);
        let mut spans = Vec::new();
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                for BinnedLeg { leg, .. } in self.bins.get(&Point::new(x, y)).into_iter().flatten()
                {
                    if diagonal_only && (leg.from.x == leg.to.x || leg.from.y == leg.to.y) {
                        continue;
                    }
                    let padding = leg.half_width;
                    if leg.from.x.max(leg.to.x) + padding < min.x
                        || leg.from.x.min(leg.to.x) - padding > max.x
                        || leg.from.y.max(leg.to.y) + padding < min.y
                        || leg.from.y.min(leg.to.y) - padding > max.y
                    {
                        continue;
                    }
                    spans.push(RoadSpan {
                        start: leg.from.min(leg.to),
                        end: leg.from.max(leg.to),
                        half_width: padding,
                    });
                }
            }
        }
        spans.sort_unstable();
        spans.dedup();
        spans
    }

    fn axis_between(&self, from: Point, to: Point) -> Option<Vec<Point>> {
        // The whole road width is useful for the broad phase. Only exact
        // stations on the cardinal axis qualify, never a nearby driveway.
        let mut candidates: Vec<_> = self
            .bins
            .get(&bin_at(from))?
            .iter()
            .filter(|row| row.leg.covers(from))
            .filter_map(|row| row.link)
            .collect();
        candidates.sort_unstable();
        candidates.dedup();
        for (a, b) in candidates {
            if let Some(legs) = self.links.get(&(a, b))
                && let Some(path) = axis_slice(legs, from, to)
            {
                return Some(path);
            }
        }
        None
    }

    pub(super) fn route(&self, from: u32, to: u32, limit: usize) -> Option<Vec<Point>> {
        let legs = self.links.get(&(from.min(to), from.max(to)))?;
        let mut route = Vec::new();
        if from < to {
            append_route(legs.iter().map(|leg| (leg.from, leg.to)), &mut route, limit);
        } else {
            append_route(
                legs.iter().rev().map(|leg| (leg.to, leg.from)),
                &mut route,
                limit,
            );
        }
        Some(route)
    }
}

impl super::RegionalWorld {
    /// Exact cardinal guide between two stations on one projected road,
    /// including both endpoints. The caller checks current access and traffic.
    pub fn road_axis_between(&self, from: Point, to: Point) -> Option<Vec<Point>> {
        self.stitched.as_ref()?.axis_between(from, to)
    }
}

fn stitch(seed: u64, version: u32, link: &RoadLink, from: Settlement, to: Settlement) -> Vec<Leg> {
    let n = link.points.len();
    let from_approach = approach(
        District::for_version(seed, from, version),
        from,
        link.points[1],
    );
    let to_approach = approach(
        District::for_version(seed, to, version),
        to,
        link.points[n - 2],
    );
    let mut legs = Vec::with_capacity(n + 6);
    let mut add = |a, b, half_width| {
        if a != b {
            legs.push(Leg {
                from: a,
                to: b,
                half_width,
            });
        }
    };
    let [start, turn, gate, merge] = from_approach;
    let [end, turn_out, gate_out, merge_out] = to_approach;
    let width = link.class.half_width_metres();
    add(start, turn, 1);
    add(turn, gate, 1);
    add(gate, merge, width.min(4));
    let trunk = std::iter::once(merge)
        .chain(link.points[1..n - 1].iter().copied())
        .chain(std::iter::once(merge_out));
    for (a, b) in trunk.clone().zip(trunk.skip(1)) {
        add(a, b, width);
    }
    add(merge_out, gate_out, width.min(4));
    add(gate_out, turn_out, 1);
    add(turn_out, end, 1);
    legs
}

fn approach(district: District, site: Settlement, next: Point) -> [Point; 4] {
    let center = site.center;
    let dx = i64::from(next.x - center.x);
    let dy = i64::from(next.y - center.y);
    let length = (dx * dx + dy * dy).isqrt().max(1);
    let merge_distance = i64::from((site.radius / 3).clamp(220, 540)).min(length / 2);
    let along = |distance| {
        Point::new(
            center.x + (dx * distance / length) as i32,
            center.y + (dy * distance / length) as i32,
        )
    };
    let merge = along(merge_distance);
    let aim = along((merge_distance - 72).max(0));
    let block = district.block_at(aim).rect;
    let gate = [
        block.min,
        Point::new(block.min.x, block.max.y),
        Point::new(block.max.x, block.min.y),
        block.max,
    ]
    .into_iter()
    .filter(|&point| {
        RegionAtlas::contains(point)
            && distance_squared(point, center) <= i64::from(site.radius - 8).pow(2)
            && i64::from(point.x - center.x) * dx + i64::from(point.y - center.y) * dy
                <= (merge_distance - 8).max(0) * length
    })
    .min_by_key(|&point| (distance_squared(point, aim), point))
    .unwrap_or(center);
    let turn = if dx.abs() >= dy.abs() {
        Point::new(gate.x, center.y)
    } else {
        Point::new(center.x, gate.y)
    };
    [center, turn, gate, merge]
}

impl Leg {
    pub(super) fn bins(self) -> impl Iterator<Item = Point> {
        let min = bin_at(Point::new(
            self.from.x.min(self.to.x) - self.half_width,
            self.from.y.min(self.to.y) - self.half_width,
        ));
        let max = bin_at(Point::new(
            self.from.x.max(self.to.x) + self.half_width,
            self.from.y.max(self.to.y) + self.half_width,
        ));
        (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| Point::new(x, y)))
    }

    pub(super) fn covers(self, point: Point) -> bool {
        crate::geom::in_corridor(point, self.from, self.to, self.half_width)
    }
}

// Search only the bins overlapping the half-open footprint. Each leg
// is indexed in every bin touched by its full corridor, including joins.
pub(super) fn near_rect<I: Iterator<Item = Leg>>(
    min: Point,
    max: Point,
    legs: impl Fn(Point) -> I,
) -> bool {
    let last = Point::new(max.x - 1, max.y - 1);
    let from = bin_at(min);
    let to = bin_at(last);
    (from.y..=to.y).any(|y| {
        (from.x..=to.x).any(|x| {
            legs(Point::new(x, y)).any(|leg| {
                crate::geom::corridor_near_rect(leg.from, leg.to, leg.half_width, min, last)
            })
        })
    })
}

pub(super) fn bin_at(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(BIN_METRES),
        point.y.div_euclid(BIN_METRES),
    )
}

// Compare the two next tile edges in the original leg's coordinates.
// Equal crossings take two cardinal steps with X first, in every octant.
#[inline]
fn cross_x(x: i64, y: i64, width: i64, height: i64) -> bool {
    x < width && (y == height || (2 * x + 1) * height <= (2 * y + 1) * width)
}

/// Locate the first occurrence on the cardinal walk, including shared
/// endpoints and folds. The last crossing on each axis must precede the
/// next unconsumed edge on the other axis.
fn station(legs: &[Leg], p: Point) -> Option<(usize, i64)> {
    legs.iter().enumerate().find_map(|(index, leg)| {
        let a = leg.from;
        let b = leg.to;
        if !(a.x.min(b.x)..=a.x.max(b.x)).contains(&p.x)
            || !(a.y.min(b.y)..=a.y.max(b.y)).contains(&p.y)
        {
            return None;
        }
        let width = i64::from(a.x.abs_diff(b.x));
        let height = i64::from(a.y.abs_diff(b.y));
        let x = i64::from(a.x.abs_diff(p.x));
        let y = i64::from(a.y.abs_diff(p.y));
        ((x == 0 || cross_x(x - 1, y, width, height))
            && (y == 0 || !cross_x(x, y - 1, width, height)))
        .then_some((index, x + y))
    })
}

fn axis_slice(legs: &[Leg], from: Point, to: Point) -> Option<Vec<Point>> {
    let a = station(legs, from)?;
    let b = station(legs, to)?;
    let (first, last, start, end) = if a <= b {
        (a.0, b.0, from, to)
    } else {
        (b.0, a.0, to, from)
    };
    let mut path = vec![start];
    for (i, leg) in legs.iter().enumerate().take(last + 1).skip(first) {
        let head = if i == first { start } else { leg.from };
        let tail = if i == last { end } else { leg.to };
        append_section((leg.from, leg.to), (head, tail), &mut path, usize::MAX);
    }
    if a > b {
        path.reverse();
    }
    Some(path)
}

// Preserve the phase of a diagonal on partial requests. Rasterizing the
// two clipped endpoints as a new line would move some stations sideways.
fn append_section(
    (from, to): (Point, Point),
    (mut point, end): (Point, Point),
    route: &mut Vec<Point>,
    limit: usize,
) {
    let [dx, dy] = [i64::from(to.x - from.x), i64::from(to.y - from.y)];
    let [width, height] = [dx.abs(), dy.abs()];
    let mut x = i64::from(from.x.abs_diff(point.x));
    let mut y = i64::from(from.y.abs_diff(point.y));
    while point != end && route.len() < limit {
        if cross_x(x, y, width, height) {
            x += 1;
            point.x += dx.signum() as i32;
        } else {
            y += 1;
            point.y += dy.signum() as i32;
        }
        route.push(point);
    }
}

pub(super) fn append_route(
    legs: impl Iterator<Item = (Point, Point)>,
    route: &mut Vec<Point>,
    limit: usize,
) {
    for (from, to) in legs {
        if route.is_empty() {
            route.push(from);
        }
        append_section((from, to), (from, to), route, limit);
        if route.len() >= limit {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_axes_match_a_full_walk_in_every_octant() {
        let a = Point::new(-17, 13);
        for dx in -7..=7 {
            for dy in -7..=7 {
                let b = Point::new(a.x + dx, a.y + dy);
                let c = Point::new(b.x - 3, b.y + 3);
                let legs = [(a, b), (b, c), (c, a)].map(|(from, to)| Leg {
                    from,
                    to,
                    half_width: 3,
                });
                let mut path = Vec::new();
                append_route(
                    legs.iter().map(|leg| (leg.from, leg.to)),
                    &mut path,
                    usize::MAX,
                );
                for x in a.x - 10..=a.x + 7 {
                    for y in a.y - 7..=a.y + 10 {
                        let p = Point::new(x, y);
                        assert_eq!(station(&legs, p).is_some(), path.contains(&p));
                    }
                }
                for &from in path.iter().step_by(3) {
                    for &to in path.iter().step_by(4) {
                        let first = |point| path.iter().position(|&p| p == point).expect("station");
                        let (i, j) = (first(from), first(to));
                        let mut expected = path[i.min(j)..=i.max(j)].to_vec();
                        if i > j {
                            expected.reverse();
                        }
                        assert_eq!(axis_slice(&legs, from, to), Some(expected));
                    }
                }
            }
        }
    }
}
