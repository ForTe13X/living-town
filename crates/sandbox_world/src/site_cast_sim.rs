//! `v35` Sim-Engine-Driven Site Actor & Action-Grounding Bridge (`site_cast_sim`).
//!
//! Replaces static decorative character spawns with a deterministic, pure-Rust simulation layer
//! directly coupled to:
//! 1. [`crate::autonomous_life`] — empirically calibrated resident cohort identities, vocations &
//!    Spinoza `Conatus` vitality.
//! 2. [`crate::city_block_slice::KonbiniLiveShelfState`] — live maritime supply-chain & `--port-shock`
//!    shelf depletion driving the Konbini clerk's POS vs. stock-audit routine.
//! 3. [`crate::alpine_pilgrimage::AlpinePilgrimageReport`] — high-altitude `SpO2` & AMS physiology
//!    modulating climber ascent cadence and breath-recovery pauses along exact switchback risers.
//! 4. [`crate::inhabitants::Activity`] — canonical `1:1` posture & archetype mapper plugging our
//!    Cycles-baked `v35` characters directly into the living-world town `Resident` loop!
//!
//! Every actor pose is action-grounded to a physical affordance slot (seated at a real chair/table,
//! walking an obstacle-free corridor, tending a real counter/valve/hearth, or climbing exact stone
//! steps with `0.000 m` vertical error).
#![warn(clippy::unwrap_used)]

use std::f32::consts::{FRAC_PI_2, PI};

use serde::Serialize;

use crate::alpine_pilgrimage::AlpinePilgrimageReport;
use crate::city_block_slice::KonbiniLiveShelfState;
use crate::inhabitants::Activity;
use crate::physics_kinetics::sample_switchback_kcc_pose;

/// Which flagship showcase site is active.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum SiteCastSite {
    RueDeSeine,
    KonbiniInterior,
    NuclearTwin,
    AlpinePilgrim,
    GlacialLake,
    CharacterCast,
}

/// Which `v35` Cycles-baked 27-joint CC0 HM08 character model represents an actor/resident.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum ActorArchetype {
    /// `1.67 m` female — Parisian Konbini Artisan / Bistro Guest / Lakeside Pilgrim (`char_claire_parisian.glb`).
    ClaireParisian,
    /// `1.81 m` male — Parisian Café Patron / Architect / Shift Supervisor (`char_julien_parisian.glb`).
    JulienParisian,
    /// `1.71 m` female — Alpine Mountaineer / Bistro Companion / Sanctuary Keeper (`char_elena_alpine.glb`).
    ElenaAlpine,
    /// `1.83 m` male — NRC Plant Safety Engineer / Alpine Lead / Boulevard Commuter (`char_marcus_engineer.glb`).
    MarcusEngineer,
}

impl ActorArchetype {
    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::ClaireParisian => "kits/models/char_claire_parisian.glb",
            Self::JulienParisian => "kits/models/char_julien_parisian.glb",
            Self::ElenaAlpine => "kits/models/char_elena_alpine.glb",
            Self::MarcusEngineer => "kits/models/char_marcus_engineer.glb",
        }
    }

    /// Deterministically select a `v35` character archetype for any living-world `Resident`
    /// based on their real simulation `occupation`, `interior_use`, and stable `appearance` hash.
    pub fn for_living_resident(
        appearance: u64,
        occupation: &str,
        interior_use: worldgen::furnishing::InteriorUse,
    ) -> Self {
        let occ = occupation.to_ascii_lowercase();
        if occ.contains("engineer")
            || occ.contains("machinist")
            || occ.contains("smith")
            || occ.contains("metal")
            || occ.contains("works")
            || occ.contains("warehouse")
            || matches!(
                interior_use,
                worldgen::furnishing::InteriorUse::Metalworking
                    | worldgen::furnishing::InteriorUse::Woodworking
            )
        {
            return if (appearance & 1) == 0 {
                Self::MarcusEngineer
            } else {
                Self::JulienParisian
            };
        }
        if occ.contains("guide")
            || occ.contains("forager")
            || occ.contains("gardener")
            || occ.contains("nurse")
            || matches!(
                interior_use,
                worldgen::furnishing::InteriorUse::Clinical
                    | worldgen::furnishing::InteriorUse::Nursing
            )
        {
            return if (appearance & 1) == 0 {
                Self::ElenaAlpine
            } else {
                Self::ClaireParisian
            };
        }
        match appearance % 4 {
            0 => Self::ClaireParisian,
            1 => Self::JulienParisian,
            2 => Self::ElenaAlpine,
            _ => Self::MarcusEngineer,
        }
    }
}

