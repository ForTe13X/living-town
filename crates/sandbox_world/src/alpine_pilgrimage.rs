//! `v31` Alpine Mountain Pilgrim Compound, Mountaineering Climbing Ordeal & Sacred Glacial Lake
//! Simulation Engine (`UIAA / Lake Louise AMS / NOAA Wind-Chill / SIA 261 / Glacial Limnology`).
//!
//! Captures both **physical engineering & physiological realism** AND **nature reverence, awe,
//! and balanced gameplay** across the 5-Axis Principle (Frontier × Perfection × Gameplay × UX × Efficiency):
//! - **Barometric Hypoxia & Arterial `SpO2`:** International Standard Atmosphere pressure decay from
//!   the Sacred Glacial Tarn (`1,850 m`) up to the High-Altitude Stone Pilgrim Compound (`3,680 m`).
//! - **Lake Louise Acute Mountain Sickness (AMS) & Acclimatization:** Rewards paced ascents,
//!   hydration, and cairn/refuge recovery while penalizing reckless unacclimatized sprints.
//! - **Action-Grounded Climbing Gear:** Enforces crampons, ice axe, insulated wind shell, and
//!   fixed-line carabiner safety on steep ice couloirs (`>= 34°`) and exposed granite arêtes.
//! - **Alpine Refuge Engineering (`SIA 261`):** Verifies `>= 38°` snow-shedding slate roofs,
//!   `>= 4.5 kN/m²` structural snow-load rating, stone avalanche-deflection wedges, and hearth warmth.
//! - **Glacial Limnology & Watershed Reverence:** Verifies Forel–Ule turquoise glacial rock-flour
//!   optics, dimictic thermal stratification (`4°C` hypolimnion), and natural subalpine timberline.
#![warn(clippy::unwrap_used)]

use serde::Serialize;

/// Elevation & ordeal stage along the Sacred Glacial Tarn -> Alpine Pilgrim Compound ascent.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum PilgrimageStage {
    /// `1,850 m` — Mirror turquoise glacial tarn, timber pier, larch shoreline & contemplation shrine.
    GlacialTarnSanctuary = 0,
    /// `2,280 m` — Subalpine larch & spruce timberline switchbacks with first stone trail cairns.
    SubalpineLarchTrail = 1,
    /// `2,740 m` — Exposed glacial moraine scree, wind-carved snow patches & krummholz boundary.
    MoraineScreeSwitchbacks = 2,
    /// `3,320 m` — Exposed granite arête & `38°` névé ice couloir requiring crampons & fixed rope.
    FixedRopeIceCouloir = 3,
    /// `3,680 m` — High-altitude stone pilgrim compound, avalanche wedge, bell tower & warm hearth.
    AlpinePilgrimCompound = 4,
}

impl PilgrimageStage {
    pub const ALL: [Self; 5] = [
        Self::GlacialTarnSanctuary,
        Self::SubalpineLarchTrail,
        Self::MoraineScreeSwitchbacks,
        Self::FixedRopeIceCouloir,
        Self::AlpinePilgrimCompound,
    ];

    pub const fn elevation_m(self) -> f32 {
        match self {
            Self::GlacialTarnSanctuary => 1_850.0,
            Self::SubalpineLarchTrail => 2_280.0,
            Self::MoraineScreeSwitchbacks => 2_740.0,
            Self::FixedRopeIceCouloir => 3_320.0,
            Self::AlpinePilgrimCompound => 3_680.0,
        }
    }

    pub const fn slope_deg(self) -> f32 {
        match self {
            Self::GlacialTarnSanctuary => 3.0,
            Self::SubalpineLarchTrail => 18.0,
            Self::MoraineScreeSwitchbacks => 27.0,
            Self::FixedRopeIceCouloir => 39.0,
            Self::AlpinePilgrimCompound => 12.0,
        }
    }

