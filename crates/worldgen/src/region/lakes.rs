use crate::{Point, geom::distance_squared, landscape::noise, sample};

use super::{REGION_MIN_X, REGION_WIDTH};

const EAST_EDGE: i32 = REGION_MIN_X + REGION_WIDTH;
const PROFILE_STEP: i32 = 6_000;
const WIDTHS: [i32; 15] = [
    0, 6_000, 17_000, 27_000, 32_000, 27_000, 29_000, 34_000, 30_000, 33_000, 30_000, 25_000,
    17_000, 10_000, 0,
];
const MAX_DETAIL: i32 = 132;
const MAX_BANK: i32 = 58;
const SHORE_APRON: i32 = 512;
pub(super) const COASTAL_RELIEF_WIDTH: i32 = 256;
const ROAD_SETBACK: i32 = 1_200;
const PROFILE: u64 = 0x6fa8_1db4_c335_5fb2;
const COVE: u64 = 0xeff2_045d_4604_2187;
const BANK: u64 = 0x135d_7621_4cc7_f8a3;
const KETTLE_PERTURB: u64 = 0x42a9_7b11_90e5_c381;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum WaterBodyKind {
    EasternLake,
    InlandLake,
    GlacialKettle,
    Pond,
    Wetland,
}

/// An inland lake, glacial kettle, pond, or wetland basin derived from priority-flood
/// depression filling and seeded glacial moraines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InlandWaterBody {
    pub id: u32,
    pub kind: WaterBodyKind,
    pub center: Point,
    pub radius_m: i32,
    pub raw_floor_cm: i32,
    pub spill_cm: i32,
    pub pool_stage_cm: i32,
    pub area_m2: u64,
    pub seed: u64,
}

impl InlandWaterBody {
    /// Organic perturbed boundary radius in metres at `point`.
    pub fn contains(&self, point: Point) -> bool {
        let d2 = distance_squared(point, self.center);
        let max_r = i64::from(self.radius_m + self.radius_m / 4 + 8);
        if d2 > max_r * max_r {
            return false;
        }
        let eff_r = self.effective_radius_m(point);
        d2 <= i64::from(eff_r) * i64::from(eff_r)
    }

    /// True in the moist riparian/wetland collar immediately around the open pool.
    pub fn bank_at(&self, point: Point) -> bool {
        if self.contains(point) {
            return false;
        }
        let bank_w = match self.kind {
            WaterBodyKind::InlandLake => 36,
            WaterBodyKind::GlacialKettle => 24,
            WaterBodyKind::Pond => 14,
            WaterBodyKind::Wetland => 42,
            WaterBodyKind::EasternLake => 40,
        };
        let eff_r = self.effective_radius_m(point) + bank_w;
        distance_squared(point, self.center) <= i64::from(eff_r) * i64::from(eff_r)
    }

    pub fn shore_distance(&self, point: Point) -> i32 {
        let dist = distance_squared(point, self.center).isqrt() as i32;
        (dist - self.effective_radius_m(point)).max(0)
    }

    fn effective_radius_m(&self, point: Point) -> i32 {
        let scale = (self.radius_m / 2).max(24);
        let wobble = noise(self.seed ^ u64::from(self.id), KETTLE_PERTURB, point, scale) - 128;
        let delta = wobble * self.radius_m / 640;
        (self.radius_m + delta).max(12)
    }

    /// Smoothly sculpts the ground elevation inside and near the kettle/lake bed.
    pub fn bed_or_bank_cm(&self, point: Point, base_cm: i32) -> i32 {
        let dist = distance_squared(point, self.center).isqrt() as i32;
        let eff_r = self.effective_radius_m(point);
        if dist <= eff_r {
            let t = f64::from(dist) / f64::from(eff_r.max(1));
            let depth_frac = 1.0 - t * t;
            let bed = self.pool_stage_cm as f64
                - depth_frac * f64::from((self.pool_stage_cm - self.raw_floor_cm).max(80));
            return (bed.round() as i32).min(self.pool_stage_cm);
        }
        let apron = (self.radius_m / 2).clamp(24, 180);
        if dist < eff_r + apron {
            let t = f64::from(dist - eff_r) / f64::from(apron);
            let smooth = t * t * (3.0 - 2.0 * t);
            let target_shore = self.pool_stage_cm + 60;
            return (f64::from(target_shore) + (f64::from(base_cm - target_shore)) * smooth).round()
                as i32;
        }
        base_cm
    }
}

