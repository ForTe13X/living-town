//! Surveyed formation shared by highway links, junctions, town streets and rail.
//!
//! Independently fitting each polyline makes a short link and a long through
//! road disagree at the same point. Here a horizontal survey says *where* to
//! grade. One smooth, world-aligned field says *how high*. Adding a junction
//! or splitting an edge cannot change the vertical profile of a through road.

use super::{CHUNK_SIZE, ChunkCoord, Point, RETAIN_GRADE_CACHE, RegionalWorld};
use crate::region::{RegionAtlas, RoadClass};
use crate::regional::block_cache::SharedPlanCache;
use std::sync::{Arc, OnceLock};
#[path = "formation/clearance.rs"]
mod clearance;

const SIDE: i32 = 4;
const N: usize = SIDE as usize + 3;
const REACH: usize = 8;
const BASIN_REACH: usize = 32;
type Stencil = Vec<(usize, usize, i32)>;
const CM_PER_M: f64 = 7.;
const OUTER: f64 = CHUNK_SIZE as f64 - 0.25;
const SHOULDER: f64 = 3.5;

type Grid = [[i32; N]; N];
type Xz = [f64; 2];

fn at(p: Point) -> Xz {
    [f64::from(p.x), f64::from(p.y)]
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// World-space controls are shared by a four-by-four group of chunks.
/// The outer three columns and rows are independently reproducible from
/// the same signed coordinates. No traversal or cache order enters the fit.
#[derive(Default)]
struct Group {
    controls: OnceLock<Grid>,
    spans: Vec<crate::regional::BridgeSpan>,
}

impl Group {
    fn cell(c: ChunkCoord) -> ChunkCoord {
        ChunkCoord::new(c.x.div_euclid(SIDE), c.y.div_euclid(SIDE))
    }

    fn build(owner: ChunkCoord, atlas: &RegionAtlas) -> Grid {
        let base = Self::cell(owner);
        let first = ChunkCoord::new(base.x * SIDE - 1, base.y * SIDE - 1).origin();
        let mut grid = Self::controls(first, atlas, REACH);
        // An abrupt shore cut can exceed 13.44 m, the entire range of
        // the local cone. Refit near inland pools against the far banks.
        // The decision and transition are per global control, never per
        // chunk. Adjacent groups reproduce their three shared columns.
        let reach = (BASIN_REACH as i32) * CHUNK_SIZE + 180;
        let margin = reach + (N as i32) * CHUNK_SIZE;
        let mut wide = None;
        for body in atlas.inland_water_bodies() {
            let radius = body.extent_m();
            let dx = body.center.x - first.x;
            let dz = body.center.y - first.y;
            if dx.abs() > margin + radius || dz.abs() > margin + radius {
                continue;
            }
            let extended = wide.get_or_insert_with(|| Self::controls(first, atlas, BASIN_REACH));
            for (z, row) in grid.iter_mut().enumerate() {
                for (x, h) in row.iter_mut().enumerate() {
                    let distance = f64::from(dx - x as i32 * CHUNK_SIZE)
                        .hypot(f64::from(dz - z as i32 * CHUNK_SIZE))
                        - f64::from(radius);
                    let weight = smooth((f64::from(reach) - distance) / 240.);
                    *h += (f64::from(extended[z][x] - *h) * weight).round() as i32;
                }
            }
        }
        grid
    }

    fn controls(first: Point, atlas: &RegionAtlas, reach: usize) -> Grid {
        let side = N + reach * 2;
        let mut raw = Vec::with_capacity(side * side);
        for z in 0..side {
            for x in 0..side {
                let p = Point::new(
                    first.x + (x as i32 - reach as i32) * CHUNK_SIZE,
                    first.y + (z as i32 - reach as i32) * CHUNK_SIZE,
                );
                raw.push(if RegionAtlas::contains(p) {
                    atlas.crossing_control_cm(p)
                } else {
                    i32::MIN
                });
            }
        }
        // The lower and upper envelopes are the steepest permitted descent
        // from a ridge and ascent from a hollow. Their midpoint shares cut
        // and fill. Gentle slopes reproduce the survey exactly at controls.
        static LOCAL: OnceLock<Stencil> = OnceLock::new();
        static BASIN: OnceLock<Stencil> = OnceLock::new();
        let stencil = if reach == REACH { &LOCAL } else { &BASIN };
        let offsets = stencil.get_or_init(|| {
            let mut v = Vec::new();
            for z in 0..=2 * reach {
                for x in 0..=2 * reach {
                    let r = (x.abs_diff(reach) as f64).hypot(z.abs_diff(reach) as f64);
                    if r <= reach as f64 {
                        v.push((x, z, (r * f64::from(CHUNK_SIZE) * CM_PER_M).round() as i32));
                    }
                }
            }
            v
        });
        std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                let mut lower = i32::MIN;
                let mut upper = i32::MAX;
                for &(dx, dz, allowance) in offsets {
                    let h = raw[(z + dz) * side + x + dx];
                    if h != i32::MIN {
                        lower = lower.max(h - allowance);
                        upper = upper.min(h + allowance);
                    }
                }
                if upper == i32::MAX {
                    0
                } else {
                    (upper + lower) / 2
                }
            })
        })
    }

    fn sample(&self, atlas: &RegionAtlas, point: Point) -> i32 {
        let c = point.chunk();
        let grid = self.controls.get_or_init(|| {
            let mut grid = Self::build(c, atlas);
            clearance::raise_banks(&mut grid, c, &self.spans, atlas);
            grid
        });
        let ix = c.x.rem_euclid(SIDE) as usize;
        let iz = c.y.rem_euclid(SIDE) as usize;
        let (wx, wz) = (basis(point.x), basis(point.y));
        let mut value = 0i64;
        for (z, row) in grid[iz..iz + 4].iter().enumerate() {
            let mut across = 0i64;
            for (x, w) in wx.iter().enumerate() {
                across += i64::from(row[ix + x]) * w;
            }
            value += across * wz[z];
        }
        const SCALE: i64 = (6 * (CHUNK_SIZE as i64).pow(3)).pow(2);
        ((value + SCALE / 2) / SCALE) as i32
    }
}