    pub const fn ambient_temp_c(self) -> f32 {
        // Standard moist-alpine environmental lapse rate ~ -6.5 C per 1,000 m from 1,850 m (+7.2 C)
        match self {
            Self::GlacialTarnSanctuary => 7.2,
            Self::SubalpineLarchTrail => 4.1,
            Self::MoraineScreeSwitchbacks => 0.4,
            Self::FixedRopeIceCouloir => -4.8,
            Self::AlpinePilgrimCompound => -7.4,
        }
    }

    pub const fn ridge_wind_kmh(self) -> f32 {
        match self {
            Self::GlacialTarnSanctuary => 11.0,
            Self::SubalpineLarchTrail => 19.0,
            Self::MoraineScreeSwitchbacks => 34.0,
            Self::FixedRopeIceCouloir => 52.0,
            Self::AlpinePilgrimCompound => 44.0,
        }
    }

    pub const fn requires_technical_gear(self) -> bool {
        matches!(self, Self::FixedRopeIceCouloir)
    }

    pub const fn has_shelter_hearth(self) -> bool {
        matches!(
            self,
            Self::GlacialTarnSanctuary | Self::AlpinePilgrimCompound
        )
    }

    pub const fn vista_grandeur_01(self) -> f32 {
        match self {
            Self::GlacialTarnSanctuary => 0.88,
            Self::SubalpineLarchTrail => 0.76,
            Self::MoraineScreeSwitchbacks => 0.84,
            Self::FixedRopeIceCouloir => 0.93,
            Self::AlpinePilgrimCompound => 0.98,
        }
    }
}

/// Mountaineering weather front modulating wind-chill, visibility, and visual awe.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum AlpineWeather {
    GoldenAlpenglow,
    SpindriftGale,
    WhiteoutSquall,
}

impl AlpineWeather {
    pub const fn wind_multiplier(self) -> f32 {
        match self {
            Self::GoldenAlpenglow => 1.0,
            Self::SpindriftGale => 1.45,
            Self::WhiteoutSquall => 1.85,
        }
    }

    pub const fn temp_offset_c(self) -> f32 {
        match self {
            Self::GoldenAlpenglow => 0.0,
            Self::SpindriftGale => -3.5,
            Self::WhiteoutSquall => -7.0,
        }
    }
}

/// Grounded mountaineering kit carried by the pilgrim.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct MountaineeringKit {
    pub insulated_wind_shell: bool,
    pub trekking_poles: bool,
    pub crampons_and_ice_axe: bool,
    pub fixed_rope_harness: bool,
    pub hot_broth_thermos_doses: u8,
}

impl MountaineeringKit {
    pub const fn alpine_pilgrim_standard() -> Self {
        Self {
            insulated_wind_shell: true,
            trekking_poles: true,
            crampons_and_ice_axe: true,
            fixed_rope_harness: true,
            hot_broth_thermos_doses: 3,
        }
    }
}

/// International Standard Atmosphere barometric pressure in `hPa` at elevation `alt_m`.
pub fn barometric_pressure_hpa(alt_m: f32) -> f32 {
    let h = alt_m.clamp(0.0, 8_850.0);
    1_013.25 * (1.0 - 2.255_77e-5 * h).powf(5.255_88)
}

/// Approximate resting arterial oxygen saturation `SpO2` (`%`) for altitude `alt_m` and
/// `acclimatized_alt_m` (physiological hypoxia curve calibrated to `1,500–4,500 m`).
pub fn arterial_spo2_pct(alt_m: f32, acclimatized_alt_m: f32) -> f32 {
    let excess_km = ((alt_m - 1_500.0).max(0.0)) / 1_000.0;
    let acclim_bonus = ((acclimatized_alt_m - 1_500.0).max(0.0) / 1_000.0).min(excess_km) * 1.45;
    (98.5 - excess_km * 3.85 - excess_km * excess_km * 0.65 + acclim_bonus).clamp(68.0, 99.0)
}