/// A connected body of water extending to the region's east boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lake {
    pub id: u32,
    pub surface_elevation_m: u16,
    pub(super) seed: u64,
    pub(super) first_y: i32,
    pub(super) last_y: i32,
    pub(super) west_limit: i32,
    pub(super) widths: [i32; WIDTHS.len()],
    pub(super) area_square_metres: u64,
}

/// A camera position on the dry bank and a nearby water reference on its east.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShoreSite {
    pub lake_id: u32,
    pub dry: Point,
    pub water: Point,
}

impl Lake {
    pub(super) fn eastern(seed: u64) -> Self {
        let first_y = -244_000 + (sample(seed, PROFILE, 0, 0) % 12_001) as i32 - 6_000;
        let widths = std::array::from_fn(|index| {
            let width = WIDTHS[index];
            if width == 0 {
                return 0;
            }
            let adjustment = (sample(seed, PROFILE, index as i32, 1) % 6_401) as i32 - 3_200;
            width + adjustment
        });
        let mut lake = Self {
            id: 1,
            surface_elevation_m: 177,
            seed,
            first_y,
            last_y: first_y + PROFILE_STEP * (WIDTHS.len() - 1) as i32,
            west_limit: EAST_EDGE - widths.iter().max().copied().unwrap_or_default() - MAX_DETAIL,
            widths,
            area_square_metres: 0,
        };
        lake.area_square_metres = (lake.first_y..lake.last_y)
            .filter_map(|y| lake.shoreline_x(y))
            .map(|shore_x| (EAST_EDGE - shore_x) as u64)
            .sum();
        lake
    }

    /// The enclosing rectangle, with an exclusive east and south limit.
    pub const fn bounds(&self) -> (Point, Point) {
        (
            Point::new(self.west_limit, self.first_y),
            Point::new(EAST_EDGE, self.last_y),
        )
    }

    /// Exact count of water tiles at the atlas's one metre resolution.
    pub const fn area_square_metres(&self) -> u64 {
        self.area_square_metres
    }

    /// The first water tile from the west on a row that intersects this lake.
    pub fn shoreline_x(&self, y: i32) -> Option<i32> {
        let shore = self.profile_x(y)?;
        let width = EAST_EDGE - shore;
        let broad = noise(self.seed, COVE, Point::new(shore, y), 790) - 128;
        let fine = noise(self.seed, BANK, Point::new(shore, y), 102) - 128;
        let detail = (broad * 15 / 16 + fine / 10).clamp(-width / 2, width / 2);
        let shore = shore + detail;
        (shore < EAST_EDGE).then_some(shore)
    }

    pub fn contains(&self, point: Point) -> bool {
        if point.x < self.west_limit || point.x >= EAST_EDGE {
            return false;
        }
        self.profile_x(point.y).is_some_and(|shore| {
            point.x >= shore + MAX_DETAIL
                || (point.x >= shore - MAX_DETAIL
                    && self.shoreline_x(point.y).is_some_and(|x| point.x >= x))
        })
    }

    pub(super) fn bank_at(&self, point: Point) -> bool {
        if point.x < self.west_limit - MAX_BANK || point.x >= EAST_EDGE {
            return false;
        }
        self.profile_x(point.y).is_some_and(|shore| {
            (shore - MAX_DETAIL - MAX_BANK..shore + MAX_DETAIL).contains(&point.x)
                && self.shoreline_x(point.y).is_some_and(|x| {
                    let bank = 16 + (MAX_BANK - 16) * noise(self.seed, BANK, point, 400) / 255;
                    (1..=bank).contains(&(x - point.x))
                })
        })
    }

