//! A shared, terrain-conforming cross section for ordinary town streets.
//!
//! Signed fields are sampled on the exact half-metre lattice and NW–SE
//! diagonals used by TerrainSurface. Minima join road capsules *before*
//! pavement is cut. The visual mesh, crossings and standing height then
//! use the same linear interpolation, including at signed chunk boundaries.
mod faces;
mod paint;
#[cfg(test)]
mod tests;

use crate::regional::{
    RegionalWorld, RoadTier,
    nav_topology::{
        CrosswalkZone2D, NON_GRID_ROAD_SURFACE_OFFSET_M as ROAD_Y,
        NON_GRID_SIDEWALK_SURFACE_OFFSET_M as WALK_Y,
    },
    road_tier_walk_width_m,
};
use crate::{CHUNK_SIZE, ChunkCoord, OrientedBox, Point};
use std::sync::Arc;

const CELLS: usize = CHUNK_SIZE as usize * 2;
const STRIDE: usize = CELLS + 1;
const HALF: f32 = 0.5;
const HIGH: f32 = CHUNK_SIZE as f32 - HALF;
const CURB_WIDTH: f32 = 0.16;
const GUTTER_WIDTH: f32 = 0.20;
const FAR: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PavingKind {
    Asphalt,
    Alley,
    Gutter,
    Curb,
    Sidewalk,
    Edge,
    CenterLine,
    BikeLane,
    Crossing,
    SlabJoint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetContact {
    pub kind: PavingKind,
    /// Height above the triangulated ground at this exact position.
    pub height_m: f32,
    /// Radius of the motor lane available around this point, capped at
    /// two metres. Pedestrian surfaces and alleys have no motor margin.
    pub motor_margin_m: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PavingVertex {
    pub x: f32,
    pub z: f32,
    pub height_m: f32,
}

#[derive(Clone, Copy, Debug)]
struct Profile {
    /// Signed distance to the union of all travelled surfaces.
    lane: f32,
    /// Signed distance to non-alley roads only.
    main: f32,
    /// Outside edge of the pedestrian apron.
    apron: f32,
    /// Positive outside reserved structures.
    clear: f32,
    /// Fraction of full curb height at a pedestrian ramp.
    rise: f32,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            lane: FAR,
            main: FAR,
            apron: FAR,
            clear: FAR,
            rise: 1.0,
        }
    }
}

impl Profile {
    fn mix(self, other: Self, t: f32) -> Self {
        let lerp = |a, b| a + (b - a) * t;
        Self {
            lane: lerp(self.lane, other.lane),
            main: lerp(self.main, other.main),
            apron: lerp(self.apron, other.apron),
            clear: lerp(self.clear, other.clear),
            rise: lerp(self.rise, other.rise),
        }
    }

    fn curb(self) -> f32 {
        self.lane - CURB_WIDTH * self.rise
    }

    fn walk_height(self) -> f32 {
        let rise = (self.lane / CURB_WIDTH).clamp(0.0, self.rise.max(0.0));
        if rise >= 1.0 {
            WALK_Y
        } else {
            ROAD_Y + (WALK_Y - ROAD_Y) * rise
        }
    }

