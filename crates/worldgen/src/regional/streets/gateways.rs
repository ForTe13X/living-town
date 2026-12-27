//! Connect the regional road system to the first motor street it meets.
//!
//! A stitched route turns onto the historic grid at its settlement end.
//! In organic towns that grid may no longer be present. Preserve the
//! surveyed approach up to its first intersection with the live town,
//! using the same centreline on a cold build and a restored world.
use super::super::{NonGridTownPlan, RegionalWorld, RoadTier, roads::Leg};
use crate::{CHUNK_SIZE, ChunkCoord, Point};
use rustc_hash::FxHashMap;

#[cfg(test)]
mod tests;

type Xz = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct TownGateway {
    pub settlement: u32,
    pub neighbor: u32,
    pub road: usize,
    pub tier: RoadTier,
    /// Inbound from the regional right of way to the local road centre.
    pub points: Vec<Xz>,
}

#[derive(Default)]
pub(in crate::regional) struct GatewayIndex {
    routes: Vec<TownGateway>,
    bins: FxHashMap<ChunkCoord, Vec<usize>>,
}

fn at(p: Point) -> Xz {
    [f64::from(p.x), f64::from(p.y)]
}

fn minus(a: Xz, b: Xz) -> Xz {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: Xz, b: Xz) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: Xz, b: Xz) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn station(a: Xz, b: Xz, t: f64) -> Xz {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// First common point along AB. Collinear approaches join at their first
/// shared station, including a backwards or wholly embedded segment.
fn intersection(a: Xz, b: Xz, c: Xz, d: Xz) -> Option<f64> {
    let (ab, cd, ac) = (minus(b, a), minus(d, c), minus(c, a));
    let denom = cross(ab, cd);
    if denom.abs() < 1e-9 {
        let len2 = dot(ab, ab);
        if cross(ab, ac).abs() > 1e-8 || len2 < 1e-9 {
            return None;
        }
        let u = dot(ab, ac) / len2;
        let v = dot(ab, minus(d, a)) / len2;
        let lo = u.min(v).max(0.);
        return (lo <= u.max(v).min(1.)).then_some(lo);
    }
    let t = cross(ac, cd) / denom;
    let u = cross(ac, ab) / denom;
    let range = -1e-9..=1. + 1e-9;
    (range.contains(&t) && range.contains(&u)).then_some(t.clamp(0., 1.))
}

/// Start on the existing highway beyond the most distant town road,
/// the core suppression radius and the diagonally adjoining chunk.
fn inbound(town: &NonGridTownPlan, legs: impl Iterator<Item = Point>) -> Vec<Xz> {
    let center = at(town.center);
    let radius = town.actual_graph_radius_m() + 32.0 + f64::from(CHUNK_SIZE) * 2.0;
    let mut pts = vec![center];
    for target in legs {
        let b = at(target);
        let a = *pts.last().unwrap();
        if a == b {
            continue;
        }
        let bc = minus(b, center);
        if dot(bc, bc) >= radius * radius {
            let v = minus(b, a);
            let ac = minus(a, center);
            let h = dot(ac, v);
            let len2 = dot(v, v);
            let t = ((h * h + len2 * (radius * radius - dot(ac, ac))).sqrt() - h) / len2;
            pts.push(station(a, b, t.clamp(0., 1.)));
            break;
        }
        pts.push(b);
    }
    pts.reverse();
    pts
}

fn fit(town: &NonGridTownPlan, other: u32, legs: &[Leg], outbound: bool) -> Option<TownGateway> {
    let mut points = if outbound {
        inbound(town, legs.iter().map(|s| s.to))
    } else {
        inbound(town, legs.iter().rev().map(|s| s.from))
    };
    for i in 1..points.len() {
        let (a, b) = (points[i - 1], points[i]);
        let mut first: Option<(f64, usize)> = None;
        for edge in &town.edges {
            if edge.tier == RoadTier::Alley {
                continue;
            }
            for p in edge.points.windows(2) {
                if let Some(t) = intersection(a, b, p[0], p[1])
                    && first.is_none_or(|prev| (t, edge.id) < prev)
                {
                    first = Some((t, edge.id));
                }
            }
        }
        if let Some((t, road)) = first {
            points.truncate(i);
            if t > 1e-7 {
                points.push(station(a, b, t));
            }
            let tier = if legs.iter().any(|s| s.half_width >= 5) {
                RoadTier::Collector
            } else {
                RoadTier::Local
            };
            return (points.len() >= 2).then_some(TownGateway {
                settlement: town.settlement_id,
                neighbor: other,
                road,
                tier,
                points,
            });
        }
    }
    None
}

impl GatewayIndex {
    pub(in crate::regional) fn build(region: &RegionalWorld) -> Self {
        let mut index = Self::default();
        if !region.features().non_grid_towns {
            return index;
        }
        let Some(roads) = &region.stitched else {
            return index;
        };
        for ((a, b), legs) in roads.link_legs() {
            for (id, other, outbound) in [(a, b, true), (b, a, false)] {
                if let Some(town) = region.non_grid_town_for(id)
                    && let Some(gateway) = fit(town, other, legs, outbound)
                {
                    index.insert(gateway);
                }
            }
        }
        index
    }

    fn insert(&mut self, route: TownGateway) {
        let id = self.routes.len();
        let pad = f64::from(route.tier.half_width_m()) + 5.;
        for pair in route.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let lo = Point::new(
                (a[0].min(b[0]) - pad).floor() as i32,
                (a[1].min(b[1]) - pad).floor() as i32,
            )
            .chunk();
            let hi = Point::new(
                (a[0].max(b[0]) + pad).ceil() as i32,
                (a[1].max(b[1]) + pad).ceil() as i32,
            )
            .chunk();
            let radius = f64::from(CHUNK_SIZE) * std::f64::consts::FRAC_1_SQRT_2 + pad;
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let c = ChunkCoord::new(x, y);
                    let o = c.origin();
                    let mid = f64::from(CHUNK_SIZE - 1) * 0.5;
                    if super::point_to_seg_dist_sq_2d(
                        f64::from(o.x) + mid,
                        f64::from(o.y) + mid,
                        a[0],
                        a[1],
                        b[0],
                        b[1],
                    ) > radius * radius
                    {
                        continue;
                    }
                    let bin = self.bins.entry(c).or_default();
                    if bin.last() != Some(&id) {
                        bin.push(id);
                    }
                }
            }
        }
        self.routes.push(route);
    }
}

impl RegionalWorld {
    pub fn town_gateways(&self) -> &[TownGateway] {
        &self.street_cache.gateways.routes
    }

    pub fn town_gateways_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &TownGateway> + '_ {
        let g = &self.street_cache.gateways;
        g.bins
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&i| &g.routes[i])
    }
}

impl TownGateway {
    /// A distinct namespace from the town's zero-based street numbers.
    pub(in crate::regional) fn key(&self) -> (u32, usize) {
        (self.settlement, usize::MAX - self.neighbor as usize)
    }

    pub fn distance_to_lane(&self, x: f64, z: f64) -> f64 {
        self.points
            .windows(2)
            .map(|p| super::point_to_seg_dist_sq_2d(x, z, p[0][0], p[0][1], p[1][0], p[1][1]))
            .fold(f64::INFINITY, f64::min)
            .sqrt()
            - f64::from(self.tier.half_width_m())
    }
}
