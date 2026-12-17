//! Report 37 & Report 40 (`v27b` -> `v28`): Native Rust Empirical Multi-Survey Priors Loader,
//! 5D IPF Sampler, 7-Variable Cholesky Gaussian Copula, and Exact Bounded `24.000 h` ATUS Simplex.
//!
//! Embeds and parses `assets/worldgen/empirical_survey_priors_v1.json` (consolidated from US
//! Census ACS/PUMS, LEHD/LODES, BLS ATUS, BLS CEX / USDA FoodAPS, CDC NHANES / IPIP-NEO,
//! Census CBP, and BEA Input-Output tables) so `sandbox_world::character_depth`, `gastronomy`,
//! `desiring_machine`, `coupled_life_cohort`, and `supply_network` can deterministically sample
//! real-world Illinois demographic, correlated OCEAN/physiological, and exact 24-hour time-use
//! profiles at runtime with zero heap allocation per resident.

use crate::character_depth::OceanTraits;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const EMPIRICAL_PRIORS_JSON: &str =
    include_str!("../../../assets/worldgen/empirical_survey_priors_v1.json");

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub enum AgeBand {
    Age18To24 = 0,
    Age25To39 = 1,
    Age40To54 = 2,
    Age55To64 = 3,
    Age65Plus = 4,
}

impl AgeBand {
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Age18To24,
            1 => Self::Age25To39,
            2 => Self::Age40To54,
            3 => Self::Age55To64,
            _ => Self::Age65Plus,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub enum UrbanicityTier {
    MetroCore = 0,
    Suburban = 1,
    RuralTown = 2,
}

impl UrbanicityTier {
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::MetroCore,
            1 => Self::Suburban,
            _ => Self::RuralTown,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub enum EmploymentArchetype {
    OfficeCommuter = 0,
    ShiftHospitality = 1,
    RetiredOrUnemployed = 2,
}

impl EmploymentArchetype {
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::OfficeCommuter,
            1 => Self::ShiftHospitality,
            _ => Self::RetiredOrUnemployed,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct AtusDayBudget {
    pub sleep: f32,
    pub paid_work_and_commute: f32,
    pub food_prep_and_eating: f32,
    pub household_chores_care: f32,
    pub leisure_and_social: f32,
    pub personal_care_other: f32,
}

impl AtusDayBudget {
    pub const fn to_array(self) -> [f32; 6] {
        [
            self.sleep,
            self.paid_work_and_commute,
            self.food_prep_and_eating,
            self.household_chores_care,
            self.leisure_and_social,
            self.personal_care_other,
        ]
    }

    pub const fn from_array(a: [f32; 6]) -> Self {
        Self {
            sleep: a[0],
            paid_work_and_commute: a[1],
            food_prep_and_eating: a[2],
            household_chores_care: a[3],
            leisure_and_social: a[4],
            personal_care_other: a[5],
        }
    }

