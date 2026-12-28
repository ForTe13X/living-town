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
    bins: FxHashMap<Point, Vec<Leg>>,
    bridges: BridgeIndex,
    extra_legs: Vec<Leg>,
    extra_bridges: Option<BridgeIndex>,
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
        let stitched: Vec<_> = atlas
            .roads()
            .par_iter()
            .map(|link| {
                let legs = stitch(seed, version, link, sites[&link.from], sites[&link.to]);
                ((link.from, link.to), legs)
            })
            .collect();
        let mut links = BTreeMap::new();
        let mut bins: FxHashMap<Point, Vec<Leg>> = FxHashMap::default();
        for (key, legs) in stitched {
            for &leg in &legs {
                for bin in leg.bins() {
                    bins.entry(bin).or_default().push(leg);
                }
            }
            links.insert(key, legs);
        }
        let mut seen = FxHashSet::default();
        let bridges = BridgeIndex::new(
            atlas.rivers(),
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

    pub(super) fn from_decoded_links(
        rivers: &[crate::region::RiverSegment],
        links: BTreeMap<(u32, u32), Vec<Leg>>,
    ) -> Self {
        let mut bins: FxHashMap<Point, Vec<Leg>> = FxHashMap::default();
        for legs in links.values() {
            for &leg in legs {
                for bin in leg.bins() {
                    bins.entry(bin).or_default().push(leg);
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
                self.bins.entry(bin).or_default().push(leg);
            }
            self.extra_legs.push(leg);
        }
        if self.extra_legs.len() > prev_len {
            self.extra_bridges = Some(BridgeIndex::new(rivers, self.extra_legs.iter().copied()));
        }
    }

    pub(super) fn covers(&self, point: Point) -> bool {
        self.bins
            .get(&bin_at(point))
            .is_some_and(|legs| legs.iter().any(|leg| leg.covers(point)))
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
                    legs.iter().any(|&leg| {
                        Leg {
                            half_width: reach,
                            ..leg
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
                    for leg in legs {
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
                for leg in self.bins.get(&Point::new(x, y)).into_iter().flatten() {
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
        let dx = i64::from(self.to.x - self.from.x);
        let dy = i64::from(self.to.y - self.from.y);
        let px = i64::from(point.x - self.from.x);
        let py = i64::from(point.y - self.from.y);
        let along = px * dx + py * dy;
        let length = dx * dx + dy * dy;
        let width = i64::from(self.half_width).pow(2);
        if along <= 0 {
            distance_squared(point, self.from) <= width
        } else if along >= length {
            distance_squared(point, self.to) <= width
        } else {
            i128::from(px * dy - py * dx).pow(2) <= i128::from(width) * i128::from(length)
        }
    }
}

pub(super) fn bin_at(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(BIN_METRES),
        point.y.div_euclid(BIN_METRES),
    )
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
        let [dx, dy] = [i64::from(to.x - from.x), i64::from(to.y - from.y)];
        let [width, height] = [dx.abs(), dy.abs()];
        let (mut advanced_x, mut advanced_y) = (0, 0);
        let mut point = from;
        while point != to && route.len() < limit {
            // Cross the next tile edge along the segment. Equal crossings
            // take two cardinal steps through the corner in fixed order.
            if advanced_x < width
                && (advanced_y == height
                    || (2 * advanced_x + 1) * height <= (2 * advanced_y + 1) * width)
            {
                advanced_x += 1;
                point.x += dx.signum() as i32;
            } else {
                advanced_y += 1;
                point.y += dy.signum() as i32;
            }
            route.push(point);
        }
        if route.len() >= limit {
            break;
        }
    }
}