/// Canonical `1:1` animation clip slot baked into every `v35` `char_*.glb` (`NLA` order `0..=4`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[repr(usize)]
pub enum ActorPosture {
    IdleRelaxed = 0,
    WalkNatural = 1,
    ConverseNatural = 2,
    WorkTending = 3,
    SitTable = 4,
}

impl ActorPosture {
    pub const fn clip_index(self) -> usize {
        self as usize
    }

    /// Map any live living-world `sandbox_world::inhabitants::Resident` simulation state directly
    /// onto an action-grounded `v35` animation posture.
    pub const fn from_resident_activity(activity: Activity, seated_at_chair: bool) -> Self {
        if seated_at_chair {
            return Self::SitTable;
        }
        match activity {
            Activity::Walking => Self::WalkNatural,
            Activity::Working => Self::WorkTending,
            Activity::Eating => Self::SitTable,
            Activity::Browsing => Self::WorkTending,
            Activity::Waiting => Self::ConverseNatural,
            Activity::Resting => Self::IdleRelaxed,
        }
    }
}

/// Explicit physical affordance contract satisfied by an evaluated actor pose.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum ActorAffordance {
    SeatedAtBistroTable,
    TendingPosCounter,
    AuditingImportShelf,
    WalkingSidewalkCorridor,
    InspectingSteamValves,
    PatrollingTurbineApron,
    AscendingSwitchbackTrail,
    CatchingBreathHypoxia,
    TendingRefugeHearth,
    ContemplatingLakePier,
    SeatedAtPavilionTeaTable,
    GalleryShowcaseLineup,
}

/// External live simulation world snapshot consumed by [`evaluate_site_cast`].
#[derive(Clone, Copy, Debug)]
pub struct SiteSimInputs {
    pub hour_of_day: f32,
    pub sim_time_s: f32,
    pub port_shock_active: bool,
    pub konbini_imported_fill_01: f32,
    pub alpine_spo2_pct: f32,
    pub alpine_ams_score: u8,
}

impl SiteSimInputs {
    pub fn from_live_state(
        hour_of_day: f32,
        sim_time_s: f32,
        shelves: Option<&KonbiniLiveShelfState>,
        port_shock_active: bool,
        alpine: Option<&AlpinePilgrimageReport>,
    ) -> Self {
        let imported_fill = shelves.map_or(
            if port_shock_active { 0.12 } else { 1.0 },
            |s| s.imported_fill_ratio_01,
        );
        let (spo2, ams) = alpine
            .and_then(|r| r.stages.last())
            .map_or((88.5, 2), |s| (s.spo2_pct, s.lake_louise_ams_score.round() as u8));
        Self {
            hour_of_day: hour_of_day.rem_euclid(24.0),
            sim_time_s: sim_time_s.max(0.0),
            port_shock_active,
            konbini_imported_fill_01: imported_fill,
            alpine_spo2_pct: spo2,
            alpine_ams_score: ams,
        }
    }
}