    pub fn total_hours(self) -> f32 {
        self.sleep
            + self.paid_work_and_commute
            + self.food_prep_and_eating
            + self.household_chores_care
            + self.leisure_and_social
            + self.personal_care_other
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct AtusBenchmarks {
    pub weekday_employed: AtusDayBudget,
    pub weekend_employed: AtusDayBudget,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AtusOccupationProfile {
    pub weekday: AtusDayBudget,
    pub weekend: AtusDayBudget,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AtusOccupationProfiles {
    pub office_commuter: AtusOccupationProfile,
    pub shift_hospitality: AtusOccupationProfile,
    pub retired_or_unemp: AtusOccupationProfile,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CexFoodApsQuintile {
    pub quintile: String,
    pub median_income_usd: u32,
    pub housing_share: f32,
    pub food_home_share: f32,
    pub food_away_share: f32,
    pub dining_away_pct_of_food: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BeaIoRestaurantCoeffs {
    pub food_and_beverage_inputs_pct: f32,
    pub direct_kitchen_and_service_labor_pct: f32,
    pub rent_utilities_overhead_pct: f32,
    pub imported_specialty_input_share_of_food_pct: f32,
    pub operating_margin_pct: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NhanesIpipPriors {
    pub mean_sleep_hours_adult: f32,
    pub sleep_std_hours: f32,
    pub caffeine_consumers_pct: f32,
    pub mean_caffeine_mg_consumer: f32,
    pub alcohol_abstainers_pct: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CalibrationAuditSummary {
    pub synthetic_population_n: usize,
    pub acs_hh_size_tvd: f32,
    pub acs_income_quintile_tvd: f32,
    #[serde(default)]
    pub ipf_5d_cells: usize,
    #[serde(default)]
    pub ipf_5d_seed_kl_divergence: f32,
    #[serde(default)]
    pub copula_max_ocean_corr_err: f32,
    #[serde(default)]
    pub simplex_max_24h_err_h: f32,
    pub all_gates_passed: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmpiricalSurveyPriors {
    pub schema_version: u32,
    pub region_reference: String,
    pub sources: Vec<String>,
    pub ipf_joint_hh_size_by_income_quintile: Vec<Vec<f32>>,
    #[serde(default)]
    pub ipf_5d_dims: Vec<usize>,
    #[serde(default)]
    pub ipf_5d_flat_probs: Vec<f32>,
    #[serde(default)]
    pub copula_7d_cholesky_lower: Vec<Vec<f32>>,
    pub atus_24h_benchmarks: AtusBenchmarks,
    #[serde(default)]
    pub atus_occupation_profiles: Option<AtusOccupationProfiles>,
    pub cex_foodaps_by_quintile: Vec<CexFoodApsQuintile>,
    pub bea_io_restaurant_coeffs: BeaIoRestaurantCoeffs,
    pub nhanes_ipip_priors: NhanesIpipPriors,
    pub calibration_audit: CalibrationAuditSummary,
}

/// Complete, zero-heap, empirically calibrated resident profile synthesized from the
/// 5D IPF + 7D Cholesky Gaussian Copula + exact bounded `24.000 h` ATUS simplex pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CalibratedResidentProfile {
    pub seed: u64,
    pub age_band: AgeBand,
    pub household_size: u8,
    pub income_quintile: usize,
    pub urbanicity: UrbanicityTier,
    pub employment: EmploymentArchetype,
    pub ocean: OceanTraits,
    pub sleep_need_hours: f32,
    pub habitual_caffeine_mg: f32,
    pub weekday_budget: AtusDayBudget,
    pub weekend_budget: AtusDayBudget,
    pub annual_income_usd: f32,
    pub housing_share: f32,
    pub food_away_pct: f32,
}

/// Reusable exact projection onto `{y : lo <= y <= hi, sum(y) = total}` via Lagrange bisection.
/// Guarantees individual 24-hour ATUS conservation (or any fixed-sum budget) within `1e-5`.
pub fn project_bounded_simplex<const K: usize>(
    raw: [f32; K],
    total: f32,
    lo: [f32; K],
    hi: [f32; K],
) -> [f32; K] {
    let mut low_lam = f32::INFINITY;
    let mut high_lam = f32::NEG_INFINITY;
    for i in 0..K {
        low_lam = low_lam.min(raw[i] - hi[i]);
        high_lam = high_lam.max(raw[i] - lo[i]);
    }
    low_lam -= 1.0;
    high_lam += 1.0;

    for _ in 0..36 {
        let mid = 0.5 * (low_lam + high_lam);
        let mut s = 0.0_f32;
        for i in 0..K {
            s += (raw[i] - mid).clamp(lo[i], hi[i]);
        }
        if s > total {
            low_lam = mid;
        } else {
            high_lam = mid;
        }
    }

    let lam = 0.5 * (low_lam + high_lam);
    let mut out = [0.0_f32; K];
    let mut sum = 0.0_f32;
    for i in 0..K {
        out[i] = (raw[i] - lam).clamp(lo[i], hi[i]);
        sum += out[i];
    }

    // Absorb tiny f32 residual on coordinate with maximum headroom.
    let diff = total - sum;
    let mut best_i = 0usize;
    let mut best_slack = -1.0_f32;
    for i in 0..K {
        let slack = if diff >= 0.0 {
            hi[i] - out[i]
        } else {
            out[i] - lo[i]
        };
        if slack > best_slack {
            best_slack = slack;
            best_i = i;
        }
    }
    out[best_i] = (out[best_i] + diff).clamp(lo[best_i], hi[best_i]);
    out
}

#[inline(always)]
fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline(always)]
fn next_unit_f32(state: &mut u64) -> f32 {
    ((splitmix64_next(state) >> 40) as f32) * (1.0 / 16_777_216.0)
}

#[inline(always)]
fn next_standard_normal(state: &mut u64) -> f32 {
    let u1 = next_unit_f32(state).max(1e-6);
    let u2 = next_unit_f32(state);
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}

#[inline(always)]
fn standard_normal_cdf(z: f32) -> f32 {
    // Abramowitz-Stegun fast erf approximation (max error < 1.5e-7).
    let t = 1.0 / (1.0 + 0.327_591_1 * z.abs() * std::f32::consts::FRAC_1_SQRT_2);
    let poly = (((((1.061_405_4 * t - 1.453_152) * t + 1.421_413_7) * t - 0.284_496_74) * t)
        + 0.254_829_6)
        * t;
    let erf = 1.0 - poly * (-0.5 * z * z).exp();
    0.5 * (1.0 + z.signum() * erf)
}

impl EmpiricalSurveyPriors {
    /// Load and cache the consolidated Illinois empirical survey priors once per process.
    pub fn global() -> &'static Self {
        static CACHE: OnceLock<EmpiricalSurveyPriors> = OnceLock::new();
        CACHE.get_or_init(|| {
            serde_json::from_str(EMPIRICAL_PRIORS_JSON)
                .expect("embedded empirical_survey_priors_v1.json must be valid JSON")
        })
    }

    /// Precomputed monotonic CDF over the 1,125-cell 5D IPF joint table for O(log 1125) sampling.
    fn cdf_5d() -> &'static [f32] {
        static CDF: OnceLock<Vec<f32>> = OnceLock::new();
        CDF.get_or_init(|| {
            let priors = Self::global();
            let mut cdf = Vec::with_capacity(priors.ipf_5d_flat_probs.len());
            let mut acc = 0.0_f64;
            for &p in &priors.ipf_5d_flat_probs {
                acc += p as f64;
                cdf.push(acc as f32);
            }
            if let Some(last) = cdf.last_mut() {
                *last = 1.0;
            }
            cdf
        })
    }

    /// Deterministically sample a realistic `(household_size 1..=5, income_quintile 0..=4)` pair
    /// from the IPF-fitted Illinois ACS/PUMS joint distribution using a `[0, 1)` hash draw.
    pub fn sample_household_cell(&self, unit_draw_01: f32) -> (u8, usize) {
        let u = unit_draw_01.clamp(0.0, 0.999_999);
        let mut acc = 0.0_f32;
        for (r, row) in self.ipf_joint_hh_size_by_income_quintile.iter().enumerate() {
            for (c, &p) in row.iter().enumerate() {
                acc += p;
                if u <= acc {
                    return ((r + 1) as u8, c);
                }
            }
        }
        (2, 2)
    }

    /// Deterministically sample a full 5D Illinois demographic cell
    /// `(AgeBand, household_size 1..=5, income_quintile 0..=4, UrbanicityTier, EmploymentArchetype)`
    /// in O(log 1125) time using the precomputed 5D IPF cumulative distribution.
    pub fn sample_5d_cell(
        &self,
        unit_draw_01: f32,
    ) -> (AgeBand, u8, usize, UrbanicityTier, EmploymentArchetype) {
        let cdf = Self::cdf_5d();
        if cdf.len() != 1125 {
            let (hh, q) = self.sample_household_cell(unit_draw_01);
            return (
                AgeBand::Age25To39,
                hh,
                q,
                UrbanicityTier::Suburban,
                EmploymentArchetype::OfficeCommuter,
            );
        }
        let u = unit_draw_01.clamp(0.0, 0.999_999);
        let idx = cdf
            .partition_point(|&v| v < u)
            .min(cdf.len().saturating_sub(1));
        let age = idx / 225;
        let hh = ((idx / 45) % 5) as u8 + 1;
        let inc_q = (idx / 9) % 5;
        let urb = (idx / 3) % 3;
        let emp = idx % 3;
        (
            AgeBand::from_index(age),
            hh,
            inc_q,
            UrbanicityTier::from_index(urb),
            EmploymentArchetype::from_index(emp),
        )
    }

    /// Compute empirical weekly food budget in cents (split into grocery vs dining-out) for any
    /// sampled income quintile (`0..=4`) using BLS CEX & USDA ERS FoodAPS shares!
    pub fn weekly_food_budget_cents(&self, quintile_idx: usize) -> (u32, u32) {
        let q =
            &self.cex_foodaps_by_quintile[quintile_idx.min(self.cex_foodaps_by_quintile.len() - 1)];
        let weekly_income_cents = (q.median_income_usd as f32 * 100.0) / 52.0;
        let home = (weekly_income_cents * q.food_home_share).round() as u32;
        let away = (weekly_income_cents * q.food_away_share).round() as u32;
        (home, away)
    }

    /// Synthesize a complete, zero-heap, empirically calibrated resident profile from any `u64`
    /// seed using 5D IPF + 7D Cholesky Gaussian Copula + exact bounded `24.000 h` ATUS simplex!
    pub fn sample_calibrated_resident(&self, seed: u64) -> CalibratedResidentProfile {
        let mut rng = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let u_cell = next_unit_f32(&mut rng);
        let (age_band, household_size, income_quintile, urbanicity, employment) =
            self.sample_5d_cell(u_cell);

        // 7D Cholesky Gaussian Copula over [O, C, E, A, N, SleepNeed, CaffeineHabit]
        let mut z_ind = [0.0_f32; 7];
        for v in &mut z_ind {
            *v = next_standard_normal(&mut rng);
        }
        let mut z_corr = z_ind;
        if self.copula_7d_cholesky_lower.len() == 7 {
            for (r, out_z) in z_corr.iter_mut().enumerate() {
                let mut acc = 0.0_f32;
                let row = &self.copula_7d_cholesky_lower[r];
                for (c, &z_c) in z_ind.iter().enumerate().take(r + 1) {
                    acc += row[c] * z_c;
                }
                *out_z = acc;
            }
        }

        let ocean = OceanTraits {
            openness: (0.52 + 0.175 * z_corr[0]).clamp(0.06, 0.96),
            conscientiousness: (0.52 + 0.175 * z_corr[1]).clamp(0.06, 0.96),
            extraversion: (0.52 + 0.175 * z_corr[2]).clamp(0.06, 0.96),
            agreeableness: (0.52 + 0.175 * z_corr[3]).clamp(0.06, 0.96),
            neuroticism: (0.52 + 0.175 * z_corr[4]).clamp(0.06, 0.96),
        };

        let sleep_need_hours = (self.nhanes_ipip_priors.mean_sleep_hours_adult
            + self.nhanes_ipip_priors.sleep_std_hours.min(0.75) * z_corr[5])
            .clamp(5.8, 9.4);

        // Zero-inflated right-skewed log-normal caffeine consumption matching NHANES 85% / 168 mg.
        let u_caff = standard_normal_cdf(z_corr[6]);
        let abstainer_cutoff =
            (1.0 - self.nhanes_ipip_priors.caffeine_consumers_pct).clamp(0.05, 0.5);
        let habitual_caffeine_mg = if u_caff < abstainer_cutoff {
            0.0
        } else {
            let z_pos = ((z_corr[6] + 1.036_4) / 1.12).clamp(-2.5, 3.0);
            (4.45 + 0.52 * z_pos).exp().clamp(25.0, 480.0)
        };

        // Occupation-conditioned ATUS 24.000 h exact bounded simplex projection.
        let (wd_base, we_base) = match (&self.atus_occupation_profiles, employment) {
            (Some(profs), EmploymentArchetype::OfficeCommuter) => {
                (profs.office_commuter.weekday, profs.office_commuter.weekend)
            }
            (Some(profs), EmploymentArchetype::ShiftHospitality) => (
                profs.shift_hospitality.weekday,
                profs.shift_hospitality.weekend,
            ),
            (Some(profs), EmploymentArchetype::RetiredOrUnemployed) => (
                profs.retired_or_unemp.weekday,
                profs.retired_or_unemp.weekend,
            ),
            (None, _) => (
                self.atus_24h_benchmarks.weekday_employed,
                self.atus_24h_benchmarks.weekend_employed,
            ),
        };

        let lo = [4.8_f32, 0.0, 0.45, 0.30, 0.50, 0.55];
        let hi = [11.5_f32, 13.0, 3.2, 7.5, 12.5, 3.0];
        let wd_sig = [0.55_f32, 0.70, 0.25, 0.40, 0.65, 0.20];
        let we_sig = [0.65_f32, 0.45, 0.30, 0.55, 0.90, 0.25];

        let mut wd_raw = wd_base.to_array();
        let mut we_raw = we_base.to_array();
        for i in 0..6 {
            wd_raw[i] += next_standard_normal(&mut rng) * wd_sig[i];
            we_raw[i] += next_standard_normal(&mut rng) * we_sig[i];
        }
        wd_raw[0] = 0.55 * wd_raw[0] + 0.45 * sleep_need_hours;
        we_raw[0] = 0.55 * we_raw[0] + 0.45 * (sleep_need_hours + 0.85);

        let weekday_budget =
            AtusDayBudget::from_array(project_bounded_simplex(wd_raw, 24.0, lo, hi));
        let weekend_budget =
            AtusDayBudget::from_array(project_bounded_simplex(we_raw, 24.0, lo, hi));

        // CEX/FoodAPS income & housing conditioned on quintile + urbanicity.
        let q = &self.cex_foodaps_by_quintile
            [income_quintile.min(self.cex_foodaps_by_quintile.len() - 1)];
        let (urb_inc_mult, urb_house_delta, urb_away_delta) = match urbanicity {
            UrbanicityTier::MetroCore => (1.08_f32, 0.03_f32, 0.055_f32),
            UrbanicityTier::Suburban => (1.05, 0.0, 0.005),
            UrbanicityTier::RuralTown => (0.86, -0.04, -0.055),
        };
        let annual_income_usd = ((q.median_income_usd as f32) * urb_inc_mult
            + next_standard_normal(&mut rng) * (q.median_income_usd as f32) * 0.14)
            .max(14_000.0);
        let housing_share =
            (q.housing_share + urb_house_delta + next_standard_normal(&mut rng) * 0.035)
                .clamp(0.14, 0.58);
        let food_away_pct = (q.dining_away_pct_of_food
            + urb_away_delta
            + (ocean.openness - 0.5) * 0.08
            + next_standard_normal(&mut rng) * 0.05)
            .clamp(0.08, 0.82);

        CalibratedResidentProfile {
            seed,
            age_band,
            household_size,
            income_quintile,
            urbanicity,
            employment,
            ocean,
            sleep_need_hours,
            habitual_caffeine_mg,
            weekday_budget,
            weekend_budget,
            annual_income_usd,
            housing_share,
            food_away_pct,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pearson_r(xs: &[f32], ys: &[f32]) -> f32 {
        let n = xs.len() as f32;
        let mx: f32 = xs.iter().sum::<f32>() / n;
        let my: f32 = ys.iter().sum::<f32>() / n;
        let mut num = 0.0_f32;
        let mut dx = 0.0_f32;
        let mut dy = 0.0_f32;
        for (&x, &y) in xs.iter().zip(ys.iter()) {
            let a = x - mx;
            let b = y - my;
            num += a * b;
            dx += a * a;
            dy += b * b;
        }
        num / (dx.sqrt() * dy.sqrt()).max(1e-8)
    }

    #[test]
    fn embedded_empirical_survey_priors_load_cleanly_and_obey_atus_foodaps_and_bea_laws() {
        let priors = EmpiricalSurveyPriors::global();
        assert_eq!(priors.schema_version, 1);
        assert!(priors.calibration_audit.all_gates_passed);
        assert!(priors.calibration_audit.acs_hh_size_tvd <= 0.015);
        assert!(priors.calibration_audit.acs_income_quintile_tvd <= 0.015);
        assert_eq!(priors.ipf_5d_flat_probs.len(), 1125);
        assert_eq!(priors.copula_7d_cholesky_lower.len(), 7);

        // ATUS weekday & weekend conservation == 24.0 h
        let wd_sum = priors.atus_24h_benchmarks.weekday_employed.total_hours();
        assert!((wd_sum - 24.0).abs() < 1e-3, "weekday sum={wd_sum}");

        // FoodAPS dining-away budget climbs strictly from Q1 -> Q5
        let (h1, a1) = priors.weekly_food_budget_cents(0);
        let (h5, a5) = priors.weekly_food_budget_cents(4);
        assert!(h1 > 0 && a1 > 0);
        assert!(
            a5 > a1 * 4,
            "Q5 weekly dining-out ({a5}) should greatly exceed Q1 ({a1})"
        );
        assert!(h5 > h1);

        // Sample 1000 deterministic Illinois households and verify full 1..=5 size coverage
        let mut sizes = [0u32; 5];
        for i in 0..1000 {
            let (sz, q) = priors.sample_household_cell(i as f32 / 1000.0);
            assert!((1..=5).contains(&sz));
            assert!(q < 5);
            sizes[(sz - 1) as usize] += 1;
        }
        assert!(sizes.iter().all(|&c| c >= 50));
    }

    #[test]
    fn sampled_4000_calibrated_residents_preserve_5d_copula_ocean_and_exact_24h_simplex() {
        let priors = EmpiricalSurveyPriors::global();
        let n = 4000usize;
        let mut o_v = Vec::with_capacity(n);
        let mut c_v = Vec::with_capacity(n);
        let mut e_v = Vec::with_capacity(n);
        let mut a_v = Vec::with_capacity(n);
        let mut n_v = Vec::with_capacity(n);
        let mut abstainers = 0usize;
        let mut caff_sum = 0.0_f32;
        let mut caff_consumers = 0usize;
        let mut max_24h_err = 0.0_f32;
        let mut emp_counts = [0usize; 3];
        let mut urb_counts = [0usize; 3];

        for i in 0..n {
            let p = priors.sample_calibrated_resident(10_000 + i as u64);
            o_v.push(p.ocean.openness);
            c_v.push(p.ocean.conscientiousness);
            e_v.push(p.ocean.extraversion);
            a_v.push(p.ocean.agreeableness);
            n_v.push(p.ocean.neuroticism);
            emp_counts[p.employment.index()] += 1;
            urb_counts[p.urbanicity.index()] += 1;
            if p.habitual_caffeine_mg <= 0.0 {
                abstainers += 1;
            } else {
                caff_sum += p.habitual_caffeine_mg;
                caff_consumers += 1;
            }
            max_24h_err = max_24h_err
                .max((p.weekday_budget.total_hours() - 24.0).abs())
                .max((p.weekend_budget.total_hours() - 24.0).abs());
        }

        // Exact individual 24.000 h conservation across all 4,000 residents!
        assert!(
            max_24h_err < 1e-4,
            "max 24h simplex violation={max_24h_err}"
        );
        // Copula correlation fidelity on key IPIP-NEO pairs
        let r_cn = pearson_r(&c_v, &n_v);
        let r_eo = pearson_r(&e_v, &o_v);
        let r_ac = pearson_r(&a_v, &c_v);
        assert!(
            r_cn < -0.24,
            "Expected negative r(C,N) ~ -0.34, got {r_cn:.3}"
        );
        assert!(
            r_eo > 0.14,
            "Expected positive r(E,O) ~ +0.24, got {r_eo:.3}"
        );
        assert!(
            r_ac > 0.17,
            "Expected positive r(A,C) ~ +0.27, got {r_ac:.3}"
        );
        // Zero-inflated NHANES caffeine distribution
        let abst_pct = abstainers as f32 / n as f32;
        let cons_mean = caff_sum / caff_consumers.max(1) as f32;
        assert!(
            (0.10..=0.22).contains(&abst_pct),
            "abstainer share={abst_pct:.3}"
        );
        assert!(
            (130.0..=210.0).contains(&cons_mean),
            "consumer mean mg={cons_mean:.1}"
        );
        // Full 5D urbanicity & employment coverage
        assert!(emp_counts.iter().all(|&c| c > 700));
        assert!(urb_counts.iter().all(|&c| c > 600));
    }
}