/// Uniform cubic B-spline, scaled by 6 * CHUNK_SIZE^3. Round once, after
/// applying both axes. Negative world coordinates use the same basis.
fn basis(m: i32) -> [i64; 4] {
    let n = i64::from(CHUNK_SIZE);
    let t = i64::from(m.rem_euclid(CHUNK_SIZE));
    let u = n - t;
    let middle = |d: i64| 4 * n.pow(3) + d * d * (3 * d - 6 * n);
    [u.pow(3), middle(t), middle(u), t.pow(3)]
}

#[derive(Clone, Copy, PartialEq)]
struct Axis {
    from: Xz,
    delta: Xz,
    inv_len_sq: f64,
    width: f64,
}

impl Axis {
    fn new(from: Xz, to: Xz, half_width: f64) -> Self {
        let delta = [to[0] - from[0], to[1] - from[1]];
        Self {
            from,
            delta,
            inv_len_sq: (delta[0] * delta[0] + delta[1] * delta[1])
                .max(1e-12)
                .recip(),
            width: half_width,
        }
    }

    fn distance_sq(self, p: Xz) -> f64 {
        let [dx, dz] = self.delta;
        let (x, z) = (p[0] - self.from[0], p[1] - self.from[1]);
        let t = ((x * dx + z * dz) * self.inv_len_sq).clamp(0., 1.);
        (x - t * dx).powi(2) + (z - t * dz).powi(2)
    }

    fn in_chunk(world: &RegionalWorld, c: ChunkCoord) -> Arc<[Self]> {
        let mut axes = Vec::new();
        for span in world.stitched_edge_spans_in_chunk(c) {
            axes.push(Self::new(
                at(span.start),
                at(span.end),
                f64::from(span.half_width),
            ));
        }
        for seg in world.atlas.county_segments_in_chunk(c) {
            axes.push(Self::new(
                at(seg.from),
                at(seg.to),
                f64::from(RoadClass::Local.half_width_metres()),
            ));
        }
        for track in world.rail_segments_in_chunk(c) {
            axes.push(Self::new(at(track.from), at(track.to), 3.));
        }
        let center = at(c.origin()).map(|x| x + 0.5 * f64::from(CHUNK_SIZE - 1));
        for a in world.station_accesses() {
            let station = a.station;
            let [x, z] = at(station.id);
            if (center[0] - x).abs().max((center[1] - z).abs()) > 128. {
                continue;
            }
            axes.push(Self::new(
                at(station.at(-23, 0)),
                at(station.at(23, 0)),
                5.5,
            ));
            axes.push(Self::new(at(a.boarding), at(a.street), 1.10));
        }
        let mut line = |points: &[Xz], hw| {
            axes.extend(points.windows(2).map(|p| Self::new(p[0], p[1], hw)));
        };
        for edge in world.non_grid_road_edges_iter_in_chunk(c) {
            line(&edge.points, f64::from(edge.tier.half_width_m()));
        }
        for approach in world.town_gateways_in_chunk(c) {
            line(&approach.points, f64::from(approach.tier.half_width_m()));
        }
        axes.into()
    }
}