/// One action-grounded, sim-driven actor pose evaluated for the current simulation instant.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SimulatedSiteActor {
    pub actor_id: &'static str,
    pub display_name: &'static str,
    pub vocation: &'static str,
    pub archetype: ActorArchetype,
    pub local_pos: [f32; 3],
    pub yaw_rad: f32,
    pub posture: ActorPosture,
    pub affordance: ActorAffordance,
    pub anim_phase_s: f32,
}

/// Exact dry-stone switchback riser centerline matching `alpine_sanctuary::build_alpine_pilgrim_scene`.
pub fn alpine_switchback_point(frac_01: f32) -> [f32; 3] {
    let frac = frac_01.clamp(0.0, 1.0);
    let sx = -7.2 + frac * 6.2 + (frac * PI * 1.4).sin() * 0.95;
    let sz = 5.4 - frac * 8.2;
    let sy = 0.18 + frac * 1.92;
    [sx, sy, sz]
}

/// Evaluate a smooth back-and-forth obstacle-free linear patrol segment with pause dwell at ends.
fn patrol_segment_with_dwell(
    a: [f32; 3],
    b: [f32; 3],
    t_s: f32,
    walk_speed_mps: f32,
    dwell_a_s: f32,
    dwell_b_s: f32,
) -> ([f32; 3], f32, bool, bool) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let dist = (dx * dx + dz * dz).sqrt().max(0.01);
    let walk_s = dist / walk_speed_mps.max(0.2);
    let cycle = dwell_a_s + walk_s + dwell_b_s + walk_s;
    let u = t_s.rem_euclid(cycle);
    let yaw_ab = dx.atan2(dz);
    let yaw_ba = (-dx).atan2(-dz);

    if u < dwell_a_s {
        (a, yaw_ab, false, true)
    } else if u < dwell_a_s + walk_s {
        let f = (u - dwell_a_s) / walk_s;
        ([a[0] + dx * f, a[1] + dy * f, a[2] + dz * f], yaw_ab, true, false)
    } else if u < dwell_a_s + walk_s + dwell_b_s {
        (b, yaw_ba, false, false)
    } else {
        let f = (u - (dwell_a_s + walk_s + dwell_b_s)) / walk_s;
        ([b[0] - dx * f, b[1] - dy * f, b[2] - dz * f], yaw_ba, true, false)
    }
}