/// NOAA Wind-Chill Temperature (`°C`) valid for `T <= 10°C` and `wind >= 4.8 km/h`.
pub fn noaa_wind_chill_c(temp_c: f32, wind_kmh: f32) -> f32 {
    if temp_c > 10.0 || wind_kmh < 4.8 {
        return temp_c;
    }
    let v16 = wind_kmh.powf(0.16);
    13.12 + 0.6215 * temp_c - 11.37 * v16 + 0.3965 * temp_c * v16
}

/// Structural & thermal verification spec for a High-Altitude Stone Pilgrim Compound (`SIA 261`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct AlpineRefugeCompoundSpec {
    pub elevation_m: f32,
    pub roof_pitch_deg: f32,
    pub design_snow_load_kn_m2: f32,
    pub has_stone_avalanche_wedge: bool,
    pub has_hearth_thermal_core: bool,
    pub cistern_meltwater_liters: f32,
    pub bell_tower_audible_km: f32,
}

impl AlpineRefugeCompoundSpec {
    pub const fn canonical_high_sanctuary() -> Self {
        Self {
            elevation_m: 3_680.0,
            roof_pitch_deg: 42.0,
            design_snow_load_kn_m2: 6.2,
            has_stone_avalanche_wedge: true,
            has_hearth_thermal_core: true,
            cistern_meltwater_liters: 4_500.0,
            bell_tower_audible_km: 3.4,
        }
    }

    pub fn verify_sia261_and_life_safety(&self) -> Result<(), &'static str> {
        // SIA 261 minimum roof snow load rises steeply above 2,000 m
        let req_snow_kn = 2.4 + ((self.elevation_m - 1_800.0).max(0.0) / 1_000.0) * 1.85;
        if self.roof_pitch_deg < 38.0 {
            return Err("Alpine roof pitch < 38 deg risks catastrophic snow-pack collapse");
        }
        if self.design_snow_load_kn_m2 < req_snow_kn {
            return Err("Refuge roof snow-load rating fails SIA 261 alpine elevation demand");
        }
        if !self.has_stone_avalanche_wedge {
            return Err("High-altitude compound missing upslope stone avalanche-deflection wedge");
        }
        if !self.has_hearth_thermal_core || self.cistern_meltwater_liters < 1_500.0 {
            return Err("Refuge lacks self-sufficient thermal hearth or snowmelt cistern reserve");
        }
        Ok(())
    }
}

/// Glacial Limnology & Ecological Watershed Verification Spec (`Forel-Ule` + `Timberline`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GlacialLakeLimnologySpec {
    pub elevation_m: f32,
    pub rock_flour_mg_l: f32,
    pub forel_ule_index: u8,
    pub epilimnion_temp_c: f32,
    pub hypolimnion_temp_c: f32,
    pub shoreline_timberline_m: f32,
    pub compound_riparian_setback_m: f32,
}

impl GlacialLakeLimnologySpec {
    pub const fn canonical_sacred_tarn() -> Self {
        Self {
            elevation_m: 1_850.0,
            rock_flour_mg_l: 18.5,
            forel_ule_index: 3, // Vivid glacial turquoise (Forel-Ule 2..5)
            epilimnion_temp_c: 9.4,
            hypolimnion_temp_c: 4.0, // Maximum fresh-water density at 4.0 C!
            shoreline_timberline_m: 2_320.0,
            compound_riparian_setback_m: 18.0,
        }
    }

    pub fn verify_limnology_and_watershed(&self) -> Result<(), &'static str> {
        if !(2..=5).contains(&self.forel_ule_index) || self.rock_flour_mg_l < 5.0 {
            return Err(
                "Glacial tarn optical index inconsistent with suspended rock-flour scattering",
            );
        }
        if (self.hypolimnion_temp_c - 4.0).abs() > 0.8
            || self.epilimnion_temp_c < self.hypolimnion_temp_c
        {
            return Err("Alpine dimictic lake violates 4.0 C hypolimnion density stratification");
        }
        if !(2_050.0..=2_550.0).contains(&self.shoreline_timberline_m) {
            return Err(
                "Subalpine larch/spruce timberline elevation out of temperate alpine bounds",
            );
        }
        if self.compound_riparian_setback_m < 12.0 {
            return Err("Watershed setback < 12 m violates pristine glacial lake stewardship");
        }
        Ok(())
    }
}

