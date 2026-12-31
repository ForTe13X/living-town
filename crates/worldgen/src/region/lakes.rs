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
const MACRO_MAX_DETAIL: i32 = 4_800;
const MACRO_SHORE_A: u64 = 0x91d4_72ab_3c18_e055;
const MACRO_SHORE_B: u64 = 0x3b6e_09fc_8142_7d19;
const MACRO_INLAND: u64 = 0xc482_5f1d_6e3a_b907;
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
    pub(crate) fn extent_m(&self) -> i32 {
        self.radius_m + self.radius_m / 4 + 8
    }

    /// Organic perturbed boundary radius in metres at `point`.
    pub fn contains(&self, point: Point) -> bool {
        let d2 = distance_squared(point, self.center);
        let max_r = i64::from(self.extent_m());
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
        if self.radius_m >= 500 {
            let fine = noise(
                self.seed ^ u64::from(self.id).wrapping_mul(0x9e37),
                COVE,
                point,
                (self.radius_m / 5).max(80),
            ) - 128;
            let dx = f64::from(point.x - self.center.x);
            let dy = f64::from(point.y - self.center.y);
            let ang =
                ((self.seed ^ u64::from(self.id)) % 360) as f64 * std::f64::consts::TAU / 360.0;
            let cos_a = ang.cos();
            let sin_a = ang.sin();
            let rx = dx * cos_a - dy * sin_a;
            let ry = dx * sin_a + dy * cos_a;
            let theta = ry.atan2(rx);
            // Natural glacial lobe / dendritic valley-reservoir elongation without hurting bounds.
            let lobe = 0.22 * (2.0 * theta).cos() + 0.09 * (3.0 * theta + 0.7).sin();
            let base = (f64::from(self.radius_m) * (0.86 + lobe)).round() as i32;
            let delta = wobble * self.radius_m / 440 + fine * self.radius_m / 980;
            return (base + delta).clamp(48, self.radius_m + self.radius_m / 4);
        }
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
    pub(super) fractal_macro: bool,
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
            fractal_macro: false,
        };
        lake.area_square_metres = (lake.first_y..lake.last_y)
            .filter_map(|y| lake.shoreline_x(y))
            .map(|shore_x| (EAST_EDGE - shore_x) as u64)
            .sum();
        lake
    }

    /// Opt-in `v8e` (`macro_atlas_v2`) Great Lake basin with seed-varied latitude sweep, smooth
    /// cubic profile interpolation, and 5-octave fBm coastal headlands/bays down to ~250 m detail.
    pub(super) fn eastern_macro_v2(seed: u64) -> Self {
        let lat_shift = (sample(seed, MACRO_SHORE_A, 0, 0) % 72_001) as i32 - 22_000;
        let first_y = (-268_000 + lat_shift).clamp(-288_000, -196_000);
        let bay_phase = (sample(seed, MACRO_SHORE_A, 1, 0) % 1_000) as f64 * 0.006_283_185;
        let widths = std::array::from_fn(|index| {
            let width = WIDTHS[index];
            if width == 0 {
                return 0;
            }
            let t = index as f64 / (WIDTHS.len() - 1) as f64;
            let envelope = (t * std::f64::consts::PI).sin();
            let sweep = ((t * 5.2 + bay_phase).sin() * 9_200.0 * envelope).round() as i32;
            let jitter = (sample(seed, MACRO_SHORE_B, index as i32, 3) % 11_001) as i32 - 5_500;
            (width + sweep + jitter).clamp(4_500, 48_000)
        });
        let mut lake = Self {
            id: 1,
            surface_elevation_m: 177,
            seed,
            first_y,
            last_y: first_y + PROFILE_STEP * (WIDTHS.len() - 1) as i32,
            west_limit: EAST_EDGE
                - widths.iter().max().copied().unwrap_or_default()
                - MACRO_MAX_DETAIL,
            widths,
            area_square_metres: 0,
            fractal_macro: true,
        };
        lake.area_square_metres = (lake.first_y..lake.last_y)
            .step_by(16)
            .filter_map(|y| lake.shoreline_x(y))
            .map(|shore_x| (EAST_EDGE - shore_x) as u64 * 16)
            .sum();
        lake
    }

    #[inline]
    const fn max_detail(&self) -> i32 {
        if self.fractal_macro {
            MACRO_MAX_DETAIL
        } else {
            MAX_DETAIL
        }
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
        let detail = if self.fractal_macro {
            let span = (self.last_y - self.first_y).max(1) as f64;
            let t = (y - self.first_y) as f64 / span;
            let taper = (t * std::f64::consts::PI).sin().clamp(0.0, 1.0);
            let n1 = fbm_1d(self.seed ^ MACRO_SHORE_A, y, 13_500);
            let n2 = fbm_1d(self.seed ^ MACRO_SHORE_B, y, 5_800);
            let n3 = fbm_1d(self.seed ^ COVE, y, 2_400);
            let n4 = fbm_1d(self.seed ^ BANK, y, 950);
            let n5 = fbm_1d(self.seed ^ KETTLE_PERTURB, y, 320);
            let raw = (n1 * 2_450.0 + n2 * 1_250.0 + n3 * 580.0 + n4 * 250.0 + n5 * 95.0) * taper;
            (raw.round() as i32).clamp(
                (-width / 2).max(-MACRO_MAX_DETAIL),
                (width / 2).min(MACRO_MAX_DETAIL),
            )
        } else {
            let broad = noise(self.seed, COVE, Point::new(shore, y), 790) - 128;
            let fine = noise(self.seed, BANK, Point::new(shore, y), 102) - 128;
            (broad * 15 / 16 + fine / 10).clamp(-width / 2, width / 2)
        };
        let shore = shore + detail;
        (shore < EAST_EDGE).then_some(shore)
    }

    pub fn contains(&self, point: Point) -> bool {
        if point.x < self.west_limit || point.x >= EAST_EDGE {
            return false;
        }
        let md = self.max_detail();
        self.profile_x(point.y).is_some_and(|shore| {
            point.x >= shore + md
                || (point.x >= shore - md
                    && self.shoreline_x(point.y).is_some_and(|x| point.x >= x))
        })
    }

    pub(super) fn bank_at(&self, point: Point) -> bool {
        if point.x < self.west_limit - MAX_BANK || point.x >= EAST_EDGE {
            return false;
        }
        let md = self.max_detail();
        self.profile_x(point.y).is_some_and(|shore| {
            (shore - md - MAX_BANK..shore + md).contains(&point.x)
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
        let md = self.max_detail();
        (west - md - COASTAL_RELIEF_WIDTH - margin..=east + md + margin).contains(&p.x)
    }

    /// Conservative overlap with water, bank or the shore grade, inclusive.
    pub(super) fn may_affect_grade(&self, lo: Point, hi: Point) -> bool {
        let margin = SHORE_APRON.max(MAX_BANK);
        hi.x >= self.west_limit - margin
            && hi.y >= self.first_y - margin
            && lo.y < self.last_y + margin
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
                if point.x < outline - self.max_detail() - SHORE_APRON {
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
            .any(|y| east >= self.profile_x(y).unwrap_or(EAST_EDGE) - self.max_detail())
    }

    pub(super) fn keep_point_dry(&self, point: Point, extra_pad: i32) -> Point {
        let shore = if self.fractal_macro {
            self.shoreline_x(point.y)
        } else {
            self.profile_x(point.y)
        };
        let safe_x = shore.unwrap_or(EAST_EDGE) - ROAD_SETBACK - extra_pad;
        Point::new(point.x.min(safe_x), point.y)
    }

    pub(super) fn constrain_road(&self, points: &mut Vec<Point>) {
        let safe_pad = ROAD_SETBACK
            + if self.fractal_macro {
                MACRO_MAX_DETAIL
            } else {
                0
            };
        let keep_dry = |point: Point| {
            let shore = if self.fractal_macro {
                self.shoreline_x(point.y)
            } else {
                self.profile_x(point.y)
            };
            let safe_x = shore.unwrap_or(EAST_EDGE) - ROAD_SETBACK;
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
                && from.x.max(to.x) >= self.west_limit - safe_pad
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
        if self.fractal_macro {
            let u = f64::from(offset % PROFILE_STEP) / f64::from(PROFILE_STEP);
            let w0 = f64::from(self.widths[index.saturating_sub(1)]);
            let w1 = f64::from(self.widths[index]);
            let w2 = f64::from(self.widths[(index + 1).min(WIDTHS.len() - 1)]);
            let w3 = f64::from(self.widths[(index + 2).min(WIDTHS.len() - 1)]);
            let u2 = u * u;
            let u3 = u2 * u;
            // Catmull-Rom cubic interpolation eliminating linear profile creases.
            let width = 0.5
                * ((2.0 * w1)
                    + (-w0 + w2) * u
                    + (2.0 * w0 - 5.0 * w1 + 4.0 * w2 - w3) * u2
                    + (-w0 + 3.0 * w1 - 3.0 * w2 + w3) * u3);
            return Some(EAST_EDGE - width.round().max(0.0) as i32);
        }
        let left = self.widths[index];
        let right = self.widths[index + 1];
        let width = left + (right - left) * (offset % PROFILE_STEP) / PROFILE_STEP;
        Some(EAST_EDGE - width)
    }

    fn profile_rows(&self) -> impl Iterator<Item = i32> + '_ {
        (0..WIDTHS.len()).map(|index| self.first_y + PROFILE_STEP * index as i32)
    }
}

fn fbm_1d(seed: u64, y: i32, wavelength: i32) -> f64 {
    let w = wavelength.max(1);
    let g = y.div_euclid(w);
    let t = f64::from(y.rem_euclid(w)) / f64::from(w);
    let u = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let v =
        |k: i32| ((sample(seed, MACRO_SHORE_A ^ 0x55aa, k, 17) & 0xffff) as f64 / 32_767.5) - 1.0;
    v(g) + (v(g + 1) - v(g)) * u
}

/// Seed 36 distinct northern glacial moraine lakes/kettles and river-valley reservoirs for
/// opt-in `v8e` (`macro_atlas_v2`), avoiding the Great Lake shoreline and extreme map borders.
pub(super) fn seed_macro_inland_lakes(
    seed: u64,
    eastern: &Lake,
    reaches: &[super::RiverReachV2],
    dem_cm: impl Fn(Point) -> i32,
    start_id: u32,
) -> Vec<InlandWaterBody> {
    let mut out = Vec::new();
    let mut next_id = start_id.max(1);
    let mut try_add = |center: Point, radius_m: i32, kind: WaterBodyKind, salt: u64| -> bool {
        if center.x < REGION_MIN_X + 18_000
            || center.x > EAST_EDGE - 18_000
            || center.y < super::REGION_MIN_Y + 18_000
            || center.y > super::REGION_MIN_Y + super::REGION_HEIGHT - 18_000
        {
            return false;
        }
        if eastern.reaches_catchment(center, radius_m + 4_500) {
            return false;
        }
        if out.iter().any(|b: &InlandWaterBody| {
            let gap = i64::from(b.radius_m + radius_m + 6_500);
            distance_squared(b.center, center) < gap * gap
        }) {
            return false;
        }
        let surface_cm = dem_cm(center);
        let depth_cm = 480 + (sample(seed, salt, next_id as i32, 9) % 820) as i32;
        let area_m2 =
            (std::f64::consts::PI * f64::from(radius_m) * f64::from(radius_m) * 0.82) as u64;
        out.push(InlandWaterBody {
            id: next_id,
            kind,
            center,
            radius_m,
            raw_floor_cm: (surface_cm - depth_cm).max(200),
            spill_cm: surface_cm,
            pool_stage_cm: surface_cm.saturating_sub(40).max(200),
            area_m2,
            seed: seed ^ salt ^ u64::from(next_id).wrapping_mul(0x517c_c1b7_2722_0a95),
        });
        next_id += 1;
        true
    };

    // 1. Northern moraine kettle lake cluster (target 18 glacial lakes).
    let mut kettles = 0usize;
    for attempt in 0..240i32 {
        if kettles >= 18 {
            break;
        }
        let h = sample(seed, MACRO_INLAND, attempt, 1);
        let x = REGION_MIN_X + 20_000 + (h % 192_000) as i32;
        let y = super::REGION_MIN_Y + 22_000 + ((h >> 22) % 210_000) as i32;
        let radius_m = 1_150 + ((h >> 44) % 1_950) as i32;
        let kind = if radius_m >= 2_000 {
            WaterBodyKind::InlandLake
        } else {
            WaterBodyKind::GlacialKettle
        };
        if try_add(Point::new(x, y), radius_m, kind, MACRO_INLAND) {
            kettles += 1;
        }
    }

    // 2. Mid- and southern-basin Strahler >= 2 river-valley reservoirs (target 18 lakes).
    let mut candidates: Vec<&super::RiverReachV2> =
        reaches.iter().filter(|r| r.strahler_order >= 2).collect();
    candidates.sort_by_key(|r| {
        (
            std::cmp::Reverse(r.strahler_order),
            sample(
                seed,
                MACRO_INLAND ^ 0x22,
                r.segment.from.x,
                r.segment.from.y,
            ),
        )
    });
    let mut reservoirs = 0usize;
    for (idx, reach) in candidates.iter().enumerate() {
        if reservoirs >= 18 {
            break;
        }
        let mid = Point::new(
            (reach.segment.from.x + reach.segment.to.x) / 2,
            (reach.segment.from.y + reach.segment.to.y) / 2,
        );
        let h = sample(seed, MACRO_INLAND ^ 0x77, idx as i32, mid.x ^ mid.y);
        let radius_m = 1_250 + (h % 1_900) as i32 + i32::from(reach.strahler_order) * 240;
        if try_add(
            mid,
            radius_m,
            WaterBodyKind::InlandLake,
            MACRO_INLAND ^ 0x77,
        ) {
            reservoirs += 1;
        }
    }

    // 3. Fallback wetlands/lakes in central/south lowlands if river count is low.
    let mut total_added = kettles + reservoirs;
    for attempt in 0..160i32 {
        if total_added >= 36 {
            break;
        }
        let h = sample(seed, MACRO_INLAND ^ 0xbb, attempt, 5);
        let x = REGION_MIN_X + 24_000 + (h % 192_000) as i32;
        let y = -80_000 + ((h >> 22) % 340_000) as i32;
        let radius_m = 1_100 + ((h >> 44) % 1_750) as i32;
        if try_add(
            Point::new(x, y),
            radius_m,
            WaterBodyKind::InlandLake,
            MACRO_INLAND ^ 0xbb,
        ) {
            total_added += 1;
        }
    }
    out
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