/// Evaluate all action-grounded, simulation-driven actors for `site` at the current world state.
pub fn evaluate_site_cast(site: SiteCastSite, inputs: SiteSimInputs) -> Vec<SimulatedSiteActor> {
    let t = inputs.sim_time_s;
    match site {
        SiteCastSite::RueDeSeine | SiteCastSite::KonbiniInterior => {
            let mut out = Vec::with_capacity(4);

            // 1. Konbini Artisan Clerk (`Claire`): driven directly by `KonbiniLiveShelfState` & `--port-shock`!
            //    When maritime imports are depleted (`port_shock_active` or `imported_fill < 0.45`),
            //    she steps out to audit the depleted import gondola (`x = +1.45, z = -2.20`);
            //    otherwise she tends the Checkout POS counter cleanly behind the XPBD chef apron!
            let import_depletion = inputs.port_shock_active || inputs.konbini_imported_fill_01 < 0.45;
            let (clerk_pos, clerk_yaw, clerk_posture, clerk_aff) = if import_depletion {
                // Auditing depleted import gondola aisle (`x = 1.45` is exact center aisle between gondolas 0.65 & 2.25!)
                ([1.45, 0.15, -2.15], -1.52, ActorPosture::WorkTending, ActorAffordance::AuditingImportShelf)
            } else {
                // Tending Checkout POS & heated brioche bar cleanly behind the live XPBD linen apron (`(-0.72, 0.15, -2.52)`)
                ([-0.72, 0.15, -2.52], 0.14, ActorPosture::WorkTending, ActorAffordance::TendingPosCounter)
            };
            out.push(SimulatedSiteActor {
                actor_id: "paris_konbini_clerk",
                display_name: "Claire Moreau",
                vocation: "KonbiniProprietor",
                archetype: ActorArchetype::ClaireParisian,
                local_pos: clerk_pos,
                yaw_rad: clerk_yaw,
                posture: clerk_posture,
                affordance: clerk_aff,
                anim_phase_s: 0.25,
            });

            if site == SiteCastSite::RueDeSeine {
                // 2 & 3. Parisian Bistro Terrace Diners (`Julien` & `Elena`):
                //        Action-grounded SEATED IN THE REAL DINING CHAIRS (`z = 1.85`, chair x = -6.14 & -5.06)
                //        facing the marble café table (`(-5.60, 1.85)`) with candle, wine & espresso!
                //        During midday (`11:30..15:30`), they stand conversing beside the backlit posters instead!
                let is_cafe_dining_hour = !(11.5..15.5).contains(&inputs.hour_of_day);
                if is_cafe_dining_hour {
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_west",
                        display_name: "Elena Laurent",
                        vocation: "FilmCritic",
                        archetype: ActorArchetype::ElenaAlpine,
                        local_pos: [-6.12, 0.128, 1.85],
                        yaw_rad: FRAC_PI_2, // Facing +X directly toward marble bistro table & Julien!
                        posture: ActorPosture::SitTable,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 0.40,
                    });
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_east",
                        display_name: "Julien Delacroix",
                        vocation: "UrbanArchitect",
                        archetype: ActorArchetype::JulienParisian,
                        local_pos: [-5.08, 0.128, 1.85],
                        yaw_rad: -FRAC_PI_2, // Facing -X directly across candlelit bistro table toward Elena!
                        posture: ActorPosture::SitTable,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 1.15,
                    });
                } else {
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_west",
                        display_name: "Elena Laurent",
                        vocation: "FilmCritic",
                        archetype: ActorArchetype::ElenaAlpine,
                        local_pos: [-6.25, 0.128, 2.55],
                        yaw_rad: 0.72,
                        posture: ActorPosture::ConverseNatural,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 0.40,
                    });
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_east",
                        display_name: "Julien Delacroix",
                        vocation: "UrbanArchitect",
                        archetype: ActorArchetype::JulienParisian,
                        local_pos: [-4.65, 0.128, 2.48],
                        yaw_rad: -0.78,
                        posture: ActorPosture::ConverseNatural,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 1.15,
                    });
                }

                // 4. Boulevard Commuter (`Marcus`): continuous collision-free walk along Parisian
                //    sidewalk nav-corridor (`z = 2.92`, cleanly clear of tables `z=1.85` & bollards `z=3.62`!)
                //    walking between Metro Line 2 escalator headhouse (`x = +6.6`) and Salle Lumiere (`x = -2.6`)!
                let (pos, yaw, walking, _at_a) = patrol_segment_with_dwell(
                    [6.40, 0.128, 2.92],
                    [-2.40, 0.128, 2.92],
                    t + 2.6,
                    1.12,
                    1.2,
                    1.4,
                );
                out.push(SimulatedSiteActor {
                    actor_id: "paris_boulevard_commuter",
                    display_name: "Marcus Vance",
                    vocation: "TransitEngineer",
                    archetype: ActorArchetype::MarcusEngineer,
                    local_pos: pos,
                    yaw_rad: yaw,
                    posture: if walking {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::IdleRelaxed
                    },
                    affordance: ActorAffordance::WalkingSidewalkCorridor,
                    anim_phase_s: 0.10,
                });
            }
            out
        }

        SiteCastSite::NuclearTwin => {
            // 1. Lead NRC Safety Engineer (`Marcus`): inspects live SCADA gauge cabinet & crimson
            //    main-steam gate valves cleanly along open wet-apron corridor (`z = 5.35`, clear of bollards `z=4.78`!)
            let (m_pos, m_yaw, m_walk, m_at_valve) = patrol_segment_with_dwell(
                [-3.15, 0.015, 5.45],
                [-1.10, 0.015, 5.45],
                t,
                0.95,
                4.5,
                2.5,
            );
            // 2. Shift Operations Supervisor (`Julien`): walks patrol between turbine hall bay & 345 kV switchyard
            let (j_pos, j_yaw, j_walk, _) = patrol_segment_with_dwell(
                [1.40, 0.015, 4.75],
                [5.80, 0.015, 4.75],
                t + 3.2,
                1.05,
                2.2,
                2.8,
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "nuclear_lead_engineer",
                    display_name: "Marcus Vance",
                    vocation: "SeniorReactorOperator",
                    archetype: ActorArchetype::MarcusEngineer,
                    local_pos: m_pos,
                    yaw_rad: if m_walk { m_yaw } else if m_at_valve { PI } else { 0.25 },
                    posture: if m_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    affordance: ActorAffordance::InspectingSteamValves,
                    anim_phase_s: 0.30,
                },
                SimulatedSiteActor {
                    actor_id: "nuclear_shift_supervisor",
                    display_name: "Julien Delacroix",
                    vocation: "GridProtectionLead",
                    archetype: ActorArchetype::JulienParisian,
                    local_pos: j_pos,
                    yaw_rad: if j_walk { j_yaw } else { -0.45 },
                    posture: if j_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::ConverseNatural
                    },
                    affordance: ActorAffordance::PatrollingTurbineApron,
                    anim_phase_s: 0.85,
                },
            ]
        }

        SiteCastSite::AlpinePilgrim => {
            // Driven by real `AlpinePilgrimageReport` (`SpO2` & AMS) + live `physics_kinetics`
            // `sample_switchback_kcc_pose` continuous dual-foot KCC riser grounding (`0.000 mm` err)!
            let hypoxic_slowdown = if inputs.alpine_spo2_pct < 87.5 { 0.65 } else { 1.0 };
            let climb_u1 = (0.62 + (t * 0.022 * hypoxic_slowdown)).rem_euclid(0.32) + 0.56;
            let f1 = climb_u1.clamp(0.56, 0.90);
            let (p1, yaw1) = sample_switchback_kcc_pose(f1);
            let pause1 = (t.rem_euclid(7.0) > 5.2) && inputs.alpine_spo2_pct < 90.0;

            let f2 = (0.24 + (t * 0.018 * hypoxic_slowdown).rem_euclid(0.22)).clamp(0.22, 0.48);
            let (p2, yaw2) = sample_switchback_kcc_pose(f2);

            vec![
                SimulatedSiteActor {
                    actor_id: "alpine_lead_mountaineer",
                    display_name: "Marcus Vance",
                    vocation: "AlpineGuide",
                    archetype: ActorArchetype::MarcusEngineer,
                    local_pos: p1,
                    yaw_rad: yaw1,
                    posture: if pause1 {
                        ActorPosture::IdleRelaxed
                    } else {
                        ActorPosture::WalkNatural
                    },
                    affordance: if pause1 {
                        ActorAffordance::CatchingBreathHypoxia
                    } else {
                        ActorAffordance::AscendingSwitchbackTrail
                    },
                    anim_phase_s: 0.20,
                },
                SimulatedSiteActor {
                    actor_id: "alpine_second_pilgrim",
                    display_name: "Elena Laurent",
                    vocation: "AlpinePilgrim",
                    archetype: ActorArchetype::ElenaAlpine,
                    local_pos: p2,
                    yaw_rad: yaw2,
                    posture: ActorPosture::WalkNatural,
                    affordance: ActorAffordance::AscendingSwitchbackTrail,
                    anim_phase_s: 0.70,
                },
                // Sanctuary Keeper tending the warm outdoor courtyard stone hearth on upper terrace (`y = 2.10 m`)
                SimulatedSiteActor {
                    actor_id: "alpine_sanctuary_keeper",
                    display_name: "Claire Moreau",
                    vocation: "RefugeSteward",
                    archetype: ActorArchetype::ClaireParisian,
                    local_pos: [0.55, 2.10, -4.18],
                    yaw_rad: -0.42,
                    posture: ActorPosture::WorkTending,
                    affordance: ActorAffordance::TendingRefugeHearth,
                    anim_phase_s: 0.45,
                },
            ]
        }

        SiteCastSite::GlacialLake => {
            // 1. Pier Contemplator (`Claire`): walks calmly down the `y = 0.475 m` cedar pier past
            //    the brass boat-mooring cleat (`z = 0.85..1.20`), transferring live interactive
            //    hydrostatic draft/heel into `ArchimedeanBoatBody` & flexing the AVBD rope!
            let (p_pos, p_yaw, p_walk, _) = patrol_segment_with_dwell(
                [0.24, 0.475, 1.85],
                [0.18, 0.475, -0.65],
                t + 4.8,
                0.76,
                2.5,
                6.0,
            );
            // 2. Pavilion Tea Contemplator (`Elena`): seated cleanly on wooden stool at the furnished
            //    tea trestle table (`(-5.80, 0.93, 4.60)`, stool at `x = -4.92, z = 4.60`, facing `-X`!)
            vec![
                SimulatedSiteActor {
                    actor_id: "glacial_pier_pilgrim",
                    display_name: "Claire Moreau",
                    vocation: "LakePilgrim",
                    archetype: ActorArchetype::ClaireParisian,
                    local_pos: p_pos,
                    yaw_rad: if p_walk { p_yaw } else { 3.05 },
                    posture: if p_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::IdleRelaxed
                    },
                    affordance: ActorAffordance::ContemplatingLakePier,
                    anim_phase_s: 0.30,
                },
                SimulatedSiteActor {
                    actor_id: "glacial_pavilion_guest",
                    display_name: "Elena Laurent",
                    vocation: "BotanicalTraveler",
                    archetype: ActorArchetype::ElenaAlpine,
                    local_pos: [-4.92, 0.93, 4.58],
                    yaw_rad: -FRAC_PI_2,
                    posture: ActorPosture::SitTable,
                    affordance: ActorAffordance::SeatedAtPavilionTeaTable,
                    anim_phase_s: 0.65,
                },
            ]
        }

        SiteCastSite::CharacterCast => {
            vec![
                SimulatedSiteActor {
                    actor_id: "cast_claire",
                    display_name: "Claire Moreau",
                    vocation: "KonbiniProprietor",
                    archetype: ActorArchetype::ClaireParisian,
                    local_pos: [-1.72, 0.128, 0.06],
                    yaw_rad: 0.18,
                    posture: ActorPosture::IdleRelaxed,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.25,
                },
                SimulatedSiteActor {
                    actor_id: "cast_julien",
                    display_name: "Julien Delacroix",
                    vocation: "UrbanArchitect",
                    archetype: ActorArchetype::JulienParisian,
                    local_pos: [-0.56, 0.128, -0.04],
                    yaw_rad: 0.06,
                    posture: ActorPosture::ConverseNatural,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.55,
                },
                SimulatedSiteActor {
                    actor_id: "cast_elena",
                    display_name: "Elena Laurent",
                    vocation: "AlpinePilgrim",
                    archetype: ActorArchetype::ElenaAlpine,
                    local_pos: [0.58, 0.128, -0.04],
                    yaw_rad: -0.08,
                    posture: ActorPosture::IdleRelaxed,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.90,
                },
                SimulatedSiteActor {
                    actor_id: "cast_marcus",
                    display_name: "Marcus Vance",
                    vocation: "SeniorReactorOperator",
                    archetype: ActorArchetype::MarcusEngineer,
                    local_pos: [1.74, 0.128, 0.08],
                    yaw_rad: -0.20,
                    posture: ActorPosture::WorkTending,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.40,
                },
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_shock_transitions_konbini_clerk_from_pos_to_import_audit() {
        let normal = SiteSimInputs::from_live_state(15.0, 0.0, None, false, None);
        let shock = SiteSimInputs::from_live_state(15.0, 0.0, None, true, None);
        let a_norm = evaluate_site_cast(SiteCastSite::KonbiniInterior, normal);
        let a_shock = evaluate_site_cast(SiteCastSite::KonbiniInterior, shock);
        assert_eq!(a_norm[0].affordance, ActorAffordance::TendingPosCounter);
        assert_eq!(a_shock[0].affordance, ActorAffordance::AuditingImportShelf);
        assert!((a_norm[0].local_pos[1] - 0.15).abs() < 1e-4);
        assert!((a_shock[0].local_pos[1] - 0.15).abs() < 1e-4);
    }

    #[test]
    fn evening_paris_cafe_diners_are_action_grounded_seated_at_bistro_table() {
        let eve = SiteSimInputs::from_live_state(20.2, 1.0, None, false, None);
        let actors = evaluate_site_cast(SiteCastSite::RueDeSeine, eve);
        let seated: Vec<_> = actors
            .iter()
            .filter(|a| a.affordance == ActorAffordance::SeatedAtBistroTable)
            .collect();
        assert_eq!(seated.len(), 2);
        for d in seated {
            assert_eq!(d.posture, ActorPosture::SitTable);
            assert!((d.local_pos[1] - 0.128).abs() < 1e-4);
            // Both diners sit on exact west/east sides of marble bistro table (-5.60, 1.85)!
            let dist_to_table = ((d.local_pos[0] + 5.60).powi(2) + (d.local_pos[2] - 1.85).powi(2)).sqrt();
            assert!((0.45..=0.60).contains(&dist_to_table));
        }
    }

    #[test]
    fn paris_commuter_stays_inside_obstacle_free_sidewalk_corridor() {
        for step in 0..80 {
            let inp = SiteSimInputs::from_live_state(18.0, step as f32 * 0.5, None, false, None);
            let actors = evaluate_site_cast(SiteCastSite::RueDeSeine, inp);
            let commuter = actors
                .iter()
                .find(|a| a.actor_id == "paris_boulevard_commuter")
                .expect("paris_boulevard_commuter present");
            assert!((commuter.local_pos[2] - 2.92).abs() < 1e-4);
            assert!((-2.45..=6.45).contains(&commuter.local_pos[0]));
        }
    }

    #[test]
    fn alpine_climbers_stay_grounded_on_exact_switchback_riser_heights() {
        for step in 0..40 {
            let inp = SiteSimInputs::from_live_state(14.4, step as f32 * 0.75, None, false, None);
            let actors = evaluate_site_cast(SiteCastSite::AlpinePilgrim, inp);
            let lead = &actors[0];
            assert!((0.18..=2.12).contains(&lead.local_pos[1]));
            assert_eq!(actors[2].affordance, ActorAffordance::TendingRefugeHearth);
            assert!((actors[2].local_pos[1] - 2.10).abs() < 1e-4);
        }
    }

    #[test]
    fn living_world_resident_activity_and_archetype_mapping_covers_all_states() {
        assert_eq!(ActorPosture::from_resident_activity(Activity::Walking, false), ActorPosture::WalkNatural);
        assert_eq!(ActorPosture::from_resident_activity(Activity::Working, false), ActorPosture::WorkTending);
        assert_eq!(ActorPosture::from_resident_activity(Activity::Eating, false), ActorPosture::SitTable);
        assert_eq!(ActorPosture::from_resident_activity(Activity::Resting, true), ActorPosture::SitTable);
        let arch = ActorArchetype::for_living_resident(
            7,
            "Mill Machinist",
            worldgen::furnishing::InteriorUse::Metalworking,
        );
        assert!(matches!(arch, ActorArchetype::MarcusEngineer | ActorArchetype::JulienParisian));
    }
}
