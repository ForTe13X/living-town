//! Vertical datums and outward clearance for buildings sharing a street.
//! A party-wall bit can hide a whole side of a distant mass. It cannot say
//! whether a ground-floor canopy or a particular window fits below a shorter
//! neighbour's eaves.

use super::NonGridBuilding;
use crate::{
    Point,
    regional::{OrientedBox, ParcelUse, RegionalWorld},
};

pub const PLINTH_RISE: f32 = 0.24;
pub const FLOOR_BUILDUP: f32 = 0.04;
const REACH: f64 = 2.0;

impl NonGridBuilding {
    /// Common floor-to-floor pitch for shell, cutaway, actors and lights.
    pub fn storey_height_m(&self) -> f32 {
        let datum = f32::from(self.identity.block_datum_cm) * 0.01;
        let pitch = match self.use_kind {
            ParcelUse::Residential => (datum - 0.12).clamp(2.65, 2.95),
            ParcelUse::Commercial => (datum + 0.16).clamp(2.92, 3.22),
            ParcelUse::Civic => (datum + 0.42).clamp(3.18, 3.48),
            ParcelUse::Industrial => (datum + 0.62).clamp(3.30, 3.85),
            ParcelUse::PocketPark => return 0.,
        };
        let jitter = (((self.style_hash >> 19) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
        let ceiling = if self.use_kind == ParcelUse::Industrial {
            3.95
        } else {
            3.30
        };
        (pitch + jitter).clamp(2.62, ceiling)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TownSection {
    pub low: f32,
    pub high: f32,
    pub rise: f32,
    pub levels: u8,
}

impl TownSection {
    pub(crate) fn survey(world: &RegionalWorld, b: &NonGridBuilding) -> Self {
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for [x, z] in b.sample_points() {
            let y = world.terrain_y_at(x, z);
            low = low.min(y);
            high = high.max(y);
        }
        // A common street landing needs one finish height. Survey
        // foundations directly; asking town_section for a neighbour
        // here would re-enter the same lazy section cache.
        for &id in world.non_grid_towns.common_entry(b.approach_world) {
            if id != b.id
                && let Some(other) = world.non_grid_towns.building_by_id(id)
            {
                for [x, z] in other.sample_points() {
                    high = high.max(world.terrain_y_at(x, z));
                }
            }
        }
        Self {
            low,
            high,
            rise: b.storey_height_m(),
            levels: b.storeys.max(1),
        }
    }

    pub fn slab(self, level: i8) -> f32 {
        self.high + PLINTH_RISE + f32::from(level.max(0)) * self.rise
    }

    pub fn finish(self, level: i8) -> f32 {
        self.slab(level) + FLOOR_BUILDUP
    }

    pub fn eaves(self) -> f32 {
        self.high + PLINTH_RISE + f32::from(self.levels) * self.rise
    }
}

#[derive(Clone, Copy, Debug)]
struct Neighbour {
    obb: OrientedBox,
    roof: f32,
}

/// Survey the small local set of neighbouring footprints once. A facade
/// may be in a wing, setback or podium instead of on the property line.
#[derive(Debug, Default)]
pub struct TownEnvelope {
    neighbours: Vec<Neighbour>,
}

impl TownEnvelope {
    pub(crate) fn survey(
        world: &RegionalWorld,
        b: &NonGridBuilding,
        pinned: Option<Point>,
    ) -> Self {
        let mut neighbours = Vec::new();
        let [x, z] = b.obb.center;
        let [w, d] = b.obb.half_extents;
        let radius = (w.hypot(d) + REACH + 2.).ceil() as i32;
        let centre = Point::new(x.round() as i32, z.round() as i32);
        world
            .non_grid_towns
            .for_each_building_near(centre, radius, |other| {
                if other.id == b.id
                    || other.use_kind == ParcelUse::PocketPark
                    || !crate::obb_overlaps_sat(b.obb, other.obb, REACH + 0.4)
                    || pinned.is_some_and(|id| world.non_grid_building_overlaps_legacy(other, id))
                {
                    return;
                }
                let section = world.town_section(other);
                for band in other.structure().bands() {
                    // Each setback exposes the part of its neighbour above
                    // the lower ledge. Include the height of the parapet.
                    for slab in band.plate.slabs() {
                        neighbours.push(Neighbour {
                            obb: other.survey_box(slab),
                            roof: section.slab(band.end as i8) + 0.75,
                        });
                    }
                }
            });
        Self { neighbours }
    }

    /// The origin lies on the outer face. Positive offsets run to the
    /// builder's right when facing outward (local +X with outward +Z).
    pub fn facade(&self, origin: [f64; 2], outward: [f64; 2]) -> Facade<'_> {
        let [x, z] = outward;
        debug_assert!((x * x + z * z - 1.).abs() < 0.001);
        Facade {
            origin,
            outward,
            angle: (-x).atan2(z),
            neighbours: &self.neighbours,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Facade<'a> {
    origin: [f64; 2],
    outward: [f64; 2],
    angle: f64,
    neighbours: &'a [Neighbour],
}

impl Facade<'_> {
    /// Can this bay project into the space in front of the wall? Vertical
    /// limits use absolute elevations so a sloping block works both ways.
    pub fn clear(self, along_m: f32, half_run_m: f32, depth_m: f32, bottom_y: f32) -> bool {
        debug_assert!(depth_m > 0. && f64::from(depth_m) <= REACH && half_run_m > 0.);
        let [x, z] = self.outward;
        let half = f64::from(depth_m) * 0.5;
        let u = f64::from(along_m);
        let bay = OrientedBox {
            center: [
                self.origin[0] + z * u + x * half,
                self.origin[1] - x * u + z * half,
            ],
            half_extents: [f64::from(half_run_m), half],
            angle_rad: self.angle,
        };
        self.neighbours
            .iter()
            .all(|n| bottom_y > n.roof || !crate::obb_overlaps_sat(bay, n.obb, 0.025))
    }
}

#[cfg(test)]
mod tests;