pub(super) struct Cache {
    axes: SharedPlanCache<ChunkCoord, [Axis]>,
    plans: SharedPlanCache<ChunkCoord, Formation>,
    groups: SharedPlanCache<ChunkCoord, Group>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            axes: SharedPlanCache::new(RETAIN_GRADE_CACHE),
            plans: SharedPlanCache::new(RETAIN_GRADE_CACHE),
            groups: SharedPlanCache::new(RETAIN_GRADE_CACHE / 2),
        }
    }
}

impl Cache {
    fn group(&self, world: &RegionalWorld, c: ChunkCoord) -> Arc<Group> {
        let key = Group::cell(c);
        self.groups.get_or_init(key, || {
            Arc::new(Group {
                controls: OnceLock::new(),
                spans: clearance::nearby(world, key),
            })
        })
    }

    /// Continuous across wet channels, where the land sampler deliberately
    /// returns the original riverbed instead.
    pub(super) fn survey(&self, world: &RegionalWorld, p: Point) -> i32 {
        self.group(world, p.chunk()).sample(world.atlas(), p)
    }

    pub(super) fn plan(&self, world: &RegionalWorld, c: ChunkCoord) -> Arc<Formation> {
        self.plans.get_or_init(c, || {
            let centre = at(c.origin()).map(|v| v + 0.5 * f64::from(CHUNK_SIZE));
            let limit = (OUTER + std::f64::consts::FRAC_1_SQRT_2 * f64::from(CHUNK_SIZE)).powi(2);
            let mut axes = Vec::new();
            for z in c.y - 1..=c.y + 1 {
                for x in c.x - 1..=c.x + 1 {
                    let q = ChunkCoord::new(x, z);
                    let src = self.axes.get_or_init(q, || Axis::in_chunk(world, q));
                    for &axis in src.iter() {
                        if axis.distance_sq(centre) <= limit && !axes.contains(&axis) {
                            axes.push(axis);
                        }
                    }
                }
            }
            let group = self.group(world, c);
            Arc::new(Formation {
                axes: axes.into_boxed_slice(),
                group,
            })
        })
    }

    pub(super) fn pre_pad(&self, world: &RegionalWorld, p: Point) -> i32 {
        let natural = world.atlas.base_height_cm(p);
        self.plan(world, p.chunk())
            .sample(&world.atlas, p, natural)
            .height_cm
    }
}

pub(super) struct Formation {
    axes: Box<[Axis]>,
    group: Arc<Group>,
}

/// The pad can reshape its own verge. It must not pull an adjacent
/// carriageway, a rail or a channel bed up to the foundation.
#[derive(Clone, Copy)]
pub(super) struct Grade {
    pub height_cm: i32,
    pad_weight: f64,
}

impl Grade {
    pub(super) fn unprotected(height_cm: i32) -> Self {
        Self {
            height_cm,
            pad_weight: 1.,
        }
    }

    pub(super) fn place(self, target: i32, cap: Option<i32>) -> (i32, Option<i32>) {
        if self.pad_weight >= 1. {
            (target, cap)
        } else {
            let delta = (f64::from(target - self.height_cm) * self.pad_weight).round() as i32;
            (self.height_cm + delta, None)
        }
    }
}

impl Formation {
    pub(super) fn empty(&self) -> bool {
        self.axes.is_empty()
    }

    pub(super) fn sample(&self, atlas: &RegionAtlas, p: Point, natural: i32) -> Grade {
        let mut influence = 0.0_f64;
        let mut clearance = OUTER;
        let point = at(p);
        for &axis in self.axes.iter() {
            let d2 = axis.distance_sq(point);
            if d2 >= OUTER * OUTER {
                continue;
            }
            let d = d2.sqrt();
            let core = (axis.width + SHOULDER).min(OUTER - 1.);
            influence = influence.max((OUTER - d) / (OUTER - core));
            clearance = clearance.min(d - axis.width);
            if clearance <= 1.25 {
                break;
            }
        }
        if influence == 0. {
            return Grade::unprotected(natural);
        }
        if atlas.is_open_water(p) {
            return Grade {
                height_cm: natural,
                pad_weight: 0.,
            };
        }
        let grade = self.group.sample(atlas, p);
        let delta = (f64::from(grade - natural) * smooth(influence)).round() as i32;
        Grade {
            height_cm: natural + delta,
            pad_weight: smooth((clearance - 1.25) / 2.75),
        }
    }
}

#[cfg(test)]
#[path = "formation/tests.rs"]
mod tests;