    fn contact(self) -> Option<StreetContact> {
        if self.clear < 0.0 {
            return None;
        }
        let (kind, height_m) = if self.lane <= 0.0 {
            let kind = if self.main > 0.0 {
                PavingKind::Alley
            } else if self.lane >= -GUTTER_WIDTH {
                PavingKind::Gutter
            } else {
                PavingKind::Asphalt
            };
            (kind, ROAD_Y)
        } else if self.apron <= 0.0 {
            (
                if self.curb() < 0.0 {
                    PavingKind::Curb
                } else {
                    PavingKind::Sidewalk
                },
                self.walk_height(),
            )
        } else {
            return None;
        };
        let motor_margin_m = (-self.main).min(self.clear).clamp(0., FAR);
        Some(StreetContact {
            kind,
            height_m,
            motor_margin_m,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Span {
    edge: (u32, usize),
    tier: RoadTier,
    has_cycle_lane: bool,
    start: [f64; 2],
    tangent: [f64; 2],
    length: f64,
    chainage: f64,
    /// The highway continues through this section. Do not wrap a
    /// semicircular sidewalk around the end of a live carriageway.
    open_start: bool,
}

impl Span {
    fn new(
        edge: (u32, usize),
        tier: RoadTier,
        has_cycle_lane: bool,
        a: [f64; 2],
        b: [f64; 2],
        chainage: f64,
    ) -> Option<Self> {
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let length = dx.hypot(dz);
        (length > 1e-5).then(|| Self {
            edge,
            tier,
            has_cycle_lane,
            start: a,
            tangent: [dx / length, dz / length],
            length,
            chainage,
            open_start: false,
        })
    }

    fn hw(self) -> f64 {
        f64::from(self.tier.half_width_m())
    }

    fn along(self, x: f64, z: f64) -> f64 {
        (x - self.start[0]) * self.tangent[0] + (z - self.start[1]) * self.tangent[1]
    }

    fn distance(self, x: f64, z: f64) -> f64 {
        let t = self.along(x, z).clamp(0., self.length);
        let dx = x - self.start[0] - self.tangent[0] * t;
        let dz = z - self.start[1] - self.tangent[1] * t;
        (dx * dx + dz * dz).sqrt() - self.hw()
    }
}

#[derive(Clone, Copy)]
struct Reservation {
    shape: OrientedBox,
    sin: f64,
    cos: f64,
}

impl Reservation {
    fn new(shape: OrientedBox) -> Self {
        let (sin, cos) = shape.angle_rad.sin_cos();
        Self { shape, sin, cos }
    }

    fn clearance(self, x: f64, z: f64) -> f64 {
        let dx = x - self.shape.center[0];
        let dz = z - self.shape.center[1];
        let u = (dx * self.cos + dz * self.sin).abs() - self.shape.half_extents[0];
        let v = (dz * self.cos - dx * self.sin).abs() - self.shape.half_extents[1];
        u.max(v)
    }
}

#[derive(Default, Debug)]
pub struct StreetSurface {
    origin: [f64; 2],
    profiles: Box<[Profile]>,
    spans: Vec<Span>,
    crossings: Vec<CrosswalkZone2D>,
}

impl RegionalWorld {
    pub fn street_surface(&self, coord: ChunkCoord, pinned: Option<Point>) -> Arc<StreetSurface> {
        self.street_cache.surfaces.get_or_init((coord, pinned), || {
            Arc::new(StreetSurface::build(self, coord, pinned))
        })
    }

    /// Standing height and material at a continuous world coordinate.
    pub fn street_contact(&self, x: f64, z: f64, pinned: Option<Point>) -> Option<StreetContact> {
        if !self.features().non_grid_towns {
            return None;
        }
        let coord = crate::regional::contact_chunk(x, z);
        let surface = self.street_surface(coord, pinned);
        surface.contact_local(
            (x - surface.origin[0]) as f32,
            (z - surface.origin[1]) as f32,
        )
    }
}

impl StreetSurface {
    /// Clearance from the continuous carriageway for fitting adjoining
    /// park paths, thresholds and outdoor fixtures.
    pub fn near_lane(&self, x: f64, z: f64, padding: f64) -> bool {
        self.spans.iter().any(|span| span.distance(x, z) < padding)
    }

    fn build(region: &RegionalWorld, coord: ChunkCoord, pinned: Option<Point>) -> Self {
        let o = coord.origin();
        let origin = [f64::from(o.x), f64::from(o.y)];
        let mut s = Self {
            origin,
            ..Self::default()
        };
        if !region.features().non_grid_towns {
            return s;
        }
        let mid = f64::from(CHUNK_SIZE - 1) * 0.5;
        let cx = origin[0] + mid;
        let cz = origin[1] + mid;
        let radius = f64::from(CHUNK_SIZE) * std::f64::consts::FRAC_1_SQRT_2;
        let mut seen = rustc_hash::FxHashSet::default();
        let mut collect = |key, tier, cycle, points: &[[f64; 2]], gateway: bool| {
            if !seen.insert(key) {
                return;
            }
            let mut along = 0.;
            for pair in points.windows(2) {
                if let Some(mut span) = Span::new(key, tier, cycle, pair[0], pair[1], along) {
                    span.open_start = gateway && along == 0.;
                    along += span.length;
                    // Several regional links may share their final turn.
                    if span.distance(cx, cz) <= radius + 4.5
                        && (!gateway
                            || !s.spans.iter().any(|prev| {
                                prev.tier == span.tier
                                    && prev.start == span.start
                                    && prev.tangent == span.tangent
                                    && prev.length == span.length
                            }))
                    {
                        s.spans.push(span);
                    }
                }
            }
        };
        for dz in -1..=1 {
            for dx in -1..=1 {
                let near = ChunkCoord::new(coord.x + dx, coord.y + dz);
                for (town, edge) in region.non_grid_towns.addressed_edges_in_chunk(near) {
                    collect(
                        (town, edge.id),
                        edge.tier,
                        edge.has_bike_lane,
                        &edge.points,
                        false,
                    );
                }
            }
        }
        for approach in region.town_gateways_in_chunk(coord) {
            collect(approach.key(), approach.tier, false, &approach.points, true);
        }
        if s.spans.is_empty() {
            return s;
        }
        let mut reservations = Vec::new();
        let mut reserve = |shape| {
            let r = Reservation::new(shape);
            if r.clearance(cx, cz) <= radius + 2.0 {
                reservations.push(r);
            }
        };
        for &shape in region.street_exclusions(coord, pinned).iter() {
            reserve(shape);
        }
        let mut buildings = rustc_hash::FxHashSet::default();
        for dz in -1..=1 {
            for dx in -1..=1 {
                for b in region.solid_non_grid_buildings_in_chunk(
                    ChunkCoord::new(coord.x + dx, coord.y + dz),
                    pinned,
                ) {
                    if buildings.insert(b.id) {
                        reserve(b.obb);
                    }
                }
            }
        }
        s.crossings = super::nav_topology::crosswalks_with_margin(region, coord, pinned, 4.);
        s.sample_profiles(&reservations);
        s
    }

    fn sample_profiles(&mut self, reservations: &[Reservation]) {
        let mut nodes = vec![Profile::default(); STRIDE * STRIDE];
        for (index, p) in nodes.iter_mut().enumerate() {
            let x = self.origin[0] + (index % STRIDE) as f64 * 0.5 - 0.5;
            let z = self.origin[1] + (index / STRIDE) as f64 * 0.5 - 0.5;
            for span in &self.spans {
                let d = span.distance(x, z) as f32;
                let cap = if span.open_start {
                    -span.along(x, z) as f32
                } else {
                    f32::NEG_INFINITY
                };
                p.lane = p.lane.min(d.max(cap));
                if span.tier != RoadTier::Alley {
                    p.main = p.main.min(d.max(cap));
                    p.apron = p
                        .apron
                        .min((d - road_tier_walk_width_m(span.tier) as f32).max(cap));
                }
            }
            for reserve in reservations {
                p.clear = p.clear.min(reserve.clearance(x, z) as f32);
            }
            // Lower the full marked width of each curb and run the ramp
            // back into the sidewalk. The same ramp supports shoes and wheels.
            for cw in &self.crossings {
                let dx = x - cw.center[0];
                let dz = z - cw.center[1];
                let along = (dx * cw.along_dir[0] + dz * cw.along_dir[1]).abs();
                let across = (dx * cw.across_dir[0] + dz * cw.across_dir[1]).abs();
                let apron = (along - cw.half_depth_along_m)
                    .max(across - cw.half_width_across_m - 1.7)
                    .max(0.0);
                let rise = (apron as f32 / 0.8 + (p.lane - 0.25) / 1.2).clamp(0., 1.);
                p.rise = p.rise.min(rise);
            }
        }
        self.profiles = nodes.into_boxed_slice();
    }

    pub fn contact_local(&self, x: f32, z: f32) -> Option<StreetContact> {
        if self.profiles.is_empty() || !(-HALF..=HIGH).contains(&x) || !(-HALF..=HIGH).contains(&z)
        {
            return None;
        }
        let axis = |p: f32| {
            let scaled = (p + HALF) * 2.;
            let index = (scaled as usize).min(CELLS - 1);
            (index, scaled - index as f32)
        };
        let (i, u) = axis(x);
        let (j, v) = axis(z);
        let index = j * STRIDE + i;
        let nw = self.profiles[index];
        let se = self.profiles[index + STRIDE + 1];
        let (side, along, across) = if u >= v {
            (self.profiles[index + 1], u, v)
        } else {
            (self.profiles[index + STRIDE], v, u)
        };
        if along == 0. {
            nw.contact()
        } else {
            nw.mix(side.mix(se, across / along), along).contact()
        }
    }
}
