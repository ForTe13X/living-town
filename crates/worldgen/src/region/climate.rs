//! Long-run and seasonal climate fields over the regional terrain profile.

use super::{
    MOISTURE, MOISTURE_SCALE, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, elevation,
    raw_dem_cm,
};
use crate::{Point, landscape::noise};

/// Distance in metres between consecutive regional climate lattice nodes.
pub const CLIMATE_CELL_METRES: i32 = 2_000;
const FIRST_COLUMN: i32 = REGION_MIN_X.div_euclid(CLIMATE_CELL_METRES);
const FIRST_ROW: i32 = REGION_MIN_Y.div_euclid(CLIMATE_CELL_METRES);
// The east and south boundary nodes are needed to interpolate the last cells.
const COLUMNS: usize = (REGION_WIDTH / CLIMATE_CELL_METRES + 1) as usize;
const ROWS: usize = (REGION_HEIGHT / CLIMATE_CELL_METRES + 1) as usize;
const TEMPERATURE: u64 = 0x06b5_eac3_dc04_97f8;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MoistureRegime {
    Dry,
    Mesic,
    Damp,
}

impl MoistureRegime {
    pub(crate) fn classify(moisture: u16) -> Self {
        match moisture {
            0..400 => Self::Dry,
            400..600 => Self::Mesic,
            _ => Self::Damp,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClimateSample {
    /// Unitless long-run temperature index in 0–1000, increasing with warmth.
    pub temperature: u16,
    /// Unitless long-run moisture index in 0–1000, independent of river and lake water.
    pub moisture: u16,
    /// Dry below 400, damp at 600 or above, and mesic in between.
    pub regime: MoistureRegime,
}

/// Expanded P3.4 seasonal, topographic, and lake-moderated climate sample.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClimateDetail {
    pub base: ClimateSample,
    /// Downslope aspect in degrees `[0, 360)` where `0 = North`, `90 = East`, `180 = South`, `270 = West`.
    pub solar_aspect_deg: u16,
    /// Topographic + seasonal solar insolation index in `0..=1000`.
    pub insolation: u16,
    /// Topographic + westerly wind exposure index in `0..=1000`.
    pub wind_exposure: u16,
    /// Lake-effect thermal moderation index (`0..=100`) damping seasonal swings near large water.
    pub lake_moderation: i16,
    /// Seasonal precipitation index in `0..=1000`.
    pub precipitation: u16,
    /// Hydrology runoff factor in `200..=900` (permille of precipitation becoming surface runoff).
    pub runoff_factor: u16,
    /// Day of year in `0..365` (`0` = Jan 1, `196` = mid-July peak).
    pub season_day: u16,
    /// Physical ambient temperature in tenths of °C (e.g., `215` = `21.5 °C`, `-40` = `-4.0 °C`).
    pub ambient_temp_c_tenths: i16,
}

#[derive(Clone, Copy)]
struct ClimateNode {
    temperature: u16,
    moisture: u16,
    base_cm: i32,
}

pub(super) struct ClimateGrid {
    seed: u64,
    pcg_v2: bool,
    nodes: Vec<ClimateNode>,
}

impl ClimateGrid {
    pub(super) fn new(seed: u64) -> Self {
        Self::new_with_mode(seed, false)
    }

    pub(super) fn new_v2(seed: u64) -> Self {
        Self::new_with_mode(seed, true)
    }

    fn new_with_mode(seed: u64, pcg_v2: bool) -> Self {
        let mut nodes = Vec::with_capacity(COLUMNS * ROWS);
        for row in 0..ROWS {
            let y = (row as i32 + FIRST_ROW) * CLIMATE_CELL_METRES;
            let latitude = (y - REGION_MIN_Y) * 220 / REGION_HEIGHT;
            let mut previous_elevation = None;
            let mut rain_shadow = 0;
            for column in 0..COLUMNS {
                let x = (column as i32 + FIRST_COLUMN) * CLIMATE_CELL_METRES;
                let point = Point::new(x, y);
                let base_cm = if pcg_v2 {
                    raw_dem_cm(seed, point)
                } else {
                    i32::from(elevation(seed, point, false)) * 100
                };
                let height_m = base_cm / 100;
                let rise = previous_elevation.map_or(0, |upwind| i32::max(height_m - upwind, 0));
                previous_elevation = Some(height_m);

                let uplift = (rise * 6).min(66);
                let broad_moisture = noise(seed, MOISTURE, point, MOISTURE_SCALE) - 128;
                let moisture = bound(500 + broad_moisture * 3 + uplift - rain_shadow);
                // Prevailing westerlies lose moisture above rising ground. The
                // accumulated lee deficit decays over successive lattice steps.
                rain_shadow = (rain_shadow * 7 / 8 + rise * 3).min(90);

                let local_warmth = (noise(seed, TEMPERATURE, point, 73_000) - 128) / 3;
                let lapse = (height_m - 180) * 3 / 5;
                let temperature = bound(470 + latitude + local_warmth - lapse);
                nodes.push(ClimateNode {
                    temperature,
                    moisture,
                    base_cm,
                });
            }
        }
        Self {
            seed,
            pcg_v2,
            nodes,
        }
    }

    pub(super) fn sample(&self, point: Point) -> ClimateSample {
        let column = ((point.x.div_euclid(CLIMATE_CELL_METRES) - FIRST_COLUMN) as usize)
            .min(COLUMNS.saturating_sub(2));
        let row = ((point.y.div_euclid(CLIMATE_CELL_METRES) - FIRST_ROW) as usize)
            .min(ROWS.saturating_sub(2));
        let x = i64::from(point.x.rem_euclid(CLIMATE_CELL_METRES));
        let y = i64::from(point.y.rem_euclid(CLIMATE_CELL_METRES));
        let width = i64::from(CLIMATE_CELL_METRES);
        let start = row * COLUMNS + column;
        let corners = [
            self.nodes[start],
            self.nodes[start + 1],
            self.nodes[start + COLUMNS],
            self.nodes[start + COLUMNS + 1],
        ];
        let weights = [
            (width - x) * (width - y),
            x * (width - y),
            (width - x) * y,
            x * y,
        ];
        let area = width * width;
        let interpolate = |field: fn(ClimateNode) -> u16| {
            let weighted: i64 = corners
                .into_iter()
                .zip(weights)
                .map(|(node, weight)| i64::from(field(node)) * weight)
                .sum();
            ((weighted + area / 2) / area) as u16
        };
        let moisture = interpolate(|node| node.moisture);
        ClimateSample {
            temperature: interpolate(|node| node.temperature),
            moisture,
            regime: MoistureRegime::classify(moisture),
        }
    }

    pub(super) fn sample_detail(
        &self,
        point: Point,
        season_day: u16,
        lake_distance_m: i32,
    ) -> ClimateDetail {
        let day = season_day % 365;
        let base = self.sample(point);

        // Compute fine-scale slope & aspect on the DEM (step = 24 m).
        let (dz_dx_cm, dz_dy_cm, elev_cm) = if self.pcg_v2 {
            let step = 24;
            let e_w = raw_dem_cm(self.seed, Point::new(point.x - step, point.y));
            let e_e = raw_dem_cm(self.seed, Point::new(point.x + step, point.y));
            let e_n = raw_dem_cm(self.seed, Point::new(point.x, point.y - step));
            let e_s = raw_dem_cm(self.seed, Point::new(point.x, point.y + step));
            let c = raw_dem_cm(self.seed, point);
            (
                (e_e - e_w) as f64 / (2.0 * step as f64),
                (e_s - e_n) as f64 / (2.0 * step as f64),
                c,
            )
        } else {
            let col = ((point.x.div_euclid(CLIMATE_CELL_METRES) - FIRST_COLUMN) as usize)
                .min(COLUMNS.saturating_sub(2));
            let row = ((point.y.div_euclid(CLIMATE_CELL_METRES) - FIRST_ROW) as usize)
                .min(ROWS.saturating_sub(2));
            let start = row * COLUMNS + col;
            let dx = (self.nodes[start + 1].base_cm - self.nodes[start].base_cm) as f64
                / f64::from(CLIMATE_CELL_METRES);
            let dy = (self.nodes[start + COLUMNS].base_cm - self.nodes[start].base_cm) as f64
                / f64::from(CLIMATE_CELL_METRES);
            (dx, dy, self.nodes[start].base_cm)
        };

        let slope_mag = (dz_dx_cm * dz_dx_cm + dz_dy_cm * dz_dy_cm).sqrt();
        // Downslope vector is (-dz_dx, -dz_dy). In world coords, North is (0, -1), East is (+1, 0), South is (0, +1).
        let solar_aspect_deg = if slope_mag < 1.0 {
            180
        } else {
            let down_x = -dz_dx_cm;
            let down_y = -dz_dy_cm;
            let rad = down_x.atan2(-down_y); // 0 = North (0, -1), 90 = East (1, 0), 180 = South (0, 1)
            ((rad.to_degrees().rem_euclid(360.0)).round() as u16) % 360
        };

        let seasonal_cos = (2.0 * std::f64::consts::PI * (f64::from(day) - 196.0) / 365.0).cos();
        let south_facing = ((f64::from(solar_aspect_deg) - 180.0).to_radians()).cos();
        let slope_factor = (slope_mag / 60.0).clamp(0.0, 1.0);
        let lat_norm = f64::from(point.y - REGION_MIN_Y) / f64::from(REGION_HEIGHT);
        let insolation_f = 500.0
            + seasonal_cos * 210.0
            + south_facing * slope_factor * 180.0
            + (lat_norm - 0.5) * 90.0;
        let insolation = (insolation_f.round() as i32).clamp(0, 1000) as u16;

        // Wind exposure increases with elevation and west-facing slopes; sheltered in hollows.
        let west_facing = ((f64::from(solar_aspect_deg) - 270.0).to_radians()).cos();
        let elev_boost = (elev_cm as f64 / 120.0).clamp(0.0, 100.0) * 3.8;
        let wind_f = 340.0 + elev_boost + west_facing * slope_factor * 140.0;
        let wind_exposure = (wind_f.round() as i32).clamp(0, 1000) as u16;

        // Lake moderation: within 8 km of major lake shoreline, buffers seasonal swing up to 80 units.
        let lake_moderation = if lake_distance_m <= 8_000 {
            ((8_000 - lake_distance_m.max(0)) * 80 / 8_000) as i16
        } else {
            0
        };

        // Seasonal precipitation peaks slightly in late spring (day ~135).
        let spring_cos = (2.0 * std::f64::consts::PI * (f64::from(day) - 135.0) / 365.0).cos();
        let precip_i = i32::from(base.moisture) + (spring_cos * 95.0).round() as i32
            - i32::from(lake_moderation) / 4;
        let precipitation = precip_i.clamp(0, 1000) as u16;

        // Runoff factor: steeper & wetter ground sheds more surface runoff (permille 200..=900).
        let runoff_i = 320 + (slope_factor * 240.0).round() as i32 + i32::from(base.moisture) / 5;
        let runoff_factor = runoff_i.clamp(200, 900) as u16;

        // Physical temperature in tenths of °C matching M3.2 contract.
        // Lake-effect moderation (0..=80 within 8 km of major water) realistically damps seasonal
        // amplitude by up to 5.0 °C without collapsing winter lows above freezing during cold snaps.
        let annual_mean_tenths = (i32::from(base.temperature) - 500) * 10 / 25 + 120;
        let swing_amplitude = (145 - i32::from(lake_moderation) * 5 / 8).max(95);
        let seasonal_tenths = (f64::from(swing_amplitude) * seasonal_cos).round() as i32;
        let insol_tenths = (i32::from(insolation) - 500) / 30;
        let ambient_temp_c_tenths =
            (annual_mean_tenths + seasonal_tenths + insol_tenths).clamp(-300, 450) as i16;

        ClimateDetail {
            base,
            solar_aspect_deg,
            insolation,
            wind_exposure,
            lake_moderation,
            precipitation,
            runoff_factor,
            season_day: day,
            ambient_temp_c_tenths,
        }
    }
}

fn bound(value: i32) -> u16 {
    value.clamp(0, 1_000) as u16
}

/// Fast O(1) climate estimate for standalone per-chunk ecology when no full `RegionAtlas`
/// grid is supplied.
pub(crate) fn climate_sample_fast(seed: u64, point: Point) -> (u16, u16) {
    let latitude = (point.y - REGION_MIN_Y) * 220 / REGION_HEIGHT;
    let height_m = raw_dem_cm(seed, point) / 100;
    let broad_moisture = noise(seed, MOISTURE, point, MOISTURE_SCALE) - 128;
    let moisture = bound(500 + broad_moisture * 3);
    let local_warmth = (noise(seed, TEMPERATURE, point, 73_000) - 128) / 3;
    let lapse = (height_m - 180) * 3 / 5;
    let temperature = bound(470 + latitude + local_warmth - lapse);
    (temperature, moisture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winter_cold_snap_reaches_sub_freezing_even_with_lake_moderation() {
        let grid = ClimateGrid::new_v2(573_114);
        let sample_pt = Point::new(63_200, -212_200);
        let jan_inland = grid.sample_detail(sample_pt, 25, 12_000);
        let jan_lakeside = grid.sample_detail(sample_pt, 25, 500);
        let jul_inland = grid.sample_detail(sample_pt, 196, 12_000);
        let jul_lakeside = grid.sample_detail(sample_pt, 196, 500);

        // Lake moderation still strictly damps seasonal swing compared to inland.
        let inland_swing = jul_inland.ambient_temp_c_tenths - jan_inland.ambient_temp_c_tenths;
        let lakeside_swing =
            jul_lakeside.ambient_temp_c_tenths - jan_lakeside.ambient_temp_c_tenths;
        assert!(
            lakeside_swing < inland_swing,
            "lake moderation must damp seasonal swing ({lakeside_swing} < {inland_swing})"
        );
        assert!(
            lakeside_swing >= 160,
            "lakeside seasonal swing must retain genuine winter/summer contrast, got {lakeside_swing}"
        );

        // Applying WeatherKind::ColdSnap (-85 tenths = -8.5 °C) in mid-January stays sub-freezing
        // both inland and near lakes so winter snowpack renders reliably.
        assert!(
            jan_inland.ambient_temp_c_tenths - 85 <= 0,
            "inland Jan cold snap should be <= 0 °C, got {} tenths",
            jan_inland.ambient_temp_c_tenths - 85
        );
        assert!(
            jan_lakeside.ambient_temp_c_tenths - 85 <= 0,
            "lakeside Jan cold snap should be <= 0 °C, got {} tenths",
            jan_lakeside.ambient_temp_c_tenths - 85
        );
        assert!(
            jul_lakeside.ambient_temp_c_tenths >= 180,
            "July lakeside temperature must remain warm summer, got {} tenths",
            jul_lakeside.ambient_temp_c_tenths
        );
    }
}