    pub(super) fn coast_near(&self, p: Point, margin: i32) -> bool {
        if p.x < self.west_limit - COASTAL_RELIEF_WIDTH - margin
            || p.x >= EAST_EDGE + margin
            || !(self.first_y - COASTAL_RELIEF_WIDTH - margin
                ..self.last_y + COASTAL_RELIEF_WIDTH + margin)
                .contains(&p.y)
        {
            return false;
        }
        // The profile is piecewise linear. Include both bracketing rows and
        // any intervening profile knot before applying the outline detail.
        let lo = (p.y - margin).clamp(self.first_y, self.last_y - 1);
        let hi = (p.y + margin).clamp(self.first_y, self.last_y - 1);
        let begin = (lo - self.first_y).div_euclid(PROFILE_STEP) + 1;
        let end = (hi - self.first_y).div_euclid(PROFILE_STEP);
        let (mut west, mut east) = (EAST_EDGE, self.west_limit);
        for y in [lo, hi]
            .into_iter()
            .chain((begin..=end).map(|i| self.first_y + i * PROFILE_STEP))
        {
            let line = self.profile_x(y).unwrap_or(EAST_EDGE);
            west = west.min(line);
            east = east.max(line);
        }
        (west - MAX_DETAIL - COASTAL_RELIEF_WIDTH - margin..=east + MAX_DETAIL + margin)
            .contains(&p.x)
    }

    pub(super) fn shore_distance(&self, point: Point) -> i32 {
        if point.x < self.west_limit - SHORE_APRON
            || !(self.first_y - SHORE_APRON..self.last_y + SHORE_APRON).contains(&point.y)
        {
            return SHORE_APRON;
        }
        let first_wet = self.first_y + (PROFILE_STEP + self.widths[1] - 1) / self.widths[1];
        let nearest_row = point.y.clamp(first_wet, self.last_y - 1);
        (nearest_row - 1..=nearest_row + 1)
            .filter_map(|y| {
                let outline = self.profile_x(y)?;
                if point.x < outline - MAX_DETAIL - SHORE_APRON {
                    return None;
                }
                let shore = self.shoreline_x(y)?;
                Some((y - point.y).abs().max(shore - point.x))
            })
            .min()
            .unwrap_or(SHORE_APRON)
    }

    pub(super) fn grade_shore(&self, point: Point, original: u16) -> u16 {
        let distance = self.shore_distance(point);
        if distance >= SHORE_APRON {
            return original;
        }
        // A dry tile touching water horizontally or vertically is a metre
        // above the pool. Return to the local grade inland and at both tips.
        let bank = i32::from(self.surface_elevation_m) + 1;
        let rise = i32::from(original) - bank;
        (bank + rise * (distance.max(1) - 1) / (SHORE_APRON - 1)) as u16
    }

    pub(super) fn bank_relief(&self, point: Point, upland: u16) -> Option<f32> {
        let distance = self.shore_distance(point);
        if distance >= COASTAL_RELIEF_WIDTH || self.contains(point) {
            return None;
        }
        let distance_m = distance.max(1) as f32;
        let rise = f32::from(upland) - f32::from(self.surface_elevation_m) - 1.0;
        let atlas_grade = 1.0 + rise * (distance_m - 1.0) / (SHORE_APRON - 1) as f32;
        // Gentle beach into the shared pool plane. Return into the existing
        // inland foundations through a smooth outer shoulder.
        let blend = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let beach = blend(distance_m / 10.0);
        let inland = blend((COASTAL_RELIEF_WIDTH as f32 - distance_m) / 128.0);
        Some(atlas_grade.max(0.0) * beach * inland)
    }

    /// Conservative square enclosing the district circle and the dry setback.
    pub(super) fn reaches_catchment(&self, center: Point, radius: i32) -> bool {
        let north = (center.y - radius).max(self.first_y);
        let south = (center.y + radius).min(self.last_y - 1);
        let east = center.x + radius;
        if north > south || east < self.west_limit {
            return false;
        }
        [north, south]
            .into_iter()
            .chain(
                self.profile_rows()
                    .filter(|&y| (north..=south).contains(&y)),
            )
            .any(|y| east >= self.profile_x(y).unwrap_or(EAST_EDGE) - MAX_DETAIL)
    }

