//! v18 Real-Geology Geomorphology, 3D Lithology, Orographic Rain-Shadow & Whittaker Biomes (`--geology-v3`).
//!
//! Synthesizes physically grounded Earth landforms across the `240 × 600 km` regional domain
//! (`0 .. 2,400 m` vertical relief) without disturbing the frozen `v215` baseline (`atlas-42-v215.bin`):
//! - **Tectonic Cordillera & Alpine Peaks (`1,750–2,380 m`):** Anisotropic fold-and-thrust mountain
//!   spine with pyramidal peaks, glacial cirques/arêtes, and exposed granitic cliffs.
//! - **3D Tilted Lithological Strata:** Alternating hard (`Granite`, `Basalt`, `Sandstone`,
//!   `Limestone`) and soft (`Shale`, `Alluvium`) beds that weather differentially into stepped
//!   canyon benches, mesas, and cliff ledges.
//! - **Upwind Orographic Lift & Rain-Shadow Desert:** Westerly maritime moisture precipitates on
//!   windward conifer slopes and drops sharply across the leeward divide, carving genuine golden
//!   erg sand-dune deserts and terracotta redrock badlands.
//! - **Fluvial Incision & Talus Repose:** Terraced mountain river gorges and angle-of-repose scree
//!   aprons along steep flanks.
//! - **10 Live Whittaker Biomes** mapped directly from elevation lapse rate (`-6.5 °C/km`),
//!   orographic moisture, and slope aspect.

use crate::Point;

use super::{REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, smooth_noise_01};

pub const GEOLOGY_V3_MAX_CM: i32 = 240_000;

const SALT_CORDILLERA: u64 = 0x91A4_3310_7E01;
const SALT_WARP_X: u64 = 0x4C22_9981_0A31;
const SALT_WARP_Y: u64 = 0x5D33_AA92_1B42;
const SALT_STRATA: u64 = 0x7712_B804_CC53;
const SALT_CANYON: u64 = 0x33F1_6620_DD64;
const SALT_DUNES: u64 = 0x88E2_4419_EE75;
const SALT_CIRQUE: u64 = 0x62C9_1107_FF86;
const SALT_MOIST_VAR: u64 = 0x19B5_7734_AA97;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LithologyKind {
    Granite,
    Basalt,
    Limestone,
    Sandstone,
    Shale,
    Alluvium,
}

impl LithologyKind {
    /// Dimensionless erodibility coefficient `k_e` (lower = harder cliff-forming caprock).
    pub const fn erodibility(self) -> f32 {
        match self {
            Self::Granite => 0.15,
            Self::Basalt => 0.22,
            Self::Limestone => 0.34,
            Self::Sandstone => 0.40,
            Self::Shale => 0.82,
            Self::Alluvium => 0.94,
        }
    }