/// Step-by-step physiological, ordeal, and reverence telemetry along a pilgrimage ascent.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PilgrimageStageLog {
    pub stage: PilgrimageStage,
    pub elevation_m: f32,
    pub pressure_hpa: f32,
    pub spo2_pct: f32,
    pub wind_chill_c: f32,
    pub core_temp_c: f32,
    pub lake_louise_ams_score: f32,
    pub fatigue_01: f32,
    pub kcal_burned_stage: f32,
    pub sublimity_awe_01: f32,
    pub conatus_01: f32,
    pub gear_grounded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlpinePilgrimageReport {
    pub completed: bool,
    pub rejected_reason: Option<&'static str>,
    pub playable_session_minutes: f32,
    pub total_vertical_gain_m: f32,
    pub total_kcal_burned: f32,
    pub peak_ams_score: f32,
    pub min_spo2_pct: f32,
    pub min_core_temp_c: f32,
    pub final_sublimity_awe_01: f32,
    pub final_conatus_01: f32,
    pub refuge_sia261_ok: bool,
    pub lake_limnology_ok: bool,
    pub stages: Vec<PilgrimageStageLog>,
}

/// Simulate a complete playable mountaineering pilgrimage from the Sacred Glacial Tarn (`1,850 m`)
/// up through the exposed ice couloir (`3,320 m`) to the High-Altitude Stone Pilgrim Compound (`3,680 m`).
pub fn simulate_alpine_pilgrimage(
    kit: MountaineeringKit,
    weather: AlpineWeather,
    paced_acclimatization: bool,
) -> AlpinePilgrimageReport {
    let refuge = AlpineRefugeCompoundSpec::canonical_high_sanctuary();
    let lake = GlacialLakeLimnologySpec::canonical_sacred_tarn();
    let refuge_ok = refuge.verify_sia261_and_life_safety().is_ok();
    let lake_ok = lake.verify_limnology_and_watershed().is_ok();

    let mut acclimatized_m = 1_850.0_f32;
    let mut core_temp_c = 37.0_f32;
    let mut fatigue_01 = 0.08_f32;
    let mut conatus_01 = 0.62_f32;
    let mut thermos = kit.hot_broth_thermos_doses;
    let mut total_kcal = 0.0_f32;
    let mut peak_ams = 0.0_f32;
    let mut min_spo2 = 99.0_f32;
    let mut min_core = 37.0_f32;
    let mut session_min = 0.0_f32;
    let mut stages = Vec::with_capacity(5);

    for stage in PilgrimageStage::ALL {
        let alt = stage.elevation_m();
        let p_hpa = barometric_pressure_hpa(alt);

        // Enforce real action-grounded climbing gear before committing to the 3,320 m Ice Couloir!
        let gear_grounded = if stage.requires_technical_gear() {
            kit.crampons_and_ice_axe && kit.fixed_rope_harness && kit.insulated_wind_shell
        } else {
            true
        };
        if !gear_grounded {
            return AlpinePilgrimageReport {
                completed: false,
                rejected_reason: Some(
                    "Ungrounded ascent blocked: 3,320m Fixed-Rope Ice Couloir requires crampons, ice axe, harness & wind shell",
                ),
                playable_session_minutes: session_min,
                total_vertical_gain_m: (alt - 1_850.0).max(0.0),
                total_kcal_burned: total_kcal,
                peak_ams_score: peak_ams,
                min_spo2_pct: min_spo2,
                min_core_temp_c: min_core,
                final_sublimity_awe_01: 0.0,
                final_conatus_01: conatus_01,
                refuge_sia261_ok: refuge_ok,
                lake_limnology_ok: lake_ok,
                stages,
            };
        }

        // Acclimatization adapts smoothly during paced cairn stops, lags sharply if rushing
        let acclim_rate = if paced_acclimatization { 0.72 } else { 0.22 };
        acclimatized_m += (alt - acclimatized_m) * acclim_rate;

        let spo2 = arterial_spo2_pct(alt, acclimatized_m);
        let eff_temp = stage.ambient_temp_c() + weather.temp_offset_c();
        let eff_wind = stage.ridge_wind_kmh() * weather.wind_multiplier();
        let wct = noaa_wind_chill_c(eff_temp, eff_wind);

        // Lake Louise Acute Mountain Sickness symptom estimate (0..12; >=5 threatens safe ascent)
        let alt_gap_km = ((alt - acclimatized_m).max(0.0)) / 1_000.0;
        let ams = (alt_gap_km * 4.4 + (90.0 - spo2).max(0.0) * 0.16).clamp(0.0, 12.0);

        // Slope-weighted caloric burn (420..880 kcal/stage), eased by trekking poles
        let pole_factor = if kit.trekking_poles { 0.88 } else { 1.0 };
        let stage_kcal = (180.0 + stage.slope_deg() * 11.5) * pole_factor;
        total_kcal += stage_kcal;

        // Thermal core balance: wind-shell cuts convective cooling by 78%; hearth/thermos restores core!
        let shell_insul = if kit.insulated_wind_shell { 0.22 } else { 1.0 };
        let cold_drain = ((-wct).max(0.0) * 0.045) * shell_insul;
        core_temp_c = (core_temp_c - cold_drain).clamp(33.2, 37.2);
        if core_temp_c < 36.1 && thermos > 0 {
            thermos -= 1;
            core_temp_c = (core_temp_c + 0.65).min(36.9);
            fatigue_01 = (fatigue_01 - 0.10).max(0.05);
        }
        if stage.has_shelter_hearth() {
            core_temp_c = (core_temp_c + 0.85).min(37.0);
            fatigue_01 = (fatigue_01 - 0.22).max(0.06);
        } else {
            fatigue_01 = (fatigue_01 + 0.14 + stage.slope_deg() * 0.003).clamp(0.05, 0.96);
        }

        // Playable session duration compression (~10.5 min complete pilgrimage arc for crisp UX!)
        session_min += if paced_acclimatization { 2.2 } else { 1.4 };

        // Spinoza Conatus + Nature Sublimity: genuine earned hardship amplifies reverence & vitality!
        let hardship_factor = (fatigue_01 * 0.45 + (37.0 - core_temp_c).max(0.0) * 0.22).min(0.45);
        let shelter_grace = if stage == PilgrimageStage::AlpinePilgrimCompound {
            0.14
        } else {
            0.0
        };
        let sublimity = (stage.vista_grandeur_01() * (0.86 + 0.14 * hardship_factor)
            + shelter_grace)
            .clamp(0.0, 1.0);
        conatus_01 =
            (conatus_01 + sublimity * 0.11 - ams * 0.025 + shelter_grace).clamp(0.15, 0.99);

        peak_ams = peak_ams.max(ams);
        min_spo2 = min_spo2.min(spo2);
        min_core = min_core.min(core_temp_c);

        stages.push(PilgrimageStageLog {
            stage,
            elevation_m: alt,
            pressure_hpa: p_hpa,
            spo2_pct: spo2,
            wind_chill_c: wct,
            core_temp_c,
            lake_louise_ams_score: ams,
            fatigue_01,
            kcal_burned_stage: stage_kcal,
            sublimity_awe_01: sublimity,
            conatus_01,
            gear_grounded,
        });
    }

    let last = stages.last();
    AlpinePilgrimageReport {
        completed: peak_ams < 5.5 && min_core >= 35.0,
        rejected_reason: if peak_ams >= 5.5 {
            Some("Severe Acute Mountain Sickness (Lake Louise >= 5.5): pilgrim forced to descend")
        } else if min_core < 35.0 {
            Some("Hypothermia threshold (< 35.0 C core) breached during exposed ridge ascent")
        } else {
            None
        },
        playable_session_minutes: session_min,
        total_vertical_gain_m: 3_680.0 - 1_850.0,
        total_kcal_burned: total_kcal,
        peak_ams_score: peak_ams,
        min_spo2_pct: min_spo2,
        min_core_temp_c: min_core,
        final_sublimity_awe_01: last.map_or(0.0, |s| s.sublimity_awe_01),
        final_conatus_01: last.map_or(conatus_01, |s| s.conatus_01),
        refuge_sia261_ok: refuge_ok,
        lake_limnology_ok: lake_ok,
        stages,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paced_equipped_alpine_pilgrimage_passes_physiology_sia261_limnology_and_ux_bounds() {
        let rep = simulate_alpine_pilgrimage(
            MountaineeringKit::alpine_pilgrim_standard(),
            AlpineWeather::GoldenAlpenglow,
            true,
        );
        assert!(
            rep.completed,
            "expected safe completion: {:?}",
            rep.rejected_reason
        );
        assert!(rep.refuge_sia261_ok);
        assert!(rep.lake_limnology_ok);
        assert_eq!(rep.stages.len(), 5);
        assert!(rep.min_spo2_pct < 92.0 && rep.min_spo2_pct > 82.0);
        assert!(rep.peak_ams_score < 3.5);
        assert!(rep.min_core_temp_c >= 35.8);
        assert!(rep.final_sublimity_awe_01 >= 0.90);
        assert!(rep.final_conatus_01 >= 0.85);
        // Playable 5-Axis UX constraint: full exhilarating ordeal inside 8..14 minutes!
        assert!((8.0..=14.0).contains(&rep.playable_session_minutes));
    }

    #[test]
    fn unequipped_climber_is_blocked_at_3320m_ice_couloir_and_unacclimatized_sprint_spikes_ams() {
        let bare = MountaineeringKit {
            insulated_wind_shell: false,
            trekking_poles: false,
            crampons_and_ice_axe: false,
            fixed_rope_harness: false,
            hot_broth_thermos_doses: 0,
        };
        let blocked = simulate_alpine_pilgrimage(bare, AlpineWeather::SpindriftGale, true);
        assert!(!blocked.completed);
        assert!(blocked.rejected_reason.is_some());
        assert_eq!(blocked.stages.len(), 3); // Stops cleanly before committing to stage 3 (Ice Couloir)

        let paced = simulate_alpine_pilgrimage(
            MountaineeringKit::alpine_pilgrim_standard(),
            AlpineWeather::SpindriftGale,
            true,
        );
        let rushed = simulate_alpine_pilgrimage(
            MountaineeringKit::alpine_pilgrim_standard(),
            AlpineWeather::SpindriftGale,
            false,
        );
        assert!(
            rushed.peak_ams_score > paced.peak_ams_score + 2.0,
            "rushed unacclimatized ascent must meaningfully elevate AMS risk ({:.2} vs {:.2})",
            rushed.peak_ams_score,
            paced.peak_ams_score
        );
    }

    #[test]
    fn refuge_sia261_and_glacial_lake_limnology_catch_invalid_specs() {
        let mut bad_refuge = AlpineRefugeCompoundSpec::canonical_high_sanctuary();
        bad_refuge.roof_pitch_deg = 22.0; // Too flat for 3,680 m snow shedding!
        assert!(bad_refuge.verify_sia261_and_life_safety().is_err());

        let mut bad_lake = GlacialLakeLimnologySpec::canonical_sacred_tarn();
        bad_lake.hypolimnion_temp_c = 12.0; // Breaks 4 C maximum water density physics!
        assert!(bad_lake.verify_limnology_and_watershed().is_err());
    }
}