    pub(super) fn constrain_road(&self, points: &mut Vec<Point>) {
        let keep_dry = |point: Point| {
            let safe_x = self.profile_x(point.y).unwrap_or(EAST_EDGE) - ROAD_SETBACK;
            Point::new(point.x.min(safe_x), point.y)
        };
        let mut routed = Vec::with_capacity(points.len());
        routed.push(keep_dry(points[0]));
        for pair in points.windows(2) {
            let [from, to] = [pair[0], pair[1]];
            let north = from.y.min(to.y);
            let south = from.y.max(to.y);
            if south > self.first_y
                && north < self.last_y
                && from.x.max(to.x) >= self.west_limit - ROAD_SETBACK
            {
                let indices = 0..WIDTHS.len();
                let breaks = indices
                    .map(|index| {
                        let index = if from.y <= to.y {
                            index
                        } else {
                            WIDTHS.len() - 1 - index
                        };
                        self.first_y + PROFILE_STEP * index as i32
                    })
                    .filter(|&y| north < y && y < south)
                    .map(|y| {
                        let dx = i64::from(to.x - from.x) * i64::from(y - from.y);
                        let x = from.x + (dx / i64::from(to.y - from.y)) as i32;
                        Point::new(x, y)
                    });
                if keep_dry(from) != from
                    || keep_dry(to) != to
                    || breaks.clone().any(|point| keep_dry(point) != point)
                {
                    routed.extend(breaks.map(keep_dry));
                }
            }
            routed.push(keep_dry(to));
        }
        routed.dedup();
        *points = routed;
    }

    pub(super) fn shore_sites(&self) -> impl Iterator<Item = ShoreSite> + '_ {
        [3, 7, 11].into_iter().filter_map(move |knot| {
            let y = self.first_y + PROFILE_STEP * knot + PROFILE_STEP / 2;
            let x = self.shoreline_x(y)?;
            Some(ShoreSite {
                lake_id: self.id,
                dry: Point::new(x - 12, y),
                water: Point::new(x + 24, y),
            })
        })
    }

    fn profile_x(&self, y: i32) -> Option<i32> {
        if !(self.first_y..self.last_y).contains(&y) {
            return None;
        }
        let offset = y - self.first_y;
        let index = (offset / PROFILE_STEP) as usize;
        let left = self.widths[index];
        let right = self.widths[index + 1];
        let width = left + (right - left) * (offset % PROFILE_STEP) / PROFILE_STEP;
        Some(EAST_EDGE - width)
    }

    fn profile_rows(&self) -> impl Iterator<Item = i32> + '_ {
        (0..WIDTHS.len()).map(|index| self.first_y + PROFILE_STEP * index as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_coastal_roads_bend_at_profile_breaks() {
        for seed in [42, 731, 20261117] {
            let lake = Lake::eastern(seed);
            let (northwest, southeast) = lake.bounds();
            let north = Point::new(southeast.x - 2_000, northwest.y - 2_000);
            let south = Point::new(southeast.x - 2_000, southeast.y + 2_000);
            assert!(lake.contains(Point::new(north.x, (north.y + south.y) / 2)));

            for (from, to) in [(north, south), (south, north)] {
                let mut points = vec![from, to];
                lake.constrain_road(&mut points);
                assert_eq!(points.first(), Some(&from));
                assert_eq!(points.last(), Some(&to));
                assert!(points.len() > 2);
                for pair in points.windows(2) {
                    let [a, b] = [pair[0], pair[1]];
                    for y in a.y.min(b.y)..=a.y.max(b.y) {
                        let x = a.x
                            + (i64::from(b.x - a.x) * i64::from(y - a.y) / i64::from(b.y - a.y))
                                as i32;
                        assert!(!lake.contains(Point::new(x + 10, y)));
                    }
                }
            }
        }
    }
}