    /// Physical critical angle of repose (degrees) governing talus/scree stability.
    pub const fn angle_of_repose_deg(self) -> f32 {
        match self {
            Self::Granite => 58.0,
            Self::Basalt => 54.0,
            Self::Limestone => 48.0,
            Self::Sandstone => 46.0,
            Self::Shale => 30.0,
            Self::Alluvium => 28.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WhittakerBiome {
    AlpineGlacier,
    SubalpineConifer,
    MontanePine,
    TemperateBroadleaf,
    RiparianBottomland,
    PrairieSavanna,
    AridSteppe,
    SandDesert,
    RedrockBadlands,
    CoastalHeath,
}

impl WhittakerBiome {
    pub const fn id(self) -> &'static str {
        match self {
            Self::AlpineGlacier => "alpine_glacier",
            Self::SubalpineConifer => "subalpine_conifer",
            Self::MontanePine => "montane_pine",
            Self::TemperateBroadleaf => "temperate_broadleaf",
            Self::RiparianBottomland => "riparian_bottomland",
            Self::PrairieSavanna => "prairie_savanna",
            Self::AridSteppe => "arid_steppe",
            Self::SandDesert => "sand_desert",
            Self::RedrockBadlands => "redrock_badlands",
            Self::CoastalHeath => "coastal_heath",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum GeologyShowcaseKind {
    AlpinePeak,
    DesertBadlands,
    RiverCanyon,
    ConiferForest,
}

#[derive(Clone, Copy, Debug)]
pub struct GeologySample {
    pub elevation_m: f32,
    pub lithology: LithologyKind,
    pub strata_band: f32,
    pub talus_factor: f32,
    pub rain_shadow: f32,
    pub temperature_c: f32,
    pub moisture_01: f32,
    pub canyon_depth_m: f32,
    pub biome: WhittakerBiome,
}

#[inline]
fn ridged(n: f64) -> f64 {
    let r = 1.0 - (2.0 * n - 1.0).abs();
    r * r
}

#[inline]
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Centerline X coordinate (metres) of the main NW->SE Alpine Cordillera divide at world `y`.
#[inline]
fn cordillera_spine_x(seed: u64, y: i32) -> f64 {
    let lat = (f64::from(y - REGION_MIN_Y) / f64::from(REGION_HEIGHT)).clamp(0.0, 1.0);
    let meander = (smooth_noise_01(seed, SALT_WARP_X, Point::new(0, y), 140_000) - 0.5) * 44_000.0;
    // Spine sweeps gently from west-central in the north toward east-central in the south.
    -24_000.0 + lat * 38_000.0 + meander
}

/// Evaluates the full physically-grounded `geology_v3` geomorphology & Whittaker climate state
/// at any regional world coordinate `point` (1 unit = 1 metre).
pub fn sample_geology(seed: u64, point: Point) -> GeologySample {
    let fx = f64::from(point.x);
    let fy = f64::from(point.y);
    let u_x = (f64::from(point.x - REGION_MIN_X) / f64::from(REGION_WIDTH)).clamp(0.0, 1.0);
    let u_y = (f64::from(point.y - REGION_MIN_Y) / f64::from(REGION_HEIGHT)).clamp(0.0, 1.0);

    // 1. Domain-warped tectonic fold coordinates aligned with the NW->SE orogenic belt.
    let wx = (smooth_noise_01(seed, SALT_WARP_X, point, 28_000) - 0.5) * 9_500.0;
    let wy = (smooth_noise_01(seed, SALT_WARP_Y, point, 28_000) - 0.5) * 9_500.0;
    let warped = Point::new((fx + wx).round() as i32, (fy + wy).round() as i32);
    // Anisotropic tectonic strike coordinates (parallel ridges along fold axis).
    let strike = Point::new(
        (warped.x as f64 * 0.85 - warped.y as f64 * 0.52).round() as i32,
        (warped.x as f64 * 0.24 + warped.y as f64 * 0.42).round() as i32,
    );

    let spine_x = cordillera_spine_x(seed, point.y);
    let dist_spine = (fx - spine_x).abs();
    // Cordillera envelope: 75 km broad tectonic uplift belt rising smoothly from lowlands.
    let belt = (-((dist_spine / 42_000.0).powi(2))).exp();
    let core_peak = (-((dist_spine / 17_500.0).powi(2))).exp();

    // Multi-octave ridged multifractal orogeny (primary alpine chain + secondary arêtes + crags).
    let r0 = ridged(smooth_noise_01(seed, SALT_CORDILLERA, strike, 22_000));
    let r1 = ridged(smooth_noise_01(
        seed,
        SALT_CORDILLERA ^ 0x101,
        strike,
        7_400,
    ));
    let r2 = ridged(smooth_noise_01(
        seed,
        SALT_CORDILLERA ^ 0x202,
        warped,
        2_100,
    ));
    let r3 = ridged(smooth_noise_01(seed, SALT_CORDILLERA ^ 0x303, point, 480));
    let detail_rock = (smooth_noise_01(seed, SALT_CORDILLERA ^ 0x404, point, 110) - 0.5) * 14.0;

    // Glacial cirque bowls & sharp arêtes carved into upper peaks.
    let cirque_n = smooth_noise_01(seed, SALT_CIRQUE, warped, 3_600);
    let cirque_carve = core_peak * smoothstep(0.58, 0.88, cirque_n) * 195.0;

    let orogeny_m = belt * (620.0 + r0 * 880.0 + r1 * 420.0 * (0.4 + 0.6 * r0))
        + core_peak * (360.0 + r2 * 260.0 + r3 * 95.0)
        - cirque_carve;

    // 2. Leeward rain-shadow basin (east of the Cordillera spine: fx > spine_x).
    let lee_dist = fx - spine_x;
    let rain_shadow = smoothstep(8_000.0, 56_000.0, lee_dist);
    let windward_lift = (-(((lee_dist + 18_000.0) / 26_000.0).powi(2))).exp() * 0.28;

    // Rain-shadow Redrock Badlands mesas (macro plateau + dramatic local 260 m stepped buttes)
    // and Golden Erg Sand Dunes (regional + local 68 m wind-sculpted transverse crests).
    let mesa_raw = smooth_noise_01(seed, SALT_STRATA, warped, 6_400);
    let mesa_local = smooth_noise_01(seed, SALT_STRATA ^ 0x412, point, 260);
    let mesa_mask = rain_shadow * smoothstep(0.45, 0.80, u_y);
    let mesa_step =
        ((mesa_raw * 5.0).floor() + smoothstep(0.35, 0.65, (mesa_raw * 5.0).fract())) / 5.0;
    let butte_step =
        ((mesa_local * 4.0).floor() + smoothstep(0.28, 0.56, (mesa_local * 4.0).fract())) / 4.0;
    let badlands_m = mesa_mask * (mesa_step * 185.0 + butte_step * 42.0);

    // Transverse wind-sculpted desert erg sand dunes in northern/central leeward basin.
    let dune_mask = rain_shadow * (1.0 - smoothstep(0.55, 0.82, u_y)) * (1.0 - belt * 0.85);
    let dune_phase =
        (fx * 0.011 + fy * 0.0045 + (smooth_noise_01(seed, SALT_DUNES, point, 1_400) - 0.5) * 4.5)
            .sin();
    let dune_fine = (fx * 0.088
        + fy * 0.036
        + (smooth_noise_01(seed, SALT_DUNES ^ 0x33, point, 160) - 0.5) * 3.0)
        .sin();
    let dune_m = dune_mask
        * ((dune_phase * 0.5 + 0.5).powf(1.35) * 32.0 + (dune_fine * 0.5 + 0.5).powf(1.6) * 8.5);

    // 3. Incised mountain river canyons with tight meandering 20-30 m gorge channel & terraced cliffs.
    let canyon_wave = smooth_noise_01(seed, SALT_CANYON, warped, 16_000);
    let canyon_center = (canyon_wave - 0.5).abs();
    let canyon_zone = 1.0 - smoothstep(0.0, 0.14, canyon_center);
    let meander = (smooth_noise_01(seed, SALT_CANYON ^ 0x77, point, 380) - 0.5) * 95.0;
    let gorge_wave = (fx * 0.0072 + fy * 0.0044 + meander * 0.014).sin().abs();
    let inner_gorge = 1.0 - smoothstep(0.06, 0.52, gorge_wave);
    let upper_bench = 1.0 - smoothstep(0.36, 0.76, gorge_wave);
    let canyon_channel = 1.0 - smoothstep(0.0, 0.055, canyon_center);
    let canyon_wall = 1.0 - smoothstep(0.025, 0.125, canyon_center);
    // Terraced bench profile: macro canyon valley + stepped terraced rock gorge plunging to river channel.
    let terrace_profile = canyon_channel * 0.55
        + canyon_wall * 0.25
        + canyon_zone * (inner_gorge * 0.34 + upper_bench * 0.18);
    let canyon_depth_m = terrace_profile * (55.0 + belt * 165.0) * (1.0 - core_peak * 0.65);

    // 4. Foothill base plain + 3D tilted rock strata benching + talus smoothing.
    let base_plain_m = 85.0
        + smooth_noise_01(seed, SALT_MOIST_VAR, point, 52_000) * 95.0
        + (1.0 - u_x) * 28.0
        + u_y * 32.0;

    let raw_elev = (base_plain_m + orogeny_m + badlands_m + dune_m - canyon_depth_m + detail_rock)
        .clamp(12.0, (GEOLOGY_V3_MAX_CM / 100) as f64);

    // 3D tilted sedimentary/crystalline strata phase (`dip` ~ 9 deg along E-W tectonic axis).
    let strata_coord = raw_elev * 0.032 + fx * 0.000_85 - fy * 0.000_35
        + (smooth_noise_01(seed, SALT_STRATA ^ 0x55, point, 2_400) - 0.5) * 2.4;
    let strata_wave = (strata_coord * std::f64::consts::TAU).sin() * 0.5 + 0.5;
    // Hard strata protrude slightly as rock ledges; soft shale beds weather back into benches.
    let ledge_m = (strata_wave - 0.5) * (4.0 + belt * 14.0 + mesa_mask * 12.0);
    let elevation_m = (raw_elev + ledge_m).clamp(8.0, (GEOLOGY_V3_MAX_CM / 100) as f64) as f32;

    let lithology = if elevation_m > 1_150.0 {
        if strata_wave > 0.25 {
            LithologyKind::Granite
        } else {
            LithologyKind::Basalt
        }
    } else if mesa_mask > 0.35 {
        if strata_wave > 0.35 {
            LithologyKind::Sandstone
        } else {
            LithologyKind::Shale
        }
    } else if canyon_depth_m > 42.0 {
        if strata_wave > 0.42 {
            LithologyKind::Limestone
        } else {
            LithologyKind::Shale
        }
    } else if elevation_m > 420.0 {
        LithologyKind::Limestone
    } else {
        LithologyKind::Alluvium
    };

    // Thermal talus / scree accumulation apron around mid-elevation mountain flanks & mesa bases.
    let talus_factor = ((belt * (1.0 - core_peak) * 0.75 + mesa_mask * 0.45)
        * (1.0 - f64::from(lithology.erodibility()) * 0.35))
        .clamp(0.0, 1.0) as f32;

    // 5. Physical Macro-Climate (Mid-latitude Earth sea-level 7.5..16 °C + -6.5 °C/km Lapse Rate + Rain-Shadow).
    let sea_level_temp_c = 7.5
        + u_y * 8.5
        + rain_shadow * 3.8
        + (smooth_noise_01(seed, SALT_MOIST_VAR ^ 0x99, point, 60_000) - 0.5) * 2.6;
    let temperature_c = (sea_level_temp_c - f64::from(elevation_m) * 0.0065) as f32;

    let local_m = (smooth_noise_01(seed, SALT_MOIST_VAR, point, 38_000) - 0.5) * 0.24;
    let moisture_01 = (0.64 + windward_lift + (1.0 - u_x) * 0.14 - rain_shadow * 0.62 + local_m)
        .clamp(0.04, 0.98) as f32;

    // 6. Whittaker Biome Classification (10 distinct Earth biomes).
    let biome = if temperature_c <= 0.5 || elevation_m >= 1_620.0 {
        WhittakerBiome::AlpineGlacier
    } else if temperature_c <= 4.5 || elevation_m >= 1_120.0 {
        WhittakerBiome::SubalpineConifer
    } else if elevation_m >= 620.0 && moisture_01 >= 0.32 {
        WhittakerBiome::MontanePine
    } else if canyon_depth_m >= 52.0 && moisture_01 >= 0.34 {
        WhittakerBiome::RiparianBottomland
    } else if moisture_01 < 0.21 {
        if mesa_mask > 0.32 || lithology == LithologyKind::Sandstone {
            WhittakerBiome::RedrockBadlands
        } else {
            WhittakerBiome::SandDesert
        }
    } else if moisture_01 < 0.34 {
        WhittakerBiome::AridSteppe
    } else if moisture_01 < 0.48 {
        WhittakerBiome::PrairieSavanna
    } else if u_x < 0.12 && elevation_m < 140.0 {
        WhittakerBiome::CoastalHeath
    } else if moisture_01 > 0.78 && elevation_m < 210.0 {
        WhittakerBiome::RiparianBottomland
    } else {
        WhittakerBiome::TemperateBroadleaf
    };

    GeologySample {
        elevation_m,
        lithology,
        strata_band: strata_wave as f32,
        talus_factor,
        rain_shadow: rain_shadow as f32,
        temperature_c,
        moisture_01,
        canyon_depth_m: canyon_depth_m as f32,
        biome,
    }
}

/// Continuous `geology_v3` DEM elevation in centimetres (`0 ..= 240_000 cm` = `0 .. 2,400 m`).
pub fn raw_dem_geology_v3_cm(seed: u64, point: Point) -> i32 {
    let s = sample_geology(seed, point);
    (s.elevation_m * 100.0)
        .round()
        .clamp(0.0, GEOLOGY_V3_MAX_CM as f32) as i32
}

/// Classifies incised mountain-canyon river water for `geology_v3`:
/// `2` = active turquoise canyon channel, `1` = wet alluvial sand/gravel terrace, `0` = dry.
pub fn canyon_water_class(seed: u64, point: Point) -> u8 {
    let fx = f64::from(point.x);
    let fy = f64::from(point.y);
    let wx = (smooth_noise_01(seed, SALT_WARP_X, point, 28_000) - 0.5) * 9_500.0;
    let wy = (smooth_noise_01(seed, SALT_WARP_Y, point, 28_000) - 0.5) * 9_500.0;
    let warped = Point::new((fx + wx).round() as i32, (fy + wy).round() as i32);

    let spine_x = cordillera_spine_x(seed, point.y);
    let dist_spine = (fx - spine_x).abs();
    let belt = (-((dist_spine / 42_000.0).powi(2))).exp();
    let core_peak = (-((dist_spine / 17_500.0).powi(2))).exp();
    let rain_shadow = smoothstep(8_000.0, 56_000.0, fx - spine_x);
    if core_peak >= 0.45 || rain_shadow >= 0.62 {
        return 0;
    }

    let canyon_wave = smooth_noise_01(seed, SALT_CANYON, warped, 16_000);
    let canyon_center = (canyon_wave - 0.5).abs();
    let canyon_zone = 1.0 - smoothstep(0.0, 0.14, canyon_center);
    if canyon_zone < 0.35 {
        return 0;
    }
    let meander = (smooth_noise_01(seed, SALT_CANYON ^ 0x77, point, 380) - 0.5) * 95.0;
    let gorge_wave = (fx * 0.0072 + fy * 0.0044 + meander * 0.014).sin().abs();
    let inner_gorge = 1.0 - smoothstep(0.06, 0.52, gorge_wave);
    let upper_bench = 1.0 - smoothstep(0.36, 0.76, gorge_wave);
    let canyon_channel = 1.0 - smoothstep(0.0, 0.055, canyon_center);
    let canyon_wall = 1.0 - smoothstep(0.025, 0.125, canyon_center);
    let terrace_profile = canyon_channel * 0.55
        + canyon_wall * 0.25
        + canyon_zone * (inner_gorge * 0.34 + upper_bench * 0.18);
    let canyon_depth_m = terrace_profile * (55.0 + belt * 165.0) * (1.0 - core_peak * 0.65);

    if canyon_depth_m < 44.0 {
        0
    } else if gorge_wave < 0.085 {
        2
    } else if gorge_wave < 0.145 {
        1
    } else {
        0
    }
}

/// Deterministically locates a dramatic, representative coordinate in the `240 × 600 km` region
/// for each signature Earth landform (`AlpinePeak`, `DesertBadlands`, `RiverCanyon`, `ConiferForest`).
pub fn find_showcase_site(seed: u64, kind: GeologyShowcaseKind) -> Point {
    let mut best = Point::new(0, 0);
    let mut best_score = f32::NEG_INFINITY;
    let step = 4_000;
    let mut y = REGION_MIN_Y + 36_000;
    while y <= REGION_MIN_Y + REGION_HEIGHT - 36_000 {
        let mut x = REGION_MIN_X + 24_000;
        while x <= REGION_MIN_X + REGION_WIDTH - 24_000 {
            let pt = Point::new(x, y);
            let g = sample_geology(seed, pt);
            let score = match kind {
                GeologyShowcaseKind::AlpinePeak => {
                    if canyon_water_class(seed, pt) > 0 {
                        -10_000.0
                    } else {
                        // Dramatic glaciated summit crest above 1,850 m with steep flanking relief.
                        let flank = (g.elevation_m
                            - sample_geology(seed, Point::new(x + 260, y)).elevation_m)
                            .abs();
                        g.elevation_m + flank * 2.2
                    }
                }
                GeologyShowcaseKind::DesertBadlands => {
                    if matches!(g.biome, WhittakerBiome::RedrockBadlands)
                        && canyon_water_class(seed, pt) == 0
                    {
                        let local_cliff = (sample_geology(seed, Point::new(x + 70, y)).elevation_m
                            - g.elevation_m)
                            .abs()
                            .max(
                                (sample_geology(seed, Point::new(x, y + 70)).elevation_m
                                    - g.elevation_m)
                                    .abs(),
                            );
                        (1.0 - g.moisture_01) * 450.0 + g.rain_shadow * 220.0 + local_cliff * 9.0
                    } else {
                        -10_000.0
                    }
                }
                GeologyShowcaseKind::RiverCanyon => {
                    let wall_drop = (sample_geology(seed, Point::new(x + 300, y)).elevation_m
                        - g.elevation_m)
                        .max(0.0);
                    let near_river = [
                        Point::new(x, y),
                        Point::new(x + 24, y),
                        Point::new(x - 24, y),
                        Point::new(x, y + 24),
                        Point::new(x, y - 24),
                    ]
                    .into_iter()
                    .any(|p| canyon_water_class(seed, p) == 2);
                    let river_bonus = if near_river { 450.0 } else { 0.0 };
                    g.canyon_depth_m * 4.0 + wall_drop * 1.8 + river_bonus
                        - (g.elevation_m - 420.0).abs() * 0.25
                }
                GeologyShowcaseKind::ConiferForest => {
                    if matches!(
                        g.biome,
                        WhittakerBiome::SubalpineConifer | WhittakerBiome::MontanePine
                    ) && canyon_water_class(seed, pt) == 0
                    {
                        g.moisture_01 * 400.0 + 300.0 - (g.elevation_m - 1_180.0).abs() * 0.5
                    } else {
                        -10_000.0
                    }
                }
            };
            if score > best_score {
                best_score = score;
                best = pt;
            }
            x += step;
        }
        y += step;
    }
    // For RiverCanyon, refine onto the dry alluvial terrace immediately overlooking the river channel.
    if kind == GeologyShowcaseKind::RiverCanyon {
        let mut refined = best;
        let mut best_dist = i32::MAX;
        for dy in (-180..=180).step_by(6) {
            for dx in (-180..=180).step_by(6) {
                let p = Point::new(best.x + dx, best.y + dy);
                if canyon_water_class(seed, p) == 1 {
                    let has_ch = [
                        Point::new(p.x + 12, p.y),
                        Point::new(p.x - 12, p.y),
                        Point::new(p.x, p.y + 12),
                        Point::new(p.x, p.y - 12),
                    ]
                    .into_iter()
                    .any(|q| canyon_water_class(seed, q) == 2);
                    let d = dx * dx + dy * dy;
                    if has_ch && d < best_dist {
                        best_dist = d;
                        refined = p;
                    }
                }
            }
        }
        best = refined;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geology_v3_produces_alpine_peaks_rain_shadow_desert_and_river_canyons() {
        let peak_pt = find_showcase_site(42, GeologyShowcaseKind::AlpinePeak);
        let peak = sample_geology(42, peak_pt);
        assert!(
            peak.elevation_m >= 1_750.0,
            "expected alpine peak >= 1750 m, got {:.1} m",
            peak.elevation_m
        );
        assert_eq!(peak.biome, WhittakerBiome::AlpineGlacier);
        assert!(peak.temperature_c <= 2.0);

        let desert_pt = find_showcase_site(42, GeologyShowcaseKind::DesertBadlands);
        let desert = sample_geology(42, desert_pt);
        assert!(
            matches!(
                desert.biome,
                WhittakerBiome::SandDesert | WhittakerBiome::RedrockBadlands
            ),
            "expected rain-shadow desert/badlands, got {:?}",
            desert.biome
        );
        assert!(desert.moisture_01 < 0.22);
        assert!(desert.rain_shadow > 0.5);

        let canyon_pt = find_showcase_site(42, GeologyShowcaseKind::RiverCanyon);
        let canyon = sample_geology(42, canyon_pt);
        assert!(canyon.canyon_depth_m >= 60.0);

        let conifer_pt = find_showcase_site(42, GeologyShowcaseKind::ConiferForest);
        let conifer = sample_geology(42, conifer_pt);
        assert!(matches!(
            conifer.biome,
            WhittakerBiome::SubalpineConifer | WhittakerBiome::MontanePine
        ));
    }
}
