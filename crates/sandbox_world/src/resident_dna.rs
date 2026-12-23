//! `v49` (`CharGen-ECS v2.1`) 64-Byte Cache-Line Deterministic `ResidentDNA`.
//!
//! Every simulated resident across `100k–20M` population carries one `64`-byte `Copy`
//! genotype/wardrobe/personality descriptor deterministically derived from persistent
//! world identity, enabling zero-clone modular CC0 character assembly, native
//! [`SynthesisOptions`] constraint evaluation (`0/10k` male skirt/heel invariants),
//! `45°` A-pose shoulder corrective rigging ([`compute_shoulder_correctives_v21`]),
//! and dynamic weather/work/evening contextual dressing with `SLSAVE01` binary compatibility.
#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};
use worldgen::furnishing::InteriorUse;

pub use crate::ai::social_acting::evaluate_facs_micro_wrinkle_zones_4;
use crate::biomech_v12::{FootwearSpecV12, pcg_hash_u32};
use crate::inhabitants::Temperament;
use crate::weather::PrecipitationState;

/// Canonical `CharGen-ECS` `ResidentDNA` schema version (bumped `2.0.0 -> 2.1.0` in `v49`
/// while preserving exact `64`-byte `#[repr(C)]` layout and `SLSAVE01` compatibility).
pub const RESIDENT_DNA_SCHEMA_VERSION: &str = "2.1.0";

pub const DNA_REFERENCE_YEAR: u16 = 2026;

/// Canonical `CharGen-ECS v2.1` bind/rest arm drop angle below horizontal T-pose (`45.0°` A-pose).
///
/// Rigging arms at `45.0°` cuts relaxed-standing shoulder rotation from `~76°` down to `~31°`,
/// preventing T-pose linear-blend-skinning deltoid collapse and boxy shoulder corners.
pub const A_POSE_REST_ANGLE_DEG: f32 = 45.0;

pub const DNA_FLAG_GLASSES: u16 = 1 << 0;
pub const DNA_FLAG_HEARING_AID: u16 = 1 << 1;
pub const DNA_FLAG_UMBRELLA: u16 = 1 << 2;
pub const DNA_FLAG_RAINCOAT: u16 = 1 << 3;
pub const DNA_FLAG_WINTER_OVERCOAT: u16 = 1 << 4;
pub const DNA_FLAG_WORK_APRON: u16 = 1 << 5;
pub const DNA_FLAG_PPE: u16 = 1 << 6;
pub const DNA_FLAG_EVENING_ATTIRE: u16 = 1 << 7;

/// Total modular CC0 wardrobe counts (`CharGen-ECS v2.1` asset contract).
pub const MODULAR_INNER_TOP_COUNT: u16 = 12;
pub const MODULAR_BOTTOM_COUNT: u16 = 12;
pub const MODULAR_OUTER_LAYER_COUNT: u16 = 12;
pub const MODULAR_FOOTWEAR_COUNT: u16 = 16;
pub const MODULAR_HEADWEAR_COUNT: u16 = 8;
pub const MODULAR_ACCESSORY_COUNT: u16 = 8;
pub const MODULAR_HAIRSTYLE_COUNT: u16 = 48;
pub const FABRIC_PALETTE_COUNT: u8 = 64;
pub const CULTURE_HERITAGE_CLUSTERS: u8 = 12;

/// Feminine skirt bottom slot IDs within `0..MODULAR_BOTTOM_COUNT` (`1` pleated midi skirt,
/// `4` pencil skirt, `10` A-line skirt) guarded off masculine synthesis (`0/10k` invariant).
pub const SKIRT_BOTTOM_SLOTS: [u16; 3] = [1, 4, 10];
/// Masculine-coherent bottom slot IDs within `0..MODULAR_BOTTOM_COUNT` (trousers/chinos/denim/workwear).
pub const MASCULINE_BOTTOM_SLOTS: [u16; 9] = [0, 2, 3, 5, 6, 7, 8, 9, 11];
/// Feminine high-heel / mid-heel / ballet-flat slot IDs in [`FootwearSpecV12::CATALOG_16`]:
/// `0` Patent Stiletto Pump (95 mm), `1` Sculpted Platform Heel (82 mm),
/// `2` Parisian Kitten Slingback (46 mm), `10` Soft Leather Ballet Flat.
pub const FEMININE_FOOTWEAR_SLOTS: [u16; 4] = [0, 1, 2, 10];

/// Returns `true` when `bottom_slot` is a feminine skirt slot (`1`, `4`, or `10`).
#[inline]
pub const fn is_skirt_bottom_slot(bottom_slot: u16) -> bool {
    matches!(bottom_slot, 1 | 4 | 10)
}

/// Returns `true` when `footwear_slot` is a feminine heel or ballet-flat slot in `CATALOG_16` (`0`, `1`, `2`, or `10`).
#[inline]
pub const fn is_feminine_footwear_slot(footwear_slot: u16) -> bool {
    matches!(footwear_slot, 0 | 1 | 2 | 10)
}

/// Compute `CharGen-ECS v2.1` A-pose shoulder delta and C1-smooth deltoid corrective weight.
///
/// Given a desired `arm_drop_from_t_deg` measured downward from horizontal T-pose
/// (`0.0°` = T-pose, `45.0°` = v2.1 A-pose rest, `~76.0°` = relaxed standing, `90.0°` = full adduction),
/// returns `(delta_from_apose_deg, deltoid_corrective_01)`:
/// - `delta_from_apose_deg`: signed rotation offset relative to [`A_POSE_REST_ANGLE_DEG`] (`[-135.0, 45.0]`).
/// - `deltoid_corrective_01`: C1 Hermite smoothstep corrective weight in `[0.0, 1.0]`, equal to `0.0`
///   at or above A-pose rest (`<= 45.0°`) and strictly monotonically increasing across `(45.0°, 90.0°]` to `1.0`.
#[inline]
pub fn compute_shoulder_correctives_v21(arm_drop_from_t_deg: f32) -> (f32, f32) {
    if !arm_drop_from_t_deg.is_finite() {
        return (0.0, 0.0);
    }
    let clamped_drop = arm_drop_from_t_deg.clamp(-90.0, 90.0);
    let delta_from_apose_deg = clamped_drop - A_POSE_REST_ANGLE_DEG;
    let t = (delta_from_apose_deg / A_POSE_REST_ANGLE_DEG).clamp(0.0, 1.0);
    let deltoid_corrective_01 = t * t * (3.0 - 2.0 * t);
    (delta_from_apose_deg, deltoid_corrective_01)
}

/// Optional native constraints resolved *during* [`ResidentDNA::from_resident_with_options`].
///
/// Resolving constraints (especially [`Self::sex_override`]) inside synthesis ensures that
/// downstream sex-coupled wardrobes, footwear, somatotypes, facial hair, and trait flags remain
/// 100% coherent with zero post-hoc field mutations (`0/10k` male skirt & heel invariants).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesisOptions {
    /// `Some(true)` = feminine (`is_female() == true`), `Some(false)` = masculine (`is_female() == false`),
    /// `None` = deterministic PRNG sample.
    pub sex_override: Option<bool>,
    /// Optional explicit quantized BMI axis in `[-127, +127]` (written into `somatotype[1]`).
    pub bmi_bias: Option<i8>,
    /// Optional explicit quantized height axis in `[-127, +127]` (written into `somatotype[0]`).
    pub height_bias: Option<i8>,
    /// Optional explicit hairstyle index (`0..MODULAR_HAIRSTYLE_COUNT`, wrapped modulo catalog length).
    pub hair_style: Option<u16>,
    /// Optional explicit outer garment layer index (`0..MODULAR_OUTER_LAYER_COUNT`, wrapped modulo catalog length).
    pub outer_archetype: Option<u16>,
    /// Optional explicit glasses flag (`Some(true)` forces `DNA_FLAG_GLASSES`, `Some(false)` clears it).
    pub glasses: Option<bool>,
    /// Optional explicit headwear index (`0..MODULAR_HEADWEAR_COUNT`, wrapped modulo catalog length).
    pub hat: Option<u16>,
    /// Optional explicit primary garment palette index (`0..FABRIC_PALETTE_COUNT`, wrapped modulo 64).
    pub palette_primary: Option<u8>,
    /// Optional explicit secondary garment palette index (`0..FABRIC_PALETTE_COUNT`, wrapped modulo 64).
    pub palette_secondary: Option<u8>,
    /// Optional explicit accent garment palette index (`0..FABRIC_PALETTE_COUNT`, wrapped modulo 64).
    pub palette_accent: Option<u8>,
}

/// Exact 64-byte (`1` cache line) deterministic resident identity, morphology, and wardrobe descriptor.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ResidentDNA {
    /// Deterministic master hash (`8 B`).
    pub seed: u64,
    /// `bit 0`: `0 = female, 1 = male`; `bits 1..7`: androgyny blend (`0..=127`) (`1 B`).
    pub sex_chrom: u8,
    /// Live aging `8..=95` driving posture, gait speed, skin spots, and hair greying (`1 B`).
    pub age_years: u8,
    /// `0..12` macro craniofacial & pigment heritage clusters (`1 B`).
    pub culture_heritage: u8,
    /// `[height, bmi, muscle, shoulder_w, hip_w, torso_ratio]` in `-127..=127` (`6 B`).
    pub somatotype: [i8; 6],
    /// `12` orthogonal craniofacial PCA axes (jaw, nose, brow, eye, cheek, lip) (`12 B`).
    pub face_pca: [i8; 12],
    /// `[melanin, hemoglobin_redness, freckle_age_spot_density]` (`3 B`).
    pub skin_melanin_red: [u8; 3],
    /// `[iris_hue_lum, hair_base, hair_grey_pct, beard_brow_style]` (`4 B`).
    pub eye_hair_color: [u8; 4],
    /// `0..48` CC0 modular hair-card/strand hairstyle ID (`2 B`).
    pub hair_style_id: u16,
    /// `[inner_top, bottom, outer_layer, footwear_16, headwear, accessory]` (`12 B`).
    pub wardrobe_slots: [u16; 6],
    /// Per-slot weave/dye palette index (`0..64`) (`6 B`).
    pub fabric_palettes: [u8; 6],
    /// `[cadence_bias, slouch_poise, arm_swing_expr, mood_bias]` in `-127..=127` (`4 B`).
    pub gait_personality: [i8; 4],
    /// Uniform/apron/PPE/tool override linked to occupation & weather (`2 B`).
    pub profession_badge: u16,
    /// Bitflags (`DNA_FLAG_*`: glasses, hearing aid, umbrella/coat, etc.) (`2 B`).
    pub flags: u16,
}

const _: () = assert!(std::mem::size_of::<ResidentDNA>() == 64);
const _: () = assert!(std::mem::align_of::<ResidentDNA>() == 8);

impl Default for ResidentDNA {
    fn default() -> Self {
        Self::from_resident(
            1,
            DNA_REFERENCE_YEAR - 30,
            0,
            "Resident",
            InteriorUse::Domestic,
            Temperament::Steady,
            1,
        )
    }
}

#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
fn pcg_stream_u32(seed: u64, salt: u32) -> u32 {
    let lo = (seed as u32) ^ salt.wrapping_mul(0x9e37_79b9);
    let hi = ((seed >> 32) as u32) ^ salt.rotate_left(13).wrapping_mul(0x85eb_ca6b);
    pcg_hash_u32(lo ^ pcg_hash_u32(hi))
}

#[inline]
fn pcg_signed_i8(seed: u64, salt: u32) -> i8 {
    // Triangular distribution in [-120, +120] via sum of two uniform draws for natural bell spread.
    let h1 = (pcg_stream_u32(seed, salt) & 0xff) as i32;
    let h2 = ((pcg_stream_u32(seed, salt.wrapping_add(0x101)) >> 8) & 0xff) as i32;
    let centered = ((h1 + h2) / 2 - 128).clamp(-127, 127);
    centered as i8
}

fn occupation_badge(occupation: &str, interior_use: InteriorUse) -> u16 {
    let occ = occupation.to_ascii_lowercase();
    if occ.contains("nurse")
        || occ.contains("clinician")
        || occ.contains("medical")
        || occ.contains("patient")
        || matches!(interior_use, InteriorUse::Clinical | InteriorUse::Nursing)
    {
        if occ.contains("patient") { 10 } else { 1 }
    } else if occ.contains("machinist")
        || occ.contains("engineer")
        || occ.contains("mechanic")
        || occ.contains("mill")
        || occ.contains("operator")
        || occ.contains("smith")
        || matches!(
            interior_use,
            InteriorUse::Metalworking | InteriorUse::Woodworking | InteriorUse::Workshop
        )
    {
        2
    } else if occ.contains("cook")
        || occ.contains("chef")
        || occ.contains("baker")
        || occ.contains("patissier")
        || occ.contains("server")
        || occ.contains("bartender")
        || occ.contains("pantry")
        || occ.contains("canteen")
        || matches!(
            interior_use,
            InteriorUse::Catering | InteriorUse::FoodProcessing
        )
    {
        3
    } else if occ.contains("clerk")
        || occ.contains("shop")
        || occ.contains("sales")
        || occ.contains("konbini")
        || occ.contains("reception")
        || matches!(interior_use, InteriorUse::Retail | InteriorUse::Reception)
    {
        4
    } else if occ.contains("teller")
        || occ.contains("officer")
        || occ.contains("architect")
        || occ.contains("coordinator")
        || matches!(interior_use, InteriorUse::Meeting | InteriorUse::Service)
    {
        5
    } else if occ.contains("alpine") || occ.contains("guide") || occ.contains("pilgrim") {
        6
    } else if occ.contains("transit")
        || occ.contains("dispatch")
        || occ.contains("porter")
        || occ.contains("warehouse")
    {
        7
    } else if occ.contains("archivist")
        || occ.contains("librar")
        || occ.contains("student")
        || occ.contains("critic")
        || matches!(interior_use, InteriorUse::Reading)
    {
        8
    } else if occ.contains("luthier") || occ.contains("potter") || occ.contains("weaver") {
        9
    } else {
        0
    }
}

impl ResidentDNA {
    /// Construct a deterministic `64`-byte `ResidentDNA` from core simulation identity fields.
    ///
    /// Delegates directly to [`Self::from_resident_with_options`] with [`SynthesisOptions::default()`],
    /// guaranteeing bit-for-bit identity and enforcing `CharGen-ECS v2.1` sex-coupled wardrobe invariants.
    #[allow(clippy::too_many_arguments)]
    pub fn from_resident(
        id: u64,
        birth_year: u16,
        culture_region: u8,
        occupation: &str,
        interior_use: InteriorUse,
        temperament: Temperament,
        appearance: u64,
    ) -> Self {
        Self::from_resident_with_options(
            id,
            birth_year,
            culture_region,
            occupation,
            interior_use,
            temperament,
            appearance,
            SynthesisOptions::default(),
        )
    }

    /// Construct a deterministic `64`-byte `ResidentDNA` with optional native [`SynthesisOptions`]
    /// constraints resolved *during* synthesis (`CharGen-ECS v2.1`).
    ///
    /// Passing [`SynthesisOptions::default()`] is bit-for-bit identical to [`Self::from_resident`].
    #[allow(clippy::too_many_arguments)]
    pub fn from_resident_with_options(
        id: u64,
        birth_year: u16,
        culture_region: u8,
        occupation: &str,
        interior_use: InteriorUse,
        temperament: Temperament,
        appearance: u64,
        options: SynthesisOptions,
    ) -> Self {
        let seed = splitmix64(
            id ^ appearance.rotate_left(19)
                ^ u64::from(culture_region).wrapping_mul(0x517c_c1b7_2722_0a95)
                ^ u64::from(birth_year).wrapping_mul(0x94d0_49bb_1331_11eb),
        );

        let age_years = if birth_year <= 120 {
            birth_year.clamp(8, 95) as u8
        } else {
            DNA_REFERENCE_YEAR.saturating_sub(birth_year).clamp(8, 95) as u8
        };
        let culture_heritage = culture_region % CULTURE_HERITAGE_CLUSTERS;

        let sampled_sex_bit = (pcg_stream_u32(seed, 1) & 1) as u8;
        let sex_bit = match options.sex_override {
            Some(true) => 0u8,
            Some(false) => 1u8,
            None => sampled_sex_bit,
        };
        let androgyny = ((pcg_stream_u32(seed, 2) % 36) as u8) << 1;
        let sex_chrom = sex_bit | androgyny;

        let badge = occupation_badge(occupation, interior_use);

        // Somatotype: [height, bmi, muscle, shoulder_w, hip_w, torso_ratio]
        let mut somatotype = [0i8; 6];
        for (i, slot) in somatotype.iter_mut().enumerate() {
            *slot = pcg_signed_i8(seed, 10 + i as u32);
        }
        // Subtle physically grounded conditioning by sex, age, and vocation
        let muscle_bias = match badge {
            2 | 6 | 7 => 28_i16,
            8 | 5 => -10_i16,
            _ => 0_i16,
        };
        let age_height_loss = if age_years > 65 {
            -((i16::from(age_years) - 65) * 2).min(45)
        } else {
            0
        };
        let default_height =
            (i16::from(somatotype[0]) + if sex_bit == 1 { 24 } else { -20 } + age_height_loss)
                .clamp(-127, 127) as i8;
        somatotype[0] = options.height_bias.unwrap_or(default_height);
        if let Some(bmi) = options.bmi_bias {
            somatotype[1] = bmi;
        }
        somatotype[2] = (i16::from(somatotype[2]) + muscle_bias).clamp(-127, 127) as i8;
        somatotype[3] =
            (i16::from(somatotype[3]) + if sex_bit == 1 { 26 } else { -18 }).clamp(-127, 127) as i8;
        somatotype[4] =
            (i16::from(somatotype[4]) + if sex_bit == 0 { 24 } else { -14 }).clamp(-127, 127) as i8;

        let mut face_pca = [0i8; 12];
        for (i, axis) in face_pca.iter_mut().enumerate() {
            *axis = pcg_signed_i8(seed, 30 + i as u32);
        }

        // Skin melanin conditioned gently by heritage cluster, plus hemoglobin & age/freckle density
        let heritage_melanin_base = match culture_heritage {
            0..=2 => 42_i32,
            3..=5 => 88,
            6..=8 => 136,
            _ => 192,
        };
        let mel_var = (pcg_stream_u32(seed, 50) % 52) as i32 - 26;
        let melanin = (heritage_melanin_base + mel_var).clamp(12, 245) as u8;
        let redness = (64 + (pcg_stream_u32(seed, 51) % 96)) as u8;
        let age_spot = ((u32::from(age_years.saturating_sub(24)) * 2)
            + (pcg_stream_u32(seed, 52) % 48))
            .min(255) as u8;
        let skin_melanin_red = [melanin, redness, age_spot];

        let iris = (pcg_stream_u32(seed, 60) & 0xff) as u8;
        let hair_base = (pcg_stream_u32(seed, 61) & 0xff) as u8;
        let hair_grey_pct = if age_years <= 34 {
            (pcg_stream_u32(seed, 62) % 5) as u8
        } else {
            let ramp = ((u32::from(age_years) - 34) * 100 / 52).min(98);
            let jitter = (pcg_stream_u32(seed, 62) % 18) as i32 - 9;
            (ramp as i32 + jitter).clamp(0, 100) as u8
        };
        let beard_brow = if sex_bit == 1 && age_years >= 18 {
            (pcg_stream_u32(seed, 63) & 0xff) as u8
        } else {
            ((pcg_stream_u32(seed, 63) & 0x0f) as u8) << 4
        };
        let eye_hair_color = [iris, hair_base, hair_grey_pct, beard_brow];

        let default_hair = (pcg_stream_u32(seed, 70) % u32::from(MODULAR_HAIRSTYLE_COUNT)) as u16;
        let hair_style_id = options
            .hair_style
            .map(|h| h % MODULAR_HAIRSTYLE_COUNT)
            .unwrap_or(default_hair);

        // v2.1 sex-coupled footwear synthesis against live FootwearSpecV12::CATALOG_16:
        // Males (`sex_bit == 1`) NEVER receive feminine heels or ballet flats (`0, 1, 2, 10`).
        let footwear_id = match badge {
            2 | 6 | 7 => {
                // Heavy / alpine / work boots: indices 3, 4, 5, 6, 15
                const WORK_BOOTS: [u16; 5] = [3, 4, 5, 6, 15];
                WORK_BOOTS[(pcg_stream_u32(seed, 83) as usize) % WORK_BOOTS.len()]
            }
            1 | 3 | 4 => {
                // Comfortable standing shoes / sneakers / loafers / flats
                if sex_bit == 1 {
                    const MALE_STAND_SHOES: [u16; 4] = [7, 8, 9, 12];
                    MALE_STAND_SHOES[(pcg_stream_u32(seed, 83) as usize) % MALE_STAND_SHOES.len()]
                } else {
                    const STAND_SHOES: [u16; 5] = [7, 8, 9, 10, 12];
                    STAND_SHOES[(pcg_stream_u32(seed, 83) as usize) % STAND_SHOES.len()]
                }
            }
            _ => {
                let raw = (pcg_stream_u32(seed, 83) % u32::from(MODULAR_FOOTWEAR_COUNT)) as u16;
                if sex_bit == 1 && is_feminine_footwear_slot(raw) {
                    const MALE_CASUAL_FALLBACK: [u16; 4] = [5, 7, 8, 9];
                    MALE_CASUAL_FALLBACK
                        [(pcg_stream_u32(seed, 86) as usize) % MALE_CASUAL_FALLBACK.len()]
                } else if (raw == 0 || raw == 1) && !(18..=72).contains(&age_years) {
                    9 // Hand-Welted Penny Loafer
                } else {
                    raw
                }
            }
        };

        // v2.1 sex-coupled bottom synthesis: males NEVER receive skirt slots (`1, 4, 10`).
        let raw_bottom = (pcg_stream_u32(seed, 81) % u32::from(MODULAR_BOTTOM_COUNT)) as u16;
        let bottom_slot = if sex_bit == 1 && is_skirt_bottom_slot(raw_bottom) {
            MASCULINE_BOTTOM_SLOTS
                [(pcg_stream_u32(seed, 87) as usize) % MASCULINE_BOTTOM_SLOTS.len()]
        } else {
            raw_bottom
        };

        let default_outer =
            (pcg_stream_u32(seed, 82) % u32::from(MODULAR_OUTER_LAYER_COUNT)) as u16;
        let outer_slot = options
            .outer_archetype
            .map(|o| o % MODULAR_OUTER_LAYER_COUNT)
            .unwrap_or(default_outer);

        let default_hat = if badge == 2 || badge == 6 || pcg_stream_u32(seed, 84).is_multiple_of(5)
        {
            (1 + (pcg_stream_u32(seed, 84) % u32::from(MODULAR_HEADWEAR_COUNT - 1))) as u16
        } else {
            0
        };
        let hat_slot = options
            .hat
            .map(|h| h % MODULAR_HEADWEAR_COUNT)
            .unwrap_or(default_hat);

        let wardrobe_slots = [
            (pcg_stream_u32(seed, 80) % u32::from(MODULAR_INNER_TOP_COUNT)) as u16,
            bottom_slot,
            outer_slot,
            footwear_id,
            hat_slot,
            (pcg_stream_u32(seed, 85) % u32::from(MODULAR_ACCESSORY_COUNT)) as u16,
        ];

        let mut fabric_palettes = [0u8; 6];
        for (i, pal) in fabric_palettes.iter_mut().enumerate() {
            *pal = (pcg_stream_u32(seed, 90 + i as u32) % u32::from(FABRIC_PALETTE_COUNT)) as u8;
        }
        if let Some(p) = options.palette_primary {
            fabric_palettes[0] = p % FABRIC_PALETTE_COUNT;
        }
        if let Some(s) = options.palette_secondary {
            fabric_palettes[1] = s % FABRIC_PALETTE_COUNT;
        }
        if let Some(a) = options.palette_accent {
            fabric_palettes[2] = a % FABRIC_PALETTE_COUNT;
        }

        let (temp_cadence, temp_poise, temp_mood) = match temperament {
            Temperament::Steady => (0_i16, 16_i16, 10_i16),
            Temperament::Industrious => (32, 22, 4),
            Temperament::Easygoing => (-18, -14, 24),
        };
        let age_cadence = if age_years > 60 {
            -((i16::from(age_years) - 60) * 2).min(45)
        } else {
            0
        };
        let gait_personality = [
            (i16::from(pcg_signed_i8(seed, 100)) / 2 + temp_cadence + age_cadence).clamp(-127, 127)
                as i8,
            (i16::from(pcg_signed_i8(seed, 101)) / 2 + temp_poise).clamp(-127, 127) as i8,
            pcg_signed_i8(seed, 102),
            (i16::from(pcg_signed_i8(seed, 103)) / 2 + temp_mood).clamp(-127, 127) as i8,
        ];

        let mut flags = 0u16;
        let glasses_chance = if age_years >= 45 || badge == 8 || badge == 5 {
            35
        } else {
            14
        };
        let has_glasses = options
            .glasses
            .unwrap_or_else(|| (pcg_stream_u32(seed, 110) % 100) < glasses_chance);
        if has_glasses {
            flags |= DNA_FLAG_GLASSES;
        }
        if age_years >= 68 && (pcg_stream_u32(seed, 111) % 100) < 18 {
            flags |= DNA_FLAG_HEARING_AID;
        }

        Self {
            seed,
            sex_chrom,
            age_years,
            culture_heritage,
            somatotype,
            face_pca,
            skin_melanin_red,
            eye_hair_color,
            hair_style_id,
            wardrobe_slots,
            fabric_palettes,
            gait_personality,
            profession_badge: badge,
            flags,
        }
    }

    /// Derive deterministic `ResidentDNA` when only `AgentStore` warm identity is available.
    pub fn from_stable_id(stable_id: u64, age_years: u8, temperament: Temperament) -> Self {
        let birth_year = DNA_REFERENCE_YEAR.saturating_sub(u16::from(age_years.clamp(8, 95)));
        let culture = (pcg_stream_u32(stable_id, 7) % u32::from(CULTURE_HERITAGE_CLUSTERS)) as u8;
        Self::from_resident(
            stable_id,
            birth_year,
            culture,
            "Resident",
            InteriorUse::Domestic,
            temperament,
            splitmix64(stable_id),
        )
    }

    /// Grounded baseline affective disposition in `[-1.0, 1.0]` derived from `gait_personality[3]`.
    #[inline]
    pub fn mood_bias(self) -> f32 {
        f32::from(self.gait_personality[3]) / 127.0
    }

    /// Human-readable civic vocation label derived from `profession_badge` (used by System-2 SLM director).
    #[inline]
    pub const fn profession_label(self) -> &'static str {
        match self.profession_badge {
            1 => "Physician",
            2 => "Engineer",
            3 => "Baker",
            4 => "Shopkeeper",
            5 => "Architect",
            6 => "Alpine Guide",
            7 => "Transit Conductor",
            8 => "Archivist",
            9 => "Artisan",
            10 => "Patient",
            _ => "Resident",
        }
    }

    /// Verify `CharGen-ECS v2.1` sex-coupled wardrobe coherence invariant (`0/10k` male skirt/heel
    /// mismatches and zero female facial-beard bits).
    #[inline]
    pub const fn is_wardrobe_sex_coherent(self) -> bool {
        if self.is_female() {
            (self.eye_hair_color[3] & 0x0f) == 0
        } else {
            !is_skirt_bottom_slot(self.wardrobe_slots[1])
                && !is_feminine_footwear_slot(self.wardrobe_slots[3])
        }
    }

    /// 64-bit FNV-1a visual identity fingerprint for zero-clone cohort verification.
    pub fn visual_fingerprint(self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |b: u8| {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for b in [
            self.sex_chrom,
            self.age_years,
            self.culture_heritage,
            self.skin_melanin_red[0],
            self.skin_melanin_red[1],
            self.skin_melanin_red[2],
            self.eye_hair_color[0],
            self.eye_hair_color[1],
            self.eye_hair_color[2],
            self.eye_hair_color[3],
            (self.hair_style_id & 0xff) as u8,
            (self.hair_style_id >> 8) as u8,
            (self.profession_badge & 0xff) as u8,
            (self.flags & 0xff) as u8,
        ] {
            mix(b);
        }
        for s in self.wardrobe_slots {
            mix((s & 0xff) as u8);
            mix((s >> 8) as u8);
        }
        for p in self.fabric_palettes {
            mix(p);
        }
        for s in self.somatotype {
            mix(s as u8);
        }
        for f in self.face_pca {
            mix(f as u8);
        }
        h
    }

    /// Compute active wardrobe slot indices `[inner_top, bottom, outer_layer, footwear_16, headwear, accessory]`
    /// conditioned on hour of day, precipitation, ambient temperature (`°C`), and active work shift,
    /// without mutating base identity.
    pub fn contextual_wardrobe(
        self,
        hour: f32,
        precip: PrecipitationState,
        temp_c: f32,
        working: bool,
    ) -> [u16; 6] {
        let mut slots = self.wardrobe_slots;
        let is_rain = matches!(
            precip,
            PrecipitationState::LightRain
                | PrecipitationState::Rain
                | PrecipitationState::HeavyStorm
        );
        let is_cold = temp_c <= 7.0 || precip == PrecipitationState::Snow;
        let h = hour.rem_euclid(24.0);
        let is_evening = !(5.0..18.0).contains(&h);

        if working && self.profession_badge != 0 {
            // Equip work apron / PPE / uniform outer layer & work headwear/boots
            slots[2] = match self.profession_badge {
                1 => 8,      // Medical coat / scrubs outer
                2 => 9,      // Heavy workshop PPE jacket
                3 => 10,     // Chef / kitchen linen apron
                4 | 5 => 11, // Retail / office waistcoat or blazer
                6 => 7,      // Alpine weatherproof shell
                _ => (self.wardrobe_slots[2] % 4).saturating_add(6),
            };
            if self.profession_badge == 2 {
                slots[3] = 4; // Lug-Sole Combat / Work Boot
                slots[4] = 2; // Protective cap / hardhat slot
            } else if self.profession_badge == 6 {
                slots[3] = 15; // Reinforced Alpine Field Boot
            }
        } else if is_evening && !is_rain && !is_cold {
            // Smart casual / evening dining attire
            slots[2] = (self.wardrobe_slots[2] % 3).saturating_add(4);
            if slots[3] == 7 || slots[3] == 8 || slots[3] == 14 {
                slots[3] = if self.is_female() && self.age_years >= 18 && self.age_years <= 65 {
                    2 // Parisian Kitten Slingback
                } else {
                    9 // Hand-Welted Penny Loafer
                };
            }
        }

        if is_rain {
            slots[2] = 6; // Weatherproof raincoat slot
            slots[5] = 3; // Umbrella / rain gear accessory slot
            if slots[3] == 10 || slots[3] == 11 || slots[3] == 14 {
                slots[3] = 5; // Savile Chelsea Ankle Boot for wet pavement
            }
        } else if is_cold {
            slots[2] = 7; // Wool winter overcoat
            if temp_c <= 1.0 && slots[4] == 0 {
                slots[4] = 1; // Knit winter cap
            }
            if !matches!(slots[3], 3 | 4 | 5 | 6 | 15) {
                slots[3] = if (self.seed & 1) == 0 { 5 } else { 15 };
            }
        }

        slots
    }

    /// Compute active contextual flags (preserving intrinsic flags like glasses/hearing aid)
    /// for weather, work PPE/apron, and evening attire without mutating `self`.
    pub fn contextual_flags(
        self,
        hour: f32,
        precip: PrecipitationState,
        temp_c: f32,
        working: bool,
    ) -> u16 {
        let mut f = self.flags;
        let is_rain = matches!(
            precip,
            PrecipitationState::LightRain
                | PrecipitationState::Rain
                | PrecipitationState::HeavyStorm
        );
        let is_cold = temp_c <= 7.0 || precip == PrecipitationState::Snow;
        let h = hour.rem_euclid(24.0);
        let is_evening = !(5.0..18.0).contains(&h);

        if is_rain {
            f |= DNA_FLAG_RAINCOAT | DNA_FLAG_UMBRELLA;
        }
        if is_cold {
            f |= DNA_FLAG_WINTER_OVERCOAT;
        }
        if working && self.profession_badge != 0 {
            match self.profession_badge {
                2 | 6 | 7 => f |= DNA_FLAG_PPE,
                1 | 3 | 4 => f |= DNA_FLAG_WORK_APRON,
                _ => {}
            }
        } else if is_evening && !is_rain && !is_cold {
            f |= DNA_FLAG_EVENING_ATTIRE;
        }
        f
    }

    #[inline]
    pub const fn is_female(self) -> bool {
        (self.sex_chrom & 1) == 0
    }

    /// Biomechanical stature in meters (`~1.28 m` youth .. `1.94 m` tall adult) derived from age & somatotype.
    #[inline]
    pub fn height_meters(self) -> f32 {
        let age_scale = if self.age_years < 18 {
            0.74 + 0.26 * (f32::from(self.age_years.saturating_sub(8)) / 10.0)
        } else {
            1.0
        };
        let adult_base = 1.71 + (f32::from(self.somatotype[0]) / 127.0) * 0.16;
        (adult_base * age_scale).clamp(1.24, 1.98)
    }

    /// Resolve `v12` footwear profile matching `wardrobe_slots[3]`.
    #[inline]
    pub const fn footwear_spec(self) -> FootwearSpecV12 {
        let idx = (self.wardrobe_slots[3] as usize) % FootwearSpecV12::CATALOG_16.len();
        FootwearSpecV12::CATALOG_16[idx]
    }
}

// ============================================================================
// Wave 5A P11: 2D-Sewing-Pattern Full-Garment Multi-Layer OGC Cloth,
// GroomLab-Style Helical Lock-Curl Hair Guides & Somatotype Fit-Triptych Critic
// ============================================================================

/// Number of simulated garment layers (`0 = InnerTop`, `1 = Bottom`, `2 = OuterLayer`).
pub const FULL_GARMENT_LAYER_COUNT: usize = 3;
/// Dedicated OGC simulation layer index for parametric helical lock-curl hair guides (`layer = 3`).
pub const HAIR_OGC_LAYER_INDEX: u8 = 3;
/// Upper bound on structural warp/weft & seam strain (`12%`) permitted across all 243 extreme
/// `[-127, 0, +127]^5` somatotypes and standing / walking / seated 4-course dining poses.
pub const FIT_TRIPTYCH_MAX_FABRIC_STRAIN: f32 = 0.12;

/// Ordered OGC garment layer slot (`0 = inner`, `1 = mid/bottom`, `2 = outer`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GarmentLayerKind {
    InnerTop = 0,
    Bottom = 1,
    OuterLayer = 2,
}

impl GarmentLayerKind {
    pub const ALL: [Self; FULL_GARMENT_LAYER_COUNT] =
        [Self::InnerTop, Self::Bottom, Self::OuterLayer];

    #[inline]
    pub const fn ogc_layer_index(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn ogc_layer_f32(self) -> f32 {
        (self as u8) as f32
    }
}

/// 2D flat pattern piece role wrapped and seam-stitched onto the `45.0°` A-pose CC0 rig.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GarmentPanelRole {
    FrontBodice,
    BackBodice,
    LeftFrontPanel,
    RightFrontPanel,
    BackPanel,
    LeftSleeve,
    RightSleeve,
    LeftLegFront,
    LeftLegBack,
    RightLegFront,
    RightLegBack,
    SkirtFrontGore,
    SkirtBackGore,
    ApronBibSkirt,
}

/// Physical weave or seam constraint role in a compiled 2D sewing pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClothEdgeKind {
    StructuralWarp,
    StructuralWeft,
    PanelSeamStitch,
    DiagonalShear,
    BendStabilizer,
    HairStrandSegment,
    HairHelixCurlSpring,
}

/// Catalog specification for one 2D-sewing-pattern garment across Survival Lab's 36 modular garments
/// (`12` inner tops + `12` bottoms including pleated/pencil/A-line skirts + `12` outer layers).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GarmentSewingPatternSpec {
    pub layer: GarmentLayerKind,
    pub slot_id: u16,
    pub name: &'static str,
    pub is_skirt: bool,
    pub is_bifurcated_legs: bool,
    pub has_sleeves: bool,
    /// Fraction of full arm length (`0.0` sleeveless .. `1.0` wrist cuff) draped at `45.0°` A-pose.
    pub sleeve_span_01: f32,
    /// Axial drop (`m` at `1.71 m` reference stature) from shoulder yoke or waistband to hem.
    pub axial_drop_m: f32,
    /// Outward radial flare (`m`) at free lower hem.
    pub hem_flare_m: f32,
    /// Circumferential accordion/gore pleat count (`16` pleated midi, `6` A-line, `0` flat).
    pub pleat_count: u8,
    /// Outward radial pleat crest amplitude (`m`).
    pub pleat_amplitude_m: f32,
    /// Base tailoring ease clearance (`m`) above underlying skin envelope (`layer 0 < layer 1 < layer 2`).
    pub base_ease_m: f32,
    pub warp_compliance: f32,
    pub weft_compliance: f32,
    pub shear_compliance: f32,
    pub bend_compliance: f32,
    /// Maximum inverse mass (`0.0` pinned .. `1.0` free) reached at the garment's free hem/cuff.
    pub max_hem_inv_mass: f32,
    /// OGC contact safety-bubble radius (`m`).
    pub safety_bubble_m: f32,
}

impl GarmentSewingPatternSpec {
    pub const INNER_TOP_CATALOG_12: [Self; MODULAR_INNER_TOP_COUNT as usize] = [
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 0,
            name: "Fine Poplin Dress Shirt",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.48,
            hem_flare_m: 0.004,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0070,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.14,
            bend_compliance: 0.38,
            max_hem_inv_mass: 0.48,
            safety_bubble_m: 0.0060,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 1,
            name: "Ribbed Merino Crewneck Knit",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.95,
            axial_drop_m: 0.47,
            hem_flare_m: 0.003,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0075,
            warp_compliance: 0.07,
            weft_compliance: 0.09,
            shear_compliance: 0.18,
            bend_compliance: 0.44,
            max_hem_inv_mass: 0.46,
            safety_bubble_m: 0.0065,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 2,
            name: "Tailored Linen Blouse",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.78,
            axial_drop_m: 0.48,
            hem_flare_m: 0.006,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0072,
            warp_compliance: 0.05,
            weft_compliance: 0.06,
            shear_compliance: 0.15,
            bend_compliance: 0.40,
            max_hem_inv_mass: 0.54,
            safety_bubble_m: 0.0062,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 3,
            name: "Breton Cotton Jersey Tee",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.36,
            axial_drop_m: 0.47,
            hem_flare_m: 0.004,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0068,
            warp_compliance: 0.08,
            weft_compliance: 0.10,
            shear_compliance: 0.20,
            bend_compliance: 0.48,
            max_hem_inv_mass: 0.50,
            safety_bubble_m: 0.0060,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 4,
            name: "Chambray Work Shirt",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.92,
            axial_drop_m: 0.49,
            hem_flare_m: 0.005,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0076,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.12,
            bend_compliance: 0.34,
            max_hem_inv_mass: 0.48,
            safety_bubble_m: 0.0065,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 5,
            name: "Silk Satin Camisole Shell",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.45,
            hem_flare_m: 0.006,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0065,
            warp_compliance: 0.06,
            weft_compliance: 0.07,
            shear_compliance: 0.22,
            bend_compliance: 0.56,
            max_hem_inv_mass: 0.56,
            safety_bubble_m: 0.0058,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 6,
            name: "Oxford Button-Down Shirt",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.49,
            hem_flare_m: 0.005,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0074,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.13,
            bend_compliance: 0.36,
            max_hem_inv_mass: 0.48,
            safety_bubble_m: 0.0064,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 7,
            name: "Thermal Waffle Henley",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.94,
            axial_drop_m: 0.48,
            hem_flare_m: 0.003,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0078,
            warp_compliance: 0.07,
            weft_compliance: 0.08,
            shear_compliance: 0.18,
            bend_compliance: 0.42,
            max_hem_inv_mass: 0.45,
            safety_bubble_m: 0.0066,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 8,
            name: "Clinical Scrub Tunic",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.40,
            axial_drop_m: 0.50,
            hem_flare_m: 0.006,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0076,
            warp_compliance: 0.05,
            weft_compliance: 0.05,
            shear_compliance: 0.14,
            bend_compliance: 0.38,
            max_hem_inv_mass: 0.52,
            safety_bubble_m: 0.0065,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 9,
            name: "Fine-Gauge Turtleneck",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.47,
            hem_flare_m: 0.002,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0066,
            warp_compliance: 0.08,
            weft_compliance: 0.10,
            shear_compliance: 0.20,
            bend_compliance: 0.46,
            max_hem_inv_mass: 0.44,
            safety_bubble_m: 0.0060,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 10,
            name: "Boat-Neck Striped Knit",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.82,
            axial_drop_m: 0.47,
            hem_flare_m: 0.004,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0071,
            warp_compliance: 0.07,
            weft_compliance: 0.09,
            shear_compliance: 0.19,
            bend_compliance: 0.45,
            max_hem_inv_mass: 0.50,
            safety_bubble_m: 0.0062,
        },
        Self {
            layer: GarmentLayerKind::InnerTop,
            slot_id: 11,
            name: "Pleated Evening Dress Shirt",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.97,
            axial_drop_m: 0.48,
            hem_flare_m: 0.004,
            pleat_count: 4,
            pleat_amplitude_m: 0.0015,
            base_ease_m: 0.0073,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.13,
            bend_compliance: 0.35,
            max_hem_inv_mass: 0.48,
            safety_bubble_m: 0.0063,
        },
    ];

    pub const BOTTOM_CATALOG_12: [Self; MODULAR_BOTTOM_COUNT as usize] = [
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 0,
            name: "Tailored Wool Trousers",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.86,
            hem_flare_m: 0.006,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0155,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.13,
            bend_compliance: 0.34,
            max_hem_inv_mass: 0.68,
            safety_bubble_m: 0.0095,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 1,
            name: "Pleated Midi Skirt",
            is_skirt: true,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.56,
            hem_flare_m: 0.075,
            pleat_count: 16,
            pleat_amplitude_m: 0.010,
            base_ease_m: 0.0160,
            warp_compliance: 0.05,
            weft_compliance: 0.08,
            shear_compliance: 0.18,
            bend_compliance: 0.46,
            max_hem_inv_mass: 0.94,
            safety_bubble_m: 0.0105,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 2,
            name: "Tapered Cotton Chinos",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.85,
            hem_flare_m: 0.004,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0150,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.12,
            bend_compliance: 0.32,
            max_hem_inv_mass: 0.64,
            safety_bubble_m: 0.0092,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 3,
            name: "Selvedge Denim Jeans",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.86,
            hem_flare_m: 0.005,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0152,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.10,
            bend_compliance: 0.28,
            max_hem_inv_mass: 0.60,
            safety_bubble_m: 0.0095,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 4,
            name: "Tailored Pencil Skirt",
            is_skirt: true,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.48,
            hem_flare_m: 0.014,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0155,
            warp_compliance: 0.04,
            weft_compliance: 0.06,
            shear_compliance: 0.14,
            bend_compliance: 0.36,
            max_hem_inv_mass: 0.76,
            safety_bubble_m: 0.0100,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 5,
            name: "Heavy Duck Work Trousers",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.86,
            hem_flare_m: 0.008,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0165,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.09,
            bend_compliance: 0.26,
            max_hem_inv_mass: 0.62,
            safety_bubble_m: 0.0100,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 6,
            name: "Pleated Flannel Dress Slacks",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.86,
            hem_flare_m: 0.007,
            pleat_count: 4,
            pleat_amplitude_m: 0.002,
            base_ease_m: 0.0160,
            warp_compliance: 0.05,
            weft_compliance: 0.06,
            shear_compliance: 0.14,
            bend_compliance: 0.36,
            max_hem_inv_mass: 0.70,
            safety_bubble_m: 0.0096,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 7,
            name: "Corduroy Field Trousers",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.85,
            hem_flare_m: 0.006,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0162,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.11,
            bend_compliance: 0.30,
            max_hem_inv_mass: 0.64,
            safety_bubble_m: 0.0098,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 8,
            name: "Clinical Drawstring Scrub Pants",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.85,
            hem_flare_m: 0.007,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0158,
            warp_compliance: 0.05,
            weft_compliance: 0.06,
            shear_compliance: 0.15,
            bend_compliance: 0.40,
            max_hem_inv_mass: 0.72,
            safety_bubble_m: 0.0095,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 9,
            name: "Alpine Softshell Trekking Pants",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.86,
            hem_flare_m: 0.005,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0156,
            warp_compliance: 0.04,
            weft_compliance: 0.06,
            shear_compliance: 0.14,
            bend_compliance: 0.34,
            max_hem_inv_mass: 0.66,
            safety_bubble_m: 0.0096,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 10,
            name: "Flared A-Line Skirt",
            is_skirt: true,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.54,
            hem_flare_m: 0.095,
            pleat_count: 6,
            pleat_amplitude_m: 0.007,
            base_ease_m: 0.0162,
            warp_compliance: 0.05,
            weft_compliance: 0.07,
            shear_compliance: 0.17,
            bend_compliance: 0.44,
            max_hem_inv_mass: 0.96,
            safety_bubble_m: 0.0108,
        },
        Self {
            layer: GarmentLayerKind::Bottom,
            slot_id: 11,
            name: "Linen Summer Trousers",
            is_skirt: false,
            is_bifurcated_legs: true,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.85,
            hem_flare_m: 0.009,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0160,
            warp_compliance: 0.06,
            weft_compliance: 0.07,
            shear_compliance: 0.18,
            bend_compliance: 0.44,
            max_hem_inv_mass: 0.74,
            safety_bubble_m: 0.0096,
        },
    ];

    pub const OUTER_LAYER_CATALOG_12: [Self; MODULAR_OUTER_LAYER_COUNT as usize] = [
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 0,
            name: "Single-Breasted Tweed Blazer",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.62,
            hem_flare_m: 0.022,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0245,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.10,
            bend_compliance: 0.28,
            max_hem_inv_mass: 0.82,
            safety_bubble_m: 0.0125,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 1,
            name: "Fine Merino Cardigan",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.95,
            axial_drop_m: 0.60,
            hem_flare_m: 0.018,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0240,
            warp_compliance: 0.07,
            weft_compliance: 0.09,
            shear_compliance: 0.19,
            bend_compliance: 0.44,
            max_hem_inv_mass: 0.84,
            safety_bubble_m: 0.0122,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 2,
            name: "Quilted Field Gilet",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.56,
            hem_flare_m: 0.015,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0250,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.09,
            bend_compliance: 0.24,
            max_hem_inv_mass: 0.72,
            safety_bubble_m: 0.0130,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 3,
            name: "Chore Workwear Jacket",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.94,
            axial_drop_m: 0.63,
            hem_flare_m: 0.020,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0248,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.10,
            bend_compliance: 0.28,
            max_hem_inv_mass: 0.80,
            safety_bubble_m: 0.0128,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 4,
            name: "Tailored Evening Dinner Jacket",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.64,
            hem_flare_m: 0.022,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0245,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.10,
            bend_compliance: 0.28,
            max_hem_inv_mass: 0.82,
            safety_bubble_m: 0.0126,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 5,
            name: "Belted Trench Coat",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.88,
            hem_flare_m: 0.070,
            pleat_count: 4,
            pleat_amplitude_m: 0.004,
            base_ease_m: 0.0260,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.13,
            bend_compliance: 0.34,
            max_hem_inv_mass: 0.96,
            safety_bubble_m: 0.0140,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 6,
            name: "Weatherproof Hooded Raincoat",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.97,
            axial_drop_m: 0.84,
            hem_flare_m: 0.065,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0265,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.11,
            bend_compliance: 0.30,
            max_hem_inv_mass: 0.95,
            safety_bubble_m: 0.0142,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 7,
            name: "Double-Breasted Wool Winter Overcoat",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.97,
            axial_drop_m: 0.90,
            hem_flare_m: 0.068,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0275,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.10,
            bend_compliance: 0.26,
            max_hem_inv_mass: 0.96,
            safety_bubble_m: 0.0148,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 8,
            name: "Clinical White Medical Coat",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.95,
            axial_drop_m: 0.82,
            hem_flare_m: 0.055,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0255,
            warp_compliance: 0.04,
            weft_compliance: 0.05,
            shear_compliance: 0.13,
            bend_compliance: 0.34,
            max_hem_inv_mass: 0.94,
            safety_bubble_m: 0.0136,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 9,
            name: "Reinforced Workshop PPE Jacket",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: true,
            sleeve_span_01: 0.96,
            axial_drop_m: 0.65,
            hem_flare_m: 0.024,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0268,
            warp_compliance: 0.025,
            weft_compliance: 0.035,
            shear_compliance: 0.08,
            bend_compliance: 0.24,
            max_hem_inv_mass: 0.78,
            safety_bubble_m: 0.0140,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 10,
            name: "Cross-Back Bistro Linen Apron",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.84,
            hem_flare_m: 0.060,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0252,
            warp_compliance: 0.05,
            weft_compliance: 0.06,
            shear_compliance: 0.16,
            bend_compliance: 0.42,
            max_hem_inv_mass: 0.96,
            safety_bubble_m: 0.0135,
        },
        Self {
            layer: GarmentLayerKind::OuterLayer,
            slot_id: 11,
            name: "Tailored Civic Waistcoat",
            is_skirt: false,
            is_bifurcated_legs: false,
            has_sleeves: false,
            sleeve_span_01: 0.0,
            axial_drop_m: 0.54,
            hem_flare_m: 0.012,
            pleat_count: 0,
            pleat_amplitude_m: 0.0,
            base_ease_m: 0.0238,
            warp_compliance: 0.03,
            weft_compliance: 0.04,
            shear_compliance: 0.10,
            bend_compliance: 0.28,
            max_hem_inv_mass: 0.68,
            safety_bubble_m: 0.0120,
        },
    ];

    #[inline]
    pub const fn inner_top(slot_id: u16) -> Self {
        Self::INNER_TOP_CATALOG_12[(slot_id as usize) % Self::INNER_TOP_CATALOG_12.len()]
    }

    #[inline]
    pub const fn bottom(slot_id: u16) -> Self {
        Self::BOTTOM_CATALOG_12[(slot_id as usize) % Self::BOTTOM_CATALOG_12.len()]
    }

    #[inline]
    pub const fn outer_layer(slot_id: u16) -> Self {
        Self::OUTER_LAYER_CATALOG_12[(slot_id as usize) % Self::OUTER_LAYER_CATALOG_12.len()]
    }

    #[inline]
    pub const fn for_layer_slot(layer: GarmentLayerKind, slot_id: u16) -> Self {
        match layer {
            GarmentLayerKind::InnerTop => Self::inner_top(slot_id),
            GarmentLayerKind::Bottom => Self::bottom(slot_id),
            GarmentLayerKind::OuterLayer => Self::outer_layer(slot_id),
        }
    }
}

/// Skeletal articulation binding attached to each compiled garment vertex for smooth LBS posing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GarmentSkinBinding {
    Torso {
        y_norm_01: f32,
    },
    LeftArm {
        s_01: f32,
    },
    RightArm {
        s_01: f32,
    },
    LowerBody {
        /// `-1.0` = left leg bias, `+1.0` = right leg bias, `0.0` = centered skirt/coat gore.
        leg_side: f32,
        /// `0.0` at hip pivot .. `1.0` at ankle (`0.5` at knee).
        leg_s_01: f32,
        /// `0.0` pure pelvis .. `1.0` full leg tracking.
        leg_weight: f32,
    },
}

/// One 3D-settled, 2D-panel-mapped vertex of a full multi-layer sewn garment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SewnGarmentVertex {
    pub rest_pos: [f32; 3],
    pub normal: [f32; 3],
    pub panel_uv_m: [f32; 2],
    pub inv_mass: f32,
    pub layer: u8,
    pub safety_bubble_m: f32,
    pub compliance: f32,
    pub tether_stiffness: f32,
    pub panel_role: GarmentPanelRole,
    pub binding: GarmentSkinBinding,
}

/// Structural warp/weft, seam-stitch, diagonal shear, bend, or hair curl constraint edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SewnGarmentEdge {
    pub a: u32,
    pub b: u32,
    pub rest_len_m: f32,
    pub pattern_2d_len_m: f32,
    pub compliance: f32,
    pub kind: ClothEdgeKind,
    pub layer: u8,
}

/// Compiled 3-layer (`InnerTop` + `Bottom` + `OuterLayer`) 2D-sewing-pattern OGC garment topology
/// settled on Survival Lab's CC0 v3.2 somatotype envelope at `45.0°` A-pose rest.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CompiledFullGarmentPattern {
    pub apose_rest_angle_deg: f32,
    pub height_m: f32,
    pub specs: [GarmentSewingPatternSpec; FULL_GARMENT_LAYER_COUNT],
    pub vertices: Vec<SewnGarmentVertex>,
    pub edges: Vec<SewnGarmentEdge>,
    pub triangles: Vec<[u32; 3]>,
    pub seam_stitch_count: usize,
    pub layer_vertex_ranges: [(usize, usize); FULL_GARMENT_LAYER_COUNT],
}

/// Somatotype-conditioned anatomical body envelope used to drape 2D garment panels,
/// guide curves, and multi-pose `--fit-triptych` collision capsules.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SomatotypeBodyEnvelope {
    pub height_m: f32,
    pub h_scale: f32,
    pub y_ankle: f32,
    pub y_knee: f32,
    pub y_crotch: f32,
    pub y_hip: f32,
    pub y_waist: f32,
    pub y_chest: f32,
    pub y_shoulder: f32,
    pub y_neck: f32,
    pub y_head_center: f32,
    pub rx_shoulder: f32,
    pub rz_chest: f32,
    pub rx_waist: f32,
    pub rz_waist: f32,
    pub rx_hip: f32,
    pub rz_hip: f32,
    pub leg_x_off: f32,
    pub r_thigh: f32,
    pub r_knee: f32,
    pub r_ankle: f32,
    pub arm_len_m: f32,
    pub r_upper_arm: f32,
    pub r_wrist: f32,
    pub head_radii: [f32; 3],
}

#[inline]
fn hermite01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn vec3_scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn vec3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn vec3_len(a: [f32; 3]) -> f32 {
    vec3_dot(a, a).sqrt()
}

#[inline]
fn vec3_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    vec3_len(vec3_sub(a, b))
}

#[inline]
fn vec3_normalize_or(a: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let l = vec3_len(a);
    if l > 1e-6 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        fallback
    }
}

impl SomatotypeBodyEnvelope {
    /// Derive somatotype-conditioned anatomical body dimensions from a 64-byte [`ResidentDNA`].
    pub fn from_dna(dna: &ResidentDNA) -> Self {
        let height_m = dna.height_meters();
        let h_scale = (height_m / 1.71).clamp(0.72, 1.18);
        let bmi = f32::from(dna.somatotype[1]) / 127.0;
        let muscle = f32::from(dna.somatotype[2]) / 127.0;
        let shoulder_w = f32::from(dna.somatotype[3]) / 127.0;
        let hip_w = f32::from(dna.somatotype[4]) / 127.0;
        let torso_r = f32::from(dna.somatotype[5]) / 127.0;

        let y_ankle = 0.09 * h_scale;
        let y_knee = 0.48 * h_scale;
        let y_crotch = 0.78 * h_scale;
        let y_hip = 0.88 * h_scale;
        let y_waist = (0.99 + 0.015 * torso_r) * h_scale;
        let y_chest = (1.24 + 0.015 * torso_r) * h_scale;
        let y_shoulder = (1.42 + 0.015 * torso_r) * h_scale;
        let y_neck = (1.47 + 0.012 * torso_r) * h_scale;
        let y_head_center = (1.60 + 0.010 * torso_r) * h_scale;

        let rx_shoulder = (0.188 + 0.026 * shoulder_w + 0.016 * muscle + 0.012 * bmi.max(0.0))
            .max(0.145)
            * h_scale;
        let rz_chest = (0.114 + 0.024 * bmi + 0.014 * muscle).max(0.084) * h_scale;
        let rx_waist = (0.146 + 0.034 * bmi + 0.008 * muscle).max(0.106) * h_scale;
        let rz_waist = (0.106 + 0.032 * bmi + 0.006 * muscle).max(0.078) * h_scale;
        let rx_hip = (0.168 + 0.026 * hip_w + 0.028 * bmi + 0.010 * muscle).max(0.126) * h_scale;
        let rz_hip = (0.118 + 0.020 * hip_w + 0.028 * bmi + 0.010 * muscle).max(0.088) * h_scale;

        let r_thigh = (0.076 + 0.015 * bmi + 0.011 * muscle).max(0.054) * h_scale;
        let r_knee = (0.056 + 0.008 * bmi + 0.006 * muscle).max(0.042) * h_scale;
        let r_ankle = (0.042 + 0.005 * bmi + 0.004 * muscle).max(0.032) * h_scale;
        // Keep medial thigh clearance strictly positive across all [-127, +127]^5 combinations,
        // and ensure the pelvis (`rx_hip`) anatomically encloses both femoral heads (`leg_x_off + r_thigh`).
        let min_leg_x = r_thigh + 0.026 * h_scale;
        let leg_x_off =
            ((0.104 + 0.015 * hip_w.max(-0.30) + 0.016 * bmi.max(0.0)) * h_scale).max(min_leg_x);
        let rx_hip = rx_hip.max(leg_x_off + r_thigh + 0.008 * h_scale);
        let rz_hip = rz_hip.max(r_thigh + 0.018 * h_scale);
        let rx_waist = rx_waist.max(rx_hip * 0.80);
        let rx_shoulder = rx_shoulder.max(rx_waist * 1.02);

        let arm_len_m = 0.54 * h_scale;
        let r_upper_arm = (0.050 + 0.010 * bmi + 0.011 * muscle).max(0.036) * h_scale;
        let r_wrist = (0.032 + 0.004 * bmi + 0.003 * muscle).max(0.024) * h_scale;

        let jaw_pca = f32::from(dna.face_pca[0]) / 127.0;
        let cranium_pca = f32::from(dna.face_pca[1]) / 127.0;
        let head_radii = [
            (0.082 + 0.005 * jaw_pca) * h_scale,
            (0.106 + 0.005 * cranium_pca) * h_scale,
            (0.094 + 0.005 * cranium_pca) * h_scale,
        ];

        Self {
            height_m,
            h_scale,
            y_ankle,
            y_knee,
            y_crotch,
            y_hip,
            y_waist,
            y_chest,
            y_shoulder,
            y_neck,
            y_head_center,
            rx_shoulder,
            rz_chest,
            rx_waist,
            rz_waist,
            rx_hip,
            rz_hip,
            leg_x_off,
            r_thigh,
            r_knee,
            r_ankle,
            arm_len_m,
            r_upper_arm,
            r_wrist,
            head_radii,
        }
    }

    /// Elliptical torso/pelvis skin semi-axes `(rx, rz)` at height `y`.
    #[inline]
    pub fn torso_radii_at_y(&self, y: f32) -> (f32, f32) {
        if y >= self.y_chest {
            let t = hermite01((y - self.y_chest) / (self.y_shoulder - self.y_chest).max(1e-4));
            let rx_chest = lerp_f32(self.rx_waist, self.rx_shoulder, 0.62);
            (
                lerp_f32(rx_chest, self.rx_shoulder, t),
                lerp_f32(self.rz_chest, self.rz_chest * 0.90, t),
            )
        } else if y >= self.y_waist {
            let t = hermite01((y - self.y_waist) / (self.y_chest - self.y_waist).max(1e-4));
            let rx_chest = lerp_f32(self.rx_waist, self.rx_shoulder, 0.62);
            (
                lerp_f32(self.rx_waist, rx_chest, t),
                lerp_f32(self.rz_waist, self.rz_chest, t),
            )
        } else if y >= self.y_hip {
            let t = hermite01((y - self.y_hip) / (self.y_waist - self.y_hip).max(1e-4));
            (
                lerp_f32(self.rx_hip, self.rx_waist, t),
                lerp_f32(self.rz_hip, self.rz_waist, t),
            )
        } else {
            let t = hermite01((y - self.y_ankle) / (self.y_hip - self.y_ankle).max(1e-4));
            let leg_span_x = self.leg_x_off + self.leg_radius_at_y(y);
            let leg_span_z = self.leg_radius_at_y(y);
            (
                lerp_f32(leg_span_x, self.rx_hip.max(leg_span_x), t),
                lerp_f32(leg_span_z, self.rz_hip.max(leg_span_z), t),
            )
        }
    }

    /// Circular leg skin radius at elevation `y`.
    #[inline]
    pub fn leg_radius_at_y(&self, y: f32) -> f32 {
        if y >= self.y_knee {
            let t = hermite01((y - self.y_knee) / (self.y_crotch - self.y_knee).max(1e-4));
            lerp_f32(self.r_knee, self.r_thigh, t)
        } else {
            let t = hermite01((y - self.y_ankle) / (self.y_knee - self.y_ankle).max(1e-4));
            lerp_f32(self.r_ankle, self.r_knee, t)
        }
    }

    /// Anatomical glenohumeral shoulder pivot `(±x, y, z)` placed outboard of the lateral ribcage
    /// so `76°` relaxed-standing arms hang cleanly alongside outer jackets without wedging side seams.
    #[inline]
    pub fn shoulder_pivot(&self, side_sign: f32) -> [f32; 3] {
        [
            side_sign * (self.rx_shoulder + self.r_upper_arm * 0.85 + 0.030 * self.h_scale),
            self.y_shoulder - 0.020 * self.h_scale,
            0.0,
        ]
    }
}

#[allow(clippy::too_many_arguments)]
fn push_panel_grid_topology(
    panel_start: u32,
    nu: usize,
    nv: usize,
    spec: &GarmentSewingPatternSpec,
    vertices: &[SewnGarmentVertex],
    edges: &mut Vec<SewnGarmentEdge>,
    triangles: &mut Vec<[u32; 3]>,
    flip_winding: bool,
) {
    let layer = spec.layer.ogc_layer_index();
    let idx = |iu: usize, iv: usize| -> u32 { panel_start + (iv * nu + iu) as u32 };
    let mut add_edge = |a: u32, b: u32, compliance: f32, kind: ClothEdgeKind| {
        let va = &vertices[a as usize];
        let vb = &vertices[b as usize];
        if va.inv_mass <= 1e-4 && vb.inv_mass <= 1e-4 {
            return;
        }
        let rest_len_m = vec3_dist(va.rest_pos, vb.rest_pos).max(1e-4);
        let du = va.panel_uv_m[0] - vb.panel_uv_m[0];
        let dv = va.panel_uv_m[1] - vb.panel_uv_m[1];
        let pattern_2d_len_m = (du * du + dv * dv).sqrt().max(1e-4);
        edges.push(SewnGarmentEdge {
            a,
            b,
            rest_len_m,
            pattern_2d_len_m,
            compliance,
            kind,
            layer,
        });
    };

    for iv in 0..nv {
        for iu in 0..nu {
            let a = idx(iu, iv);
            if iu + 1 < nu {
                add_edge(
                    a,
                    idx(iu + 1, iv),
                    spec.weft_compliance,
                    ClothEdgeKind::StructuralWeft,
                );
            }
            if iv + 1 < nv {
                add_edge(
                    a,
                    idx(iu, iv + 1),
                    spec.warp_compliance,
                    ClothEdgeKind::StructuralWarp,
                );
            }
            if iu + 1 < nu && iv + 1 < nv {
                let b = idx(iu + 1, iv);
                let c = idx(iu + 1, iv + 1);
                let d = idx(iu, iv + 1);
                add_edge(a, c, spec.shear_compliance, ClothEdgeKind::DiagonalShear);
                add_edge(b, d, spec.shear_compliance, ClothEdgeKind::DiagonalShear);
                if flip_winding {
                    triangles.push([a, c, b]);
                    triangles.push([a, d, c]);
                } else {
                    triangles.push([a, b, c]);
                    triangles.push([a, c, d]);
                }
            }
            if iu + 2 < nu {
                add_edge(
                    a,
                    idx(iu + 2, iv),
                    spec.bend_compliance,
                    ClothEdgeKind::BendStabilizer,
                );
            }
            if iv + 2 < nv {
                add_edge(
                    a,
                    idx(iu, iv + 2),
                    spec.bend_compliance,
                    ClothEdgeKind::BendStabilizer,
                );
            }
        }
    }
}

fn stitch_panel_seam(
    col_a: &[u32],
    col_b: &[u32],
    compliance: f32,
    layer: u8,
    vertices: &[SewnGarmentVertex],
    edges: &mut Vec<SewnGarmentEdge>,
    triangles: &mut Vec<[u32; 3]>,
) -> usize {
    let n = col_a.len().min(col_b.len());
    let mut count = 0usize;
    for i in 0..n {
        let a = col_a[i];
        let b = col_b[i];
        let va = &vertices[a as usize];
        let vb = &vertices[b as usize];
        if va.inv_mass > 1e-4 || vb.inv_mass > 1e-4 {
            let rest_len_m = vec3_dist(va.rest_pos, vb.rest_pos).max(1e-4);
            edges.push(SewnGarmentEdge {
                a,
                b,
                rest_len_m,
                pattern_2d_len_m: rest_len_m,
                compliance,
                kind: ClothEdgeKind::PanelSeamStitch,
                layer,
            });
            count += 1;
        }
        if i + 1 < n {
            let a1 = col_a[i + 1];
            let b1 = col_b[i + 1];
            triangles.push([a, b, b1]);
            triangles.push([a, b1, a1]);
            if vertices[a as usize].inv_mass > 1e-4 || vertices[b1 as usize].inv_mass > 1e-4 {
                let diag = vec3_dist(
                    vertices[a as usize].rest_pos,
                    vertices[b1 as usize].rest_pos,
                )
                .max(1e-4);
                edges.push(SewnGarmentEdge {
                    a,
                    b: b1,
                    rest_len_m: diag,
                    pattern_2d_len_m: diag,
                    compliance: (compliance * 2.2).clamp(0.02, 1.0),
                    kind: ClothEdgeKind::DiagonalShear,
                    layer,
                });
            }
            if vertices[b as usize].inv_mass > 1e-4 || vertices[a1 as usize].inv_mass > 1e-4 {
                let diag2 = vec3_dist(
                    vertices[b as usize].rest_pos,
                    vertices[a1 as usize].rest_pos,
                )
                .max(1e-4);
                edges.push(SewnGarmentEdge {
                    a: b,
                    b: a1,
                    rest_len_m: diag2,
                    pattern_2d_len_m: diag2,
                    compliance: (compliance * 2.2).clamp(0.02, 1.0),
                    kind: ClothEdgeKind::DiagonalShear,
                    layer,
                });
            }
        }
    }
    count
}

#[allow(clippy::too_many_arguments)]
fn append_sleeve_panel_apose(
    side_sign: f32,
    role: GarmentPanelRole,
    spec: &GarmentSewingPatternSpec,
    body: &SomatotypeBodyEnvelope,
    vertices: &mut Vec<SewnGarmentVertex>,
    edges: &mut Vec<SewnGarmentEdge>,
    triangles: &mut Vec<[u32; 3]>,
) -> usize {
    if !spec.has_sleeves || spec.sleeve_span_01 <= 0.05 {
        return 0;
    }
    // Confirm 45.0° A-pose rest corrective baseline is strictly zero at bind rest.
    let (delta_deg, corr_01) = compute_shoulder_correctives_v21(A_POSE_REST_ANGLE_DEG);
    debug_assert!(delta_deg.abs() < 1e-5 && corr_01.abs() < 1e-5);

    let angle_rad = A_POSE_REST_ANGLE_DEG.to_radians();
    let axis = [side_sign * angle_rad.cos(), -angle_rad.sin(), 0.0];
    let up_perp = [side_sign * angle_rad.sin(), angle_rad.cos(), 0.0];
    let fwd_perp = [0.0, 0.0, 1.0];
    let pivot = body.shoulder_pivot(side_sign);
    let s_start = 0.14_f32;
    let eff_span = (spec.sleeve_span_01.clamp(0.22, 1.0) - s_start).max(0.10);
    let sleeve_len = body.arm_len_m * eff_span;

    let nu = 6usize;
    let nv = 4usize;
    let start = vertices.len() as u32;
    let layer = spec.layer.ogc_layer_index();

    for iv in 0..nv {
        let v_frac = iv as f32 / (nv - 1) as f32;
        let s_arm = s_start + v_frac * eff_span;
        let r_skin = lerp_f32(body.r_upper_arm, body.r_wrist, s_arm);
        let r_cloth = r_skin + spec.base_ease_m * body.h_scale + 0.003 * v_frac * body.h_scale;
        let center = vec3_add(pivot, vec3_scale(axis, body.arm_len_m * s_arm));
        let inv_mass = if iv == 0 {
            0.0
        } else {
            hermite01(v_frac) * (spec.max_hem_inv_mass * 0.72)
        };

        for iu in 0..nu {
            let u_frac = (iu as f32 + 0.5) / nu as f32;
            // Uniform circumferential spacing aroundTAU so underarm seam matches panel weft length.
            let phi = -std::f32::consts::PI + u_frac * std::f32::consts::TAU;
            let radial_dir = vec3_add(
                vec3_scale(up_perp, phi.cos()),
                vec3_scale(fwd_perp, phi.sin()),
            );
            let rest_pos = vec3_add(center, vec3_scale(radial_dir, r_cloth));
            vertices.push(SewnGarmentVertex {
                rest_pos,
                normal: vec3_normalize_or(radial_dir, [0.0, 1.0, 0.0]),
                panel_uv_m: [
                    u_frac * std::f32::consts::TAU * r_cloth,
                    v_frac * sleeve_len,
                ],
                inv_mass,
                layer,
                safety_bubble_m: spec.safety_bubble_m,
                compliance: spec.warp_compliance,
                tether_stiffness: (1.0 - inv_mass).clamp(0.15, 1.0),
                panel_role: role,
                binding: if side_sign < 0.0 {
                    GarmentSkinBinding::LeftArm { s_01: s_arm }
                } else {
                    GarmentSkinBinding::RightArm { s_01: s_arm }
                },
            });
        }
    }

    push_panel_grid_topology(
        start,
        nu,
        nv,
        spec,
        vertices,
        edges,
        triangles,
        side_sign < 0.0,
    );
    let left_edge: Vec<u32> = (0..nv).map(|iv| start + (iv * nu) as u32).collect();
    let right_edge: Vec<u32> = (0..nv)
        .map(|iv| start + (iv * nu + (nu - 1)) as u32)
        .collect();
    stitch_panel_seam(
        &right_edge,
        &left_edge,
        spec.warp_compliance * 0.6,
        layer,
        vertices,
        edges,
        triangles,
    )
}

#[inline]
fn spatial_body_binding_for_role(
    rest_pos: [f32; 3],
    role: GarmentPanelRole,
    body: &SomatotypeBodyEnvelope,
) -> GarmentSkinBinding {
    let y = rest_pos[1];
    let is_trouser_panel = matches!(
        role,
        GarmentPanelRole::LeftLegFront
            | GarmentPanelRole::LeftLegBack
            | GarmentPanelRole::RightLegFront
            | GarmentPanelRole::RightLegBack
    );
    let (y_crease_top, crease_span) = if is_trouser_panel {
        // Keep unbifurcated trouser hip-rise rings (`iv <= 1`, `y >= y_hip`) horizontal and
        // bifurcated thigh rings (`iv >= 2`) perpendicular (`100%`) to each femur.
        let top = body.y_hip - 0.004 * body.h_scale;
        (top, 0.064 * body.h_scale)
    } else {
        // Continuous unbifurcated bodices, skirts, and long coats fold smoothly from waist to crotch.
        let top = body.y_waist - 0.012 * body.h_scale;
        (top, (top - body.y_crotch).max(0.08 * body.h_scale))
    };

    if y >= y_crease_top {
        GarmentSkinBinding::Torso {
            y_norm_01: ((y - body.y_hip) / (body.y_shoulder - body.y_hip).max(1e-3))
                .clamp(0.0, 1.0),
        }
    } else {
        let spatial_side = (rest_pos[0] / body.leg_x_off.max(0.05)).clamp(-1.0, 1.0);
        let leg_tube_w = hermite01((body.y_hip - 0.02 * body.h_scale - y) / (0.07 * body.h_scale));
        let leg_side = match role {
            GarmentPanelRole::LeftLegFront | GarmentPanelRole::LeftLegBack => {
                lerp_f32(spatial_side, -1.0, leg_tube_w)
            }
            GarmentPanelRole::RightLegFront | GarmentPanelRole::RightLegBack => {
                lerp_f32(spatial_side, 1.0, leg_tube_w)
            }
            _ => spatial_side,
        };
        let leg_s_01 = ((body.y_hip - y) / (body.y_hip - body.y_ankle).max(1e-3)).clamp(0.0, 1.0);
        let leg_weight = hermite01((y_crease_top - y) / crease_span);
        GarmentSkinBinding::LowerBody {
            leg_side,
            leg_s_01,
            leg_weight,
        }
    }
}

/// Compile a deterministic 3-layer (`InnerTop` + `Bottom` + `OuterLayer`) 2D-sewing-pattern OGC
/// garment mesh & constraint graph settled at `45.0°` [`A_POSE_REST_ANGLE_DEG`] from [`ResidentDNA`].
pub fn compile_full_garment_pattern(dna: &ResidentDNA) -> CompiledFullGarmentPattern {
    let body = SomatotypeBodyEnvelope::from_dna(dna);
    let inner_spec = GarmentSewingPatternSpec::inner_top(dna.wardrobe_slots[0]);
    let bottom_spec = GarmentSewingPatternSpec::bottom(dna.wardrobe_slots[1]);
    let outer_spec = GarmentSewingPatternSpec::outer_layer(dna.wardrobe_slots[2]);
    let specs = [inner_spec, bottom_spec, outer_spec];

    let mut vertices = Vec::with_capacity(384);
    let mut edges = Vec::with_capacity(1_280);
    let mut triangles = Vec::with_capacity(640);
    let mut seam_stitch_count = 0usize;
    let mut layer_vertex_ranges = [(0usize, 0usize); FULL_GARMENT_LAYER_COUNT];

    // -------------------------------------------------------------------------
    // Layer 0: InnerTop (`FrontBodice` + `BackBodice` + `45°` A-pose sleeves)
    // -------------------------------------------------------------------------
    let l0_start = vertices.len();
    {
        let nu = 6usize;
        let nv = 5usize;
        let y_top = body.y_shoulder - 0.015 * body.h_scale;
        let drop = (inner_spec.axial_drop_m * body.h_scale)
            .min((y_top - (body.y_crotch + 0.04 * body.h_scale)).max(0.28));
        let front_start = vertices.len() as u32;
        for (panel_idx, role) in [
            (0usize, GarmentPanelRole::FrontBodice),
            (1usize, GarmentPanelRole::BackBodice),
        ] {
            let p_start = vertices.len() as u32;
            for iv in 0..nv {
                let v_frac = iv as f32 / (nv - 1) as f32;
                let y = y_top - drop * v_frac;
                let (rx_skin, rz_skin) = body.torso_radii_at_y(y);
                let ease = inner_spec.base_ease_m * body.h_scale
                    + inner_spec.hem_flare_m * body.h_scale * v_frac;
                let rx = rx_skin + ease;
                let rz = rz_skin + ease;
                let inv_mass = if iv == 0 {
                    0.0
                } else {
                    hermite01(v_frac) * inner_spec.max_hem_inv_mass
                };
                for iu in 0..nu {
                    let u_frac = (iu as f32 + 0.5) / nu as f32;
                    let theta = if panel_idx == 0 {
                        u_frac * std::f32::consts::PI
                    } else {
                        std::f32::consts::PI + u_frac * std::f32::consts::PI
                    };
                    let ct = theta.cos();
                    let st = theta.sin();
                    let pleat = if inner_spec.pleat_count > 0 && panel_idx == 0 {
                        inner_spec.pleat_amplitude_m
                            * body.h_scale
                            * v_frac
                            * (0.5 + 0.5 * (f32::from(inner_spec.pleat_count) * theta).cos())
                    } else {
                        0.0
                    };
                    let rest_pos = [(rx + pleat) * ct, y, (rz + pleat) * st];
                    let nrm = vec3_normalize_or(
                        [ct / rx.max(1e-3), 0.0, st / rz.max(1e-3)],
                        [0.0, 0.0, 1.0],
                    );
                    vertices.push(SewnGarmentVertex {
                        rest_pos,
                        normal: nrm,
                        panel_uv_m: [
                            u_frac * std::f32::consts::PI * 0.5 * (rx + rz),
                            v_frac * drop,
                        ],
                        inv_mass,
                        layer: 0,
                        safety_bubble_m: inner_spec.safety_bubble_m,
                        compliance: inner_spec.warp_compliance,
                        tether_stiffness: (1.0 - inv_mass).clamp(0.18, 1.0),
                        panel_role: role,
                        binding: spatial_body_binding_for_role(rest_pos, role, &body),
                    });
                }
            }
            push_panel_grid_topology(
                p_start,
                nu,
                nv,
                &inner_spec,
                &vertices,
                &mut edges,
                &mut triangles,
                false,
            );
        }
        let back_start = front_start + (nu * nv) as u32;
        let front_right_side: Vec<u32> = (0..nv).map(|iv| front_start + (iv * nu) as u32).collect();
        let front_left_side: Vec<u32> = (0..nv)
            .map(|iv| front_start + (iv * nu + (nu - 1)) as u32)
            .collect();
        let back_left_side: Vec<u32> = (0..nv).map(|iv| back_start + (iv * nu) as u32).collect();
        let back_right_side: Vec<u32> = (0..nv)
            .map(|iv| back_start + (iv * nu + (nu - 1)) as u32)
            .collect();
        seam_stitch_count += stitch_panel_seam(
            &front_left_side,
            &back_left_side,
            inner_spec.warp_compliance * 0.5,
            0,
            &vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += stitch_panel_seam(
            &back_right_side,
            &front_right_side,
            inner_spec.warp_compliance * 0.5,
            0,
            &vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += append_sleeve_panel_apose(
            -1.0,
            GarmentPanelRole::LeftSleeve,
            &inner_spec,
            &body,
            &mut vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += append_sleeve_panel_apose(
            1.0,
            GarmentPanelRole::RightSleeve,
            &inner_spec,
            &body,
            &mut vertices,
            &mut edges,
            &mut triangles,
        );
    }
    layer_vertex_ranges[0] = (l0_start, vertices.len() - l0_start);

    // -------------------------------------------------------------------------
    // Layer 1: Bottom (Pleated/Pencil/A-Line Skirts OR 4-Panel Tailored Trousers)
    // -------------------------------------------------------------------------
    let l1_start = vertices.len();
    let y_waist_top = body.y_waist + 0.015 * body.h_scale;
    let bottom_drop =
        (bottom_spec.axial_drop_m * body.h_scale).min((y_waist_top - body.y_ankle).max(0.32));
    if bottom_spec.is_skirt {
        let nu = 8usize;
        let nv = 9usize;
        let front_start = vertices.len() as u32;
        for (panel_idx, role) in [
            (0usize, GarmentPanelRole::SkirtFrontGore),
            (1usize, GarmentPanelRole::SkirtBackGore),
        ] {
            let p_start = vertices.len() as u32;
            for iv in 0..nv {
                let v_frac = iv as f32 / (nv - 1) as f32;
                let y = y_waist_top - bottom_drop * v_frac;
                let (rx_env, rz_env) = body.torso_radii_at_y(y);
                let flare = bottom_spec.hem_flare_m * body.h_scale * v_frac.powf(1.15);
                let ease = bottom_spec.base_ease_m * body.h_scale + flare;
                let rx = rx_env + ease;
                let rz = rz_env + ease;
                let inv_mass = if iv == 0 {
                    0.0
                } else {
                    hermite01(v_frac) * bottom_spec.max_hem_inv_mass
                };
                for iu in 0..nu {
                    let u_frac = (iu as f32 + 0.5) / nu as f32;
                    let theta = if panel_idx == 0 {
                        u_frac * std::f32::consts::PI
                    } else {
                        std::f32::consts::PI + u_frac * std::f32::consts::PI
                    };
                    let pleat = if bottom_spec.pleat_count > 0 {
                        bottom_spec.pleat_amplitude_m
                            * body.h_scale
                            * v_frac
                            * (0.5 + 0.5 * (f32::from(bottom_spec.pleat_count) * theta).cos())
                    } else {
                        0.0
                    };
                    let ct = theta.cos();
                    let st = theta.sin();
                    let rest_pos = [(rx + pleat) * ct, y, (rz + pleat) * st];
                    let nrm = vec3_normalize_or(
                        [ct / rx.max(1e-3), 0.08, st / rz.max(1e-3)],
                        [0.0, 0.0, 1.0],
                    );
                    vertices.push(SewnGarmentVertex {
                        rest_pos,
                        normal: nrm,
                        panel_uv_m: [
                            u_frac * std::f32::consts::PI * 0.5 * (rx + rz),
                            v_frac * bottom_drop,
                        ],
                        inv_mass,
                        layer: 1,
                        safety_bubble_m: bottom_spec.safety_bubble_m,
                        compliance: bottom_spec.warp_compliance,
                        tether_stiffness: (1.0 - inv_mass * 0.85).clamp(0.14, 1.0),
                        panel_role: role,
                        binding: spatial_body_binding_for_role(rest_pos, role, &body),
                    });
                }
            }
            push_panel_grid_topology(
                p_start,
                nu,
                nv,
                &bottom_spec,
                &vertices,
                &mut edges,
                &mut triangles,
                false,
            );
        }
        let back_start = front_start + (nu * nv) as u32;
        let front_r: Vec<u32> = (0..nv).map(|iv| front_start + (iv * nu) as u32).collect();
        let front_l: Vec<u32> = (0..nv)
            .map(|iv| front_start + (iv * nu + (nu - 1)) as u32)
            .collect();
        let back_l: Vec<u32> = (0..nv).map(|iv| back_start + (iv * nu) as u32).collect();
        let back_r: Vec<u32> = (0..nv)
            .map(|iv| back_start + (iv * nu + (nu - 1)) as u32)
            .collect();
        seam_stitch_count += stitch_panel_seam(
            &front_l,
            &back_l,
            bottom_spec.warp_compliance * 0.5,
            1,
            &vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += stitch_panel_seam(
            &back_r,
            &front_r,
            bottom_spec.warp_compliance * 0.5,
            1,
            &vertices,
            &mut edges,
            &mut triangles,
        );
    } else {
        // Tailored 4-panel trousers: pelvis rise block above `y_crotch` transitioning smoothly
        // into bifurcated left & right leg tubes below `y_crotch`.
        let nu = 5usize;
        let nv = 9usize;
        let mut rise_front_left = Vec::new();
        let mut rise_front_right = Vec::new();
        let mut rise_back_left = Vec::new();
        let mut rise_back_right = Vec::new();

        for (side_idx, side_sign, front_role, back_role) in [
            (
                0usize,
                -1.0_f32,
                GarmentPanelRole::LeftLegFront,
                GarmentPanelRole::LeftLegBack,
            ),
            (
                1usize,
                1.0_f32,
                GarmentPanelRole::RightLegFront,
                GarmentPanelRole::RightLegBack,
            ),
        ] {
            let front_start = vertices.len() as u32;
            for (half_idx, role) in [(0usize, front_role), (1usize, back_role)] {
                let p_start = vertices.len() as u32;
                for iv in 0..nv {
                    let v_frac = iv as f32 / (nv - 1) as f32;
                    let y = y_waist_top - bottom_drop * v_frac;
                    let hip_seat_ease = (1.0 - (v_frac * 2.0).min(1.0)) * 0.0065 * body.h_scale;
                    let ease = bottom_spec.base_ease_m * body.h_scale
                        + hip_seat_ease
                        + bottom_spec.hem_flare_m * body.h_scale * v_frac;
                    let inv_mass = if iv == 0 {
                        0.0
                    } else {
                        hermite01(v_frac) * bottom_spec.max_hem_inv_mass
                    };
                    let leg_blend = match iv {
                        0 => 0.0,
                        1 => 0.14,
                        _ => 1.0,
                    };
                    let (rx_pelvis, rz_pelvis) = body.torso_radii_at_y(y);
                    let r_leg = body.leg_radius_at_y(y) + ease;

                    for iu in 0..nu {
                        let u_frac = (iu as f32 + 0.5) / nu as f32;
                        // Uniform quarter-arc around pelvis and half-arc around leg cylinder so
                        // side outseams, medial inseams, and front/back rise seams have uniform weft pitch.
                        let pelvis_theta = match (side_idx, half_idx) {
                            (0, 0) => {
                                lerp_f32(std::f32::consts::FRAC_PI_2, std::f32::consts::PI, u_frac)
                            }
                            (0, _) => lerp_f32(
                                std::f32::consts::PI,
                                3.0 * std::f32::consts::FRAC_PI_2,
                                u_frac,
                            ),
                            (_, 0) => lerp_f32(0.0, std::f32::consts::FRAC_PI_2, u_frac),
                            (_, _) => lerp_f32(
                                3.0 * std::f32::consts::FRAC_PI_2,
                                std::f32::consts::TAU,
                                u_frac,
                            ),
                        };
                        let leg_theta = if half_idx == 0 {
                            u_frac * std::f32::consts::PI
                        } else {
                            std::f32::consts::PI + u_frac * std::f32::consts::PI
                        };
                        let pelvis_p = [
                            (rx_pelvis + ease) * pelvis_theta.cos(),
                            y,
                            (rz_pelvis + ease) * pelvis_theta.sin(),
                        ];
                        let leg_p = [
                            side_sign * body.leg_x_off + r_leg * leg_theta.cos(),
                            y,
                            r_leg * leg_theta.sin(),
                        ];
                        let rest_pos = [
                            lerp_f32(pelvis_p[0], leg_p[0], leg_blend),
                            y,
                            lerp_f32(pelvis_p[2], leg_p[2], leg_blend),
                        ];
                        let center_x = lerp_f32(0.0, side_sign * body.leg_x_off, leg_blend);
                        let nrm = vec3_normalize_or(
                            [rest_pos[0] - center_x, 0.0, rest_pos[2]],
                            [0.0, 0.0, 1.0],
                        );
                        let vid = vertices.len() as u32;
                        if iv < 2 {
                            match (side_idx, half_idx) {
                                (0, 0) if iu == 0 => rise_front_left.push(vid),
                                (1, 0) if iu == nu - 1 => rise_front_right.push(vid),
                                (0, 1) if iu == nu - 1 => rise_back_left.push(vid),
                                (1, 1) if iu == 0 => rise_back_right.push(vid),
                                _ => {}
                            }
                        }
                        vertices.push(SewnGarmentVertex {
                            rest_pos,
                            normal: nrm,
                            panel_uv_m: [
                                u_frac * std::f32::consts::PI * r_leg,
                                v_frac * bottom_drop,
                            ],
                            inv_mass,
                            layer: 1,
                            safety_bubble_m: bottom_spec.safety_bubble_m,
                            compliance: bottom_spec.warp_compliance,
                            tether_stiffness: (1.0 - inv_mass * 0.80).clamp(0.16, 1.0),
                            panel_role: role,
                            binding: spatial_body_binding_for_role(rest_pos, role, &body),
                        });
                    }
                }
                push_panel_grid_topology(
                    p_start,
                    nu,
                    nv,
                    &bottom_spec,
                    &vertices,
                    &mut edges,
                    &mut triangles,
                    false,
                );
            }
            let back_start = front_start + (nu * nv) as u32;
            let f_zero: Vec<u32> = (0..nv).map(|iv| front_start + (iv * nu) as u32).collect();
            let f_last: Vec<u32> = (0..nv)
                .map(|iv| front_start + (iv * nu + (nu - 1)) as u32)
                .collect();
            let b_zero: Vec<u32> = (0..nv).map(|iv| back_start + (iv * nu) as u32).collect();
            let b_last: Vec<u32> = (0..nv)
                .map(|iv| back_start + (iv * nu + (nu - 1)) as u32)
                .collect();
            // Outseam runs full waist-to-ankle; inseam stitches leg tube below crotch bifurcation.
            if side_idx == 0 {
                seam_stitch_count += stitch_panel_seam(
                    &f_last,
                    &b_zero,
                    bottom_spec.warp_compliance * 0.5,
                    1,
                    &vertices,
                    &mut edges,
                    &mut triangles,
                );
                seam_stitch_count += stitch_panel_seam(
                    &b_last[2..],
                    &f_zero[2..],
                    bottom_spec.warp_compliance * 0.5,
                    1,
                    &vertices,
                    &mut edges,
                    &mut triangles,
                );
            } else {
                seam_stitch_count += stitch_panel_seam(
                    &b_last,
                    &f_zero,
                    bottom_spec.warp_compliance * 0.5,
                    1,
                    &vertices,
                    &mut edges,
                    &mut triangles,
                );
                seam_stitch_count += stitch_panel_seam(
                    &f_last[2..],
                    &b_zero[2..],
                    bottom_spec.warp_compliance * 0.5,
                    1,
                    &vertices,
                    &mut edges,
                    &mut triangles,
                );
            }
        }
        seam_stitch_count += stitch_panel_seam(
            &rise_front_right,
            &rise_front_left,
            bottom_spec.warp_compliance * 0.5,
            1,
            &vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += stitch_panel_seam(
            &rise_back_left,
            &rise_back_right,
            bottom_spec.warp_compliance * 0.5,
            1,
            &vertices,
            &mut edges,
            &mut triangles,
        );
    }
    layer_vertex_ranges[1] = (l1_start, vertices.len() - l1_start);

    // -------------------------------------------------------------------------
    // Layer 2: OuterLayer (`LeftFrontPanel`/`RightFrontPanel`/`ApronBibSkirt` + `BackPanel` + sleeves)
    // Enforces strict radial nesting `r_layer2 > r_layer1 > r_layer0 > r_skin` over skirts & trousers!
    // -------------------------------------------------------------------------
    let l2_start = vertices.len();
    {
        let nu = 6usize;
        let nv = 9usize;
        let y_top = body.y_shoulder - 0.008 * body.h_scale;
        let outer_drop = (outer_spec.axial_drop_m * body.h_scale)
            .min((y_top - (body.y_ankle + 0.06 * body.h_scale)).max(0.38));
        let front_role = if outer_spec.slot_id == 10 {
            GarmentPanelRole::ApronBibSkirt
        } else {
            GarmentPanelRole::LeftFrontPanel
        };
        let front_start = vertices.len() as u32;
        for (panel_idx, role) in [(0usize, front_role), (1usize, GarmentPanelRole::BackPanel)] {
            let p_start = vertices.len() as u32;
            for iv in 0..nv {
                let v_frac = iv as f32 / (nv - 1) as f32;
                let y = y_top - outer_drop * v_frac;
                let (rx_skin, rz_skin) = body.torso_radii_at_y(y);
                // Account for underlying Layer 1 skirt/trouser flare below `y_waist_top` so long
                // coats/aprons always drape outside pleated & A-line skirts (`0` layer inversions!).
                let underlying_l1_extra = if y <= y_waist_top {
                    let b_v = ((y_waist_top - y) / bottom_drop.max(1e-3)).clamp(0.0, 1.0);
                    let b_flare = if bottom_spec.is_skirt {
                        bottom_spec.hem_flare_m * body.h_scale * b_v.powf(1.15)
                            + bottom_spec.pleat_amplitude_m * body.h_scale * b_v
                    } else {
                        bottom_spec.hem_flare_m * body.h_scale * b_v
                    };
                    bottom_spec.base_ease_m * body.h_scale + b_flare + 0.0150 * body.h_scale
                } else {
                    0.0
                };
                let own_ease = outer_spec.base_ease_m * body.h_scale
                    + outer_spec.hem_flare_m * body.h_scale * v_frac.powf(1.2);
                let ease = own_ease.max(underlying_l1_extra);
                let rx = rx_skin + ease;
                let rz = rz_skin + ease;
                let inv_mass = if iv == 0 {
                    0.0
                } else {
                    hermite01(v_frac) * outer_spec.max_hem_inv_mass
                };

                for iu in 0..nu {
                    let u_frac = (iu as f32 + 0.5) / nu as f32;
                    let theta = if panel_idx == 0 {
                        u_frac * std::f32::consts::PI
                    } else {
                        std::f32::consts::PI + u_frac * std::f32::consts::PI
                    };
                    let ct = theta.cos();
                    let st = theta.sin();
                    let rest_pos = [rx * ct, y, rz * st];
                    let nrm = vec3_normalize_or(
                        [ct / rx.max(1e-3), 0.04, st / rz.max(1e-3)],
                        [0.0, 0.0, 1.0],
                    );
                    let actual_role = if panel_idx == 0 && outer_spec.slot_id != 10 && iu * 2 < nu {
                        GarmentPanelRole::RightFrontPanel
                    } else {
                        role
                    };
                    let binding = spatial_body_binding_for_role(rest_pos, actual_role, &body);
                    vertices.push(SewnGarmentVertex {
                        rest_pos,
                        normal: nrm,
                        panel_uv_m: [
                            u_frac * std::f32::consts::PI * 0.5 * (rx + rz),
                            v_frac * outer_drop,
                        ],
                        inv_mass,
                        layer: 2,
                        safety_bubble_m: outer_spec.safety_bubble_m,
                        compliance: outer_spec.warp_compliance,
                        tether_stiffness: (1.0 - inv_mass * 0.85).clamp(0.14, 1.0),
                        panel_role: actual_role,
                        binding,
                    });
                }
            }
            push_panel_grid_topology(
                p_start,
                nu,
                nv,
                &outer_spec,
                &vertices,
                &mut edges,
                &mut triangles,
                false,
            );
        }
        let back_start = front_start + (nu * nv) as u32;
        let front_r: Vec<u32> = (0..nv).map(|iv| front_start + (iv * nu) as u32).collect();
        let front_l: Vec<u32> = (0..nv)
            .map(|iv| front_start + (iv * nu + (nu - 1)) as u32)
            .collect();
        let back_l: Vec<u32> = (0..nv).map(|iv| back_start + (iv * nu) as u32).collect();
        let back_r: Vec<u32> = (0..nv)
            .map(|iv| back_start + (iv * nu + (nu - 1)) as u32)
            .collect();
        seam_stitch_count += stitch_panel_seam(
            &front_l,
            &back_l,
            outer_spec.warp_compliance * 0.5,
            2,
            &vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += stitch_panel_seam(
            &back_r,
            &front_r,
            outer_spec.warp_compliance * 0.5,
            2,
            &vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += append_sleeve_panel_apose(
            -1.0,
            GarmentPanelRole::LeftSleeve,
            &outer_spec,
            &body,
            &mut vertices,
            &mut edges,
            &mut triangles,
        );
        seam_stitch_count += append_sleeve_panel_apose(
            1.0,
            GarmentPanelRole::RightSleeve,
            &outer_spec,
            &body,
            &mut vertices,
            &mut edges,
            &mut triangles,
        );
    }
    layer_vertex_ranges[2] = (l2_start, vertices.len() - l2_start);

    CompiledFullGarmentPattern {
        apose_rest_angle_deg: A_POSE_REST_ANGLE_DEG,
        height_m: body.height_m,
        specs,
        vertices,
        edges,
        triangles,
        seam_stitch_count,
        layer_vertex_ranges,
    }
}

/// Parametric helical lock-curl groom specification (`GroomLab` Apache-2.0 style guide curves)
/// covering all `MODULAR_HAIRSTYLE_COUNT = 48` hairstyles on OGC `layer = 3`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct HairLockGuideSpec {
    pub style_id: u16,
    pub family_name: &'static str,
    pub ogc_layer: u8,
    pub lock_count: u8,
    pub points_per_lock: u8,
    pub strand_length_m: f32,
    pub helix_radius_m: f32,
    pub helix_turns: f32,
    pub clump_taper_01: f32,
    pub gravity_droop_m: f32,
    pub root_lift_m: f32,
    pub ribbon_half_width_m: f32,
    pub bend_compliance: f32,
    pub twist_compliance: f32,
    pub tip_inv_mass: f32,
}

impl HairLockGuideSpec {
    const FAMILY_NAMES: [&'static str; 6] = [
        "Textured Short Crop",
        "Wavy Parisian Bob",
        "Shoulder Helical Locks",
        "Defined Spiral Ringlets",
        "Braided Crown Sweep",
        "Cascading Coiled Waves",
    ];

    /// Deterministic catalog mapping across all `0..MODULAR_HAIRSTYLE_COUNT` (`48`) hairstyles.
    pub fn for_style(style_id: u16) -> Self {
        let sid = style_id % MODULAR_HAIRSTYLE_COUNT;
        let family = (sid / 8) as usize;
        let variant = f32::from(sid % 8);
        let v01 = variant / 7.0;

        let (locks_base, pts, len_range, rad_range, turns_range, droop_range, tip_mass) =
            match family {
                0 => (
                    10_u8,
                    5_u8,
                    (0.055, 0.105),
                    (0.0020, 0.0065),
                    (0.25, 0.95),
                    (0.008, 0.022),
                    0.55,
                ),
                1 => (
                    12_u8,
                    6_u8,
                    (0.130, 0.205),
                    (0.0045, 0.0110),
                    (0.80, 1.85),
                    (0.025, 0.050),
                    0.76,
                ),
                2 => (
                    14_u8,
                    7_u8,
                    (0.215, 0.300),
                    (0.0065, 0.0150),
                    (1.35, 2.75),
                    (0.045, 0.082),
                    0.88,
                ),
                3 => (
                    16_u8,
                    8_u8,
                    (0.180, 0.290),
                    (0.0105, 0.0210),
                    (2.40, 4.60),
                    (0.038, 0.074),
                    0.92,
                ),
                4 => (
                    12_u8,
                    6_u8,
                    (0.145, 0.235),
                    (0.0040, 0.0095),
                    (1.60, 3.40),
                    (0.020, 0.048),
                    0.72,
                ),
                _ => (
                    16_u8,
                    8_u8,
                    (0.270, 0.390),
                    (0.0080, 0.0185),
                    (1.90, 4.10),
                    (0.065, 0.115),
                    0.96,
                ),
            };

        Self {
            style_id: sid,
            family_name: Self::FAMILY_NAMES[family],
            ogc_layer: HAIR_OGC_LAYER_INDEX,
            lock_count: locks_base + (sid % 4) as u8,
            points_per_lock: pts,
            strand_length_m: lerp_f32(len_range.0, len_range.1, v01),
            helix_radius_m: lerp_f32(rad_range.0, rad_range.1, v01),
            helix_turns: lerp_f32(turns_range.0, turns_range.1, v01),
            clump_taper_01: lerp_f32(0.32, 0.76, ((sid * 3) % 8) as f32 / 7.0),
            gravity_droop_m: lerp_f32(droop_range.0, droop_range.1, v01),
            root_lift_m: lerp_f32(0.009, 0.020, ((sid * 5) % 8) as f32 / 7.0),
            ribbon_half_width_m: lerp_f32(0.007, 0.014, 1.0 - v01 * 0.4),
            bend_compliance: lerp_f32(0.08, 0.22, v01),
            twist_compliance: lerp_f32(0.14, 0.32, v01),
            tip_inv_mass: (tip_mass + 0.03 * v01).clamp(0.45, 0.98),
        }
    }
}

/// One parametric helical lock-curl guide curve anchored on the cranial scalp (`s = 0` pinned).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HairLockGuideCurve {
    pub lock_index: u8,
    pub azimuth_rad: f32,
    pub points: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub inv_masses: Vec<f32>,
    pub radii_m: Vec<f32>,
}

/// Flattened `layer = 3` OGC vertex for lock-curl hair ribbon simulation & rendering.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HairRibbonVertex {
    pub rest_pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub inv_mass: f32,
    pub safety_bubble_m: f32,
    pub compliance: f32,
}

/// Compiled helical lock-curl hair guide curves and `layer = 3` OGC ribbon topology.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CompiledHairLockGuides {
    pub spec: HairLockGuideSpec,
    pub locks: Vec<HairLockGuideCurve>,
    pub vertices: Vec<HairRibbonVertex>,
    pub edges: Vec<SewnGarmentEdge>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, Debug)]
struct Capsule3 {
    a: [f32; 3],
    b: [f32; 3],
    radius: f32,
}

impl Capsule3 {
    #[inline]
    fn closest_point(&self, p: [f32; 3]) -> [f32; 3] {
        let ab = vec3_sub(self.b, self.a);
        let ab_sq = vec3_dot(ab, ab);
        let t = if ab_sq > 1e-8 {
            (vec3_dot(vec3_sub(p, self.a), ab) / ab_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        vec3_add(self.a, vec3_scale(ab, t))
    }

    #[inline]
    fn signed_dist_and_normal(&self, p: [f32; 3]) -> (f32, [f32; 3]) {
        let c = self.closest_point(p);
        let diff = vec3_sub(p, c);
        let dist = vec3_len(diff);
        if dist > 1e-6 {
            (
                dist - self.radius,
                [diff[0] / dist, diff[1] / dist, diff[2] / dist],
            )
        } else {
            (-self.radius, [0.0, 0.0, 1.0])
        }
    }
}

/// Compile `GroomLab`-inspired parametric helical lock-curl hair guides and `layer = 3` OGC
/// ribbon constraints for any [`ResidentDNA`] (`0..MODULAR_HAIRSTYLE_COUNT = 48`).
pub fn compile_hair_lock_guides(dna: &ResidentDNA) -> CompiledHairLockGuides {
    let body = SomatotypeBodyEnvelope::from_dna(dna);
    let spec = HairLockGuideSpec::for_style(dna.hair_style_id);
    let outer_spec = GarmentSewingPatternSpec::outer_layer(dna.wardrobe_slots[2]);

    let head_center = [0.0, body.y_head_center, 0.006 * body.h_scale];
    let head_r = body.head_radii[0]
        .max(body.head_radii[1] * 0.86)
        .max(body.head_radii[2]);
    let collar_clearance = outer_spec.base_ease_m * body.h_scale + 0.010 * body.h_scale;
    let guard_capsules = [
        // Cranial sphere-capsule
        Capsule3 {
            a: [
                head_center[0],
                head_center[1] - 0.02 * body.h_scale,
                head_center[2],
            ],
            b: [
                head_center[0],
                head_center[1] + 0.025 * body.h_scale,
                head_center[2],
            ],
            radius: head_r,
        },
        // Neck + outer collar guard
        Capsule3 {
            a: [0.0, body.y_shoulder - 0.02 * body.h_scale, 0.0],
            b: [0.0, body.y_neck + 0.04 * body.h_scale, 0.004 * body.h_scale],
            radius: 0.062 * body.h_scale + collar_clearance,
        },
        // Upper torso & shoulder yoke guard
        Capsule3 {
            a: [
                -body.rx_shoulder * 0.82,
                body.y_shoulder - 0.04 * body.h_scale,
                0.0,
            ],
            b: [
                body.rx_shoulder * 0.82,
                body.y_shoulder - 0.04 * body.h_scale,
                0.0,
            ],
            radius: body.rz_chest * 0.86 + collar_clearance,
        },
    ];

    let n_locks = usize::from(spec.lock_count.max(6));
    let n_pts = usize::from(spec.points_per_lock.max(4));
    let mut locks = Vec::with_capacity(n_locks);
    let mut vertices = Vec::with_capacity(n_locks * n_pts * 2);
    let mut edges = Vec::with_capacity(n_locks * n_pts * 5);
    let mut triangles = Vec::with_capacity(n_locks * (n_pts - 1) * 2);

    for li in 0..n_locks {
        let frac = (li as f32 + 0.5) / n_locks as f32;
        // Span azimuth across temples, sides, and back of cranium (`0.62*PI .. 2.38*PI`),
        // keeping the facial mask (`+Z` around `PI/2`) unobstructed.
        let azimuth = std::f32::consts::PI * (0.64 + frac * 1.72);
        let crown_elev = 0.24 + 0.34 * ((li * 7 + (dna.seed as usize & 7)) % 5) as f32 / 4.0;
        let ca = azimuth.cos();
        let sa = azimuth.sin();
        let ce = crown_elev.cos();
        let se = crown_elev.sin();

        let root_dir = vec3_normalize_or([ca * ce, se, sa * ce], [0.0, 1.0, 0.0]);
        let root_pos = [
            head_center[0] + root_dir[0] * (body.head_radii[0] + 0.004 * body.h_scale),
            head_center[1] + root_dir[1] * (body.head_radii[1] + 0.004 * body.h_scale),
            head_center[2] + root_dir[2] * (body.head_radii[2] + 0.004 * body.h_scale),
        ];

        let phase_0 = (pcg_stream_u32(dna.seed, 300 + li as u32) & 0xffff) as f32 / 65535.0
            * std::f32::consts::TAU;
        let radial_horiz = vec3_normalize_or([ca, 0.0, sa], [1.0, 0.0, 0.0]);
        let b1 = vec3_normalize_or([-sa, 0.0, ca], [0.0, 0.0, 1.0]);
        let b2 = radial_horiz;

        let strand_len = spec.strand_length_m * body.h_scale;
        let droop = spec.gravity_droop_m * body.h_scale;
        let lift = spec.root_lift_m * body.h_scale;
        let helix_r = spec.helix_radius_m * body.h_scale;

        let mut pts = Vec::with_capacity(n_pts);
        let mut nrms = Vec::with_capacity(n_pts);
        let mut masses = Vec::with_capacity(n_pts);
        let mut radii = Vec::with_capacity(n_pts);

        let ribbon_base = vertices.len() as u32;

        for pi in 0..n_pts {
            let s = pi as f32 / (n_pts - 1) as f32;
            let inv_mass = if pi == 0 {
                0.0
            } else {
                hermite01(s) * spec.tip_inv_mass
            };
            let out_push = lift * (s * std::f32::consts::FRAC_PI_2).sin()
                + strand_len * 0.28 * s * (1.0 - 0.35 * s);
            let down_drop = strand_len * 0.86 * s + droop * s * s;
            let centerline = [
                root_pos[0] + radial_horiz[0] * out_push,
                root_pos[1] + root_dir[1].max(0.0) * lift * (1.0 - s) * s * 2.0 - down_drop,
                root_pos[2] + radial_horiz[2] * out_push,
            ];

            let root_ramp = hermite01((s * 2.2).min(1.0));
            let taper = 1.0 - 0.45 * spec.clump_taper_01 * s;
            let r_cur = if pi == 0 {
                0.0
            } else {
                helix_r * root_ramp * taper
            };
            let phase = phase_0 + std::f32::consts::TAU * spec.helix_turns * s;
            let helix_off = vec3_add(
                vec3_scale(b1, r_cur * phase.cos()),
                vec3_scale(b2, r_cur * phase.sin()),
            );
            let mut p = vec3_add(centerline, helix_off);

            if pi > 0 {
                for cap in &guard_capsules {
                    let (sd, n) = cap.signed_dist_and_normal(p);
                    let min_clear = 0.006 * body.h_scale;
                    if sd < min_clear {
                        p = vec3_add(p, vec3_scale(n, min_clear - sd));
                    }
                }
            }

            let out_nrm = vec3_normalize_or(
                [
                    p[0] - head_center[0],
                    (p[1] - head_center[1]) * 0.35,
                    p[2] - head_center[2],
                ],
                radial_horiz,
            );
            let half_w =
                spec.ribbon_half_width_m * body.h_scale * (1.0 - 0.55 * spec.clump_taper_01 * s);
            let side_off = vec3_scale(b1, half_w);
            let v_left = vec3_sub(p, side_off);
            let v_right = vec3_add(p, side_off);

            vertices.push(HairRibbonVertex {
                rest_pos: v_left,
                normal: out_nrm,
                uv: [0.0, s],
                inv_mass,
                safety_bubble_m: 0.007,
                compliance: spec.bend_compliance,
            });
            vertices.push(HairRibbonVertex {
                rest_pos: v_right,
                normal: out_nrm,
                uv: [1.0, s],
                inv_mass,
                safety_bubble_m: 0.007,
                compliance: spec.bend_compliance,
            });

            if inv_mass > 0.0 {
                let l_id = ribbon_base + (pi * 2) as u32;
                let r_id = l_id + 1;
                let w_len = vec3_dist(v_left, v_right).max(1e-4);
                edges.push(SewnGarmentEdge {
                    a: l_id,
                    b: r_id,
                    rest_len_m: w_len,
                    pattern_2d_len_m: w_len,
                    compliance: spec.bend_compliance * 0.5,
                    kind: ClothEdgeKind::StructuralWeft,
                    layer: HAIR_OGC_LAYER_INDEX,
                });
            }

            pts.push(p);
            nrms.push(out_nrm);
            masses.push(inv_mass);
            radii.push(half_w);
        }

        for pi in 0..(n_pts - 1) {
            let l0 = ribbon_base + (pi * 2) as u32;
            let r0 = l0 + 1;
            let l1 = l0 + 2;
            let r1 = l0 + 3;
            triangles.push([l0, r0, r1]);
            triangles.push([l0, r1, l1]);

            for &(a, b, comp, kind) in &[
                (
                    l0,
                    l1,
                    spec.bend_compliance * 0.4,
                    ClothEdgeKind::HairStrandSegment,
                ),
                (
                    r0,
                    r1,
                    spec.bend_compliance * 0.4,
                    ClothEdgeKind::HairStrandSegment,
                ),
                (l0, r1, spec.twist_compliance, ClothEdgeKind::DiagonalShear),
                (r0, l1, spec.twist_compliance, ClothEdgeKind::DiagonalShear),
            ] {
                if vertices[a as usize].inv_mass > 0.0 || vertices[b as usize].inv_mass > 0.0 {
                    let len =
                        vec3_dist(vertices[a as usize].rest_pos, vertices[b as usize].rest_pos)
                            .max(1e-4);
                    edges.push(SewnGarmentEdge {
                        a,
                        b,
                        rest_len_m: len,
                        pattern_2d_len_m: len,
                        compliance: comp,
                        kind,
                        layer: HAIR_OGC_LAYER_INDEX,
                    });
                }
            }

            if pi + 2 < n_pts {
                let l2 = l0 + 4;
                let r2 = r0 + 4;
                for &(a, b) in &[(l0, l2), (r0, r2)] {
                    let len =
                        vec3_dist(vertices[a as usize].rest_pos, vertices[b as usize].rest_pos)
                            .max(1e-4);
                    edges.push(SewnGarmentEdge {
                        a,
                        b,
                        rest_len_m: len,
                        pattern_2d_len_m: len,
                        compliance: spec.twist_compliance,
                        kind: ClothEdgeKind::HairHelixCurlSpring,
                        layer: HAIR_OGC_LAYER_INDEX,
                    });
                }
            }
        }

        locks.push(HairLockGuideCurve {
            lock_index: li as u8,
            azimuth_rad: azimuth,
            points: pts,
            normals: nrms,
            inv_masses: masses,
            radii_m: radii,
        });
    }

    CompiledHairLockGuides {
        spec,
        locks,
        vertices,
        edges,
        triangles,
    }
}

/// Locked orthographic triptych framing views (`--fit-triptych`: Front, 3-Quarter, Profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FitTriptychView {
    Front,
    ThreeQuarter,
    Profile,
}

impl FitTriptychView {
    pub const ALL: [Self; 3] = [Self::Front, Self::ThreeQuarter, Self::Profile];

    #[inline]
    pub fn project_uv_depth(self, p: [f32; 3], height_m: f32) -> (f32, f32, f32) {
        let span = (height_m * 0.72).max(0.85);
        let (horiz, depth) = match self {
            Self::Front => (p[0], p[2]),
            Self::ThreeQuarter => {
                let c = std::f32::consts::FRAC_1_SQRT_2;
                (p[0] * c - p[2] * c, p[0] * c + p[2] * c)
            }
            Self::Profile => (p[2], p[0]),
        };
        (
            horiz / span,
            (p[1] + 0.08) / (height_m + 0.34).max(1.2),
            depth / span,
        )
    }
}

/// Posture sweep evaluated by the automated somatotype `--fit-triptych` critic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FitTriptychPose {
    StandingRelaxed,
    WalkingStride,
    SeatedFourCourseDining,
}

impl FitTriptychPose {
    pub const ALL: [Self; 3] = [
        Self::StandingRelaxed,
        Self::WalkingStride,
        Self::SeatedFourCourseDining,
    ];
}

/// Aggregate verification report from [`evaluate_somatotype_fit_triptych_critic`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SomatotypeFitTriptychReport {
    pub somatotypes_evaluated: usize,
    pub poses_evaluated: usize,
    pub triptych_frames_evaluated: usize,
    pub garments_covered: usize,
    pub hairstyles_covered: usize,
    pub skin_through_cloth_inversions: usize,
    pub layer_order_inversions: usize,
    pub hair_penetrations: usize,
    pub seated_furniture_penetrations: usize,
    pub out_of_frame_triptych_vertices: usize,
    pub max_fabric_strain: f32,
    pub min_skin_clearance_m: f32,
    pub min_inter_layer_clearance_m: f32,
    pub passed: bool,
}

#[derive(Clone, Copy)]
struct PosedSkeletonFrame {
    pelvis_y_shift: f32,
    left_hip_pitch_rad: f32,
    right_hip_pitch_rad: f32,
    left_knee_pitch_rad: f32,
    right_knee_pitch_rad: f32,
    left_arm_drop_deg: f32,
    right_arm_drop_deg: f32,
    left_arm_pitch_fwd_rad: f32,
    right_arm_pitch_fwd_rad: f32,
}

impl PosedSkeletonFrame {
    fn for_pose(pose: FitTriptychPose, body: &SomatotypeBodyEnvelope, course_idx: usize) -> Self {
        match pose {
            FitTriptychPose::StandingRelaxed => Self {
                pelvis_y_shift: 0.0,
                left_hip_pitch_rad: 0.0,
                right_hip_pitch_rad: 0.0,
                left_knee_pitch_rad: 0.0,
                right_knee_pitch_rad: 0.0,
                left_arm_drop_deg: 76.0,
                right_arm_drop_deg: 76.0,
                left_arm_pitch_fwd_rad: 0.04,
                right_arm_pitch_fwd_rad: 0.04,
            },
            FitTriptychPose::WalkingStride => Self {
                pelvis_y_shift: -0.012 * body.h_scale,
                left_hip_pitch_rad: -0.26,
                right_hip_pitch_rad: 0.20,
                left_knee_pitch_rad: 0.16,
                right_knee_pitch_rad: 0.08,
                left_arm_drop_deg: 73.0,
                right_arm_drop_deg: 73.0,
                left_arm_pitch_fwd_rad: 0.20,
                right_arm_pitch_fwd_rad: -0.22,
            },
            FitTriptychPose::SeatedFourCourseDining => {
                // Cycle across all 4 seated dining courses (soup spoon, fork+knife, pastry fork, teacup),
                // raising hands/utensils cleanly above the `0.75 m` tabletop (`> 20 cm` clear of seated lap).
                let reach_pitch = match course_idx % 4 {
                    0 => -0.92,
                    1 => -0.84,
                    2 => -0.88,
                    _ => -1.02,
                };
                let seat_top_y = 0.46 * body.h_scale;
                let desired_hip_y = seat_top_y + body.rz_hip * 0.96 + 0.036;
                Self {
                    pelvis_y_shift: desired_hip_y - body.y_hip,
                    left_hip_pitch_rad: -1.49,
                    right_hip_pitch_rad: -1.49,
                    left_knee_pitch_rad: 1.49,
                    right_knee_pitch_rad: 1.49,
                    left_arm_drop_deg: 50.0,
                    right_arm_drop_deg: 48.0,
                    left_arm_pitch_fwd_rad: -0.78,
                    right_arm_pitch_fwd_rad: reach_pitch,
                }
            }
        }
    }
}

#[inline]
fn rotate_x_around(p: [f32; 3], pivot: [f32; 3], angle_rad: f32) -> [f32; 3] {
    let rel = vec3_sub(p, pivot);
    let c = angle_rad.cos();
    let s = angle_rad.sin();
    [
        pivot[0] + rel[0],
        pivot[1] + rel[1] * c - rel[2] * s,
        pivot[2] + rel[1] * s + rel[2] * c,
    ]
}

#[inline]
fn rotate_z_around(p: [f32; 3], pivot: [f32; 3], angle_rad: f32) -> [f32; 3] {
    let rel = vec3_sub(p, pivot);
    let c = angle_rad.cos();
    let s = angle_rad.sin();
    [
        pivot[0] + rel[0] * c - rel[1] * s,
        pivot[1] + rel[0] * s + rel[1] * c,
        pivot[2] + rel[2],
    ]
}

fn deform_garment_vertex_to_pose(
    v: &SewnGarmentVertex,
    body: &SomatotypeBodyEnvelope,
    frame: &PosedSkeletonFrame,
) -> [f32; 3] {
    let max_hip_flex = (-frame.left_hip_pitch_rad)
        .max(-frame.right_hip_pitch_rad)
        .max(0.0);
    let seated_flex_01 = ((max_hip_flex - 0.35) / 1.14).clamp(0.0, 1.0);
    // Anatomical seated pelvic-femoral rhythm (`~18 deg` posterior pelvic tilt + `+0.34 * r_thigh`
    // inguinal pivot lift fading smoothly to `0` across the lumbar waist): raises anterior hip rows
    // above the horizontal femur equator while dipping posterior seat rows toward the hamstring!
    let mut p_shifted = [
        v.rest_pos[0],
        v.rest_pos[1] + frame.pelvis_y_shift,
        v.rest_pos[2],
    ];
    let existing_leg_w = match v.binding {
        GarmentSkinBinding::LowerBody { leg_weight, .. } => leg_weight,
        _ => 0.0,
    };
    if seated_flex_01 > 1e-4 && v.rest_pos[1] >= body.y_hip - 0.01 * body.h_scale {
        let fade = (1.0 - hermite01((v.rest_pos[1] - body.y_hip).max(0.0) / (0.24 * body.h_scale)))
            * (1.0 - existing_leg_w);
        if fade > 1e-4 {
            let pelvis_pivot = [0.0, body.y_hip + frame.pelvis_y_shift, 0.0];
            p_shifted = rotate_x_around(p_shifted, pelvis_pivot, -0.32 * seated_flex_01 * fade);
            p_shifted[1] += seated_flex_01 * body.r_thigh * 0.36 * fade;
        }
    }
    match v.binding {
        GarmentSkinBinding::Torso { .. } => p_shifted,
        GarmentSkinBinding::LeftArm { s_01 } => {
            let (delta_deg, corr_01) = compute_shoulder_correctives_v21(frame.left_arm_drop_deg);
            let sp = body.shoulder_pivot(-1.0);
            let pivot = [sp[0], sp[1] + frame.pelvis_y_shift, sp[2]];
            let mut p = rotate_z_around(p_shifted, pivot, delta_deg.to_radians());
            p = rotate_x_around(p, pivot, frame.left_arm_pitch_fwd_rad);
            let deltoid_lift =
                corr_01 * (1.0 - (s_01 / 0.35).clamp(0.0, 1.0)) * 0.004 * body.h_scale;
            [p[0] - deltoid_lift, p[1] + deltoid_lift * 0.5, p[2]]
        }
        GarmentSkinBinding::RightArm { s_01 } => {
            let (delta_deg, corr_01) = compute_shoulder_correctives_v21(frame.right_arm_drop_deg);
            let sp = body.shoulder_pivot(1.0);
            let pivot = [sp[0], sp[1] + frame.pelvis_y_shift, sp[2]];
            let mut p = rotate_z_around(p_shifted, pivot, -delta_deg.to_radians());
            p = rotate_x_around(p, pivot, frame.right_arm_pitch_fwd_rad);
            let deltoid_lift =
                corr_01 * (1.0 - (s_01 / 0.35).clamp(0.0, 1.0)) * 0.004 * body.h_scale;
            [p[0] + deltoid_lift, p[1] + deltoid_lift * 0.5, p[2]]
        }
        GarmentSkinBinding::LowerBody {
            leg_side,
            leg_s_01,
            leg_weight,
        } => {
            if leg_weight <= 1e-4 {
                return p_shifted;
            }
            let r_blend = ((leg_side + 1.0) * 0.5).clamp(0.0, 1.0);
            let raw_hip_pitch =
                lerp_f32(frame.left_hip_pitch_rad, frame.right_hip_pitch_rad, r_blend);
            let raw_knee_pitch = lerp_f32(
                frame.left_knee_pitch_rad,
                frame.right_knee_pitch_rad,
                r_blend,
            );
            let hip_pitch = raw_hip_pitch * leg_weight;
            let knee_pitch = raw_knee_pitch * leg_weight;

            // Uniform axial cuff/hem ride-up (`y`-only so bifurcated leg weft rings stay planar
            // while keeping proximal thigh rings clear of the lower abdomen when seated).
            let flex_angle = (-hip_pitch).max(0.0);
            let ride_up = body.r_thigh * flex_angle * 0.40 * hermite01(leg_s_01 * 2.3);
            let p_pre = [p_shifted[0], p_shifted[1] + ride_up, p_shifted[2]];

            let side_x = lerp_f32(-body.leg_x_off, body.leg_x_off, r_blend);
            let hip_pivot = [side_x, body.y_hip + frame.pelvis_y_shift, 0.0];
            let knee_rest = [side_x, body.y_knee + frame.pelvis_y_shift, 0.0];
            let knee_posed = rotate_x_around(knee_rest, hip_pivot, hip_pitch);
            let mut out = rotate_x_around(p_pre, hip_pivot, hip_pitch);
            let knee_s_01 = ((body.y_hip - body.y_knee) / (body.y_hip - body.y_ankle).max(1e-3))
                .clamp(0.3, 0.7);
            let knee_start = knee_s_01 - 0.055;
            if leg_s_01 > knee_start {
                let shin_w = hermite01((leg_s_01 - knee_start) / 0.15);
                out = rotate_x_around(out, knee_posed, knee_pitch * shin_w);
            }
            out
        }
    }
}

fn build_posed_body_and_furniture_capsules(
    body: &SomatotypeBodyEnvelope,
    frame: &PosedSkeletonFrame,
    pose: FitTriptychPose,
    body_caps: &mut Vec<Capsule3>,
    furn_caps: &mut Vec<Capsule3>,
) {
    body_caps.clear();
    furn_caps.clear();
    let dy = frame.pelvis_y_shift;

    // Rounded-corner dual-rim pelvis & torso stadiums: center capsule spans full `dx_center` across
    // both hip sockets while front/back rims taper to `0.78 * dx_center` at `0.925 * rz`, trimming
    // the 45-degree rectangular corner bulge on wide `hip_w = +127` somatotypes without denting glutes.
    {
        let y_pelvis = body.y_hip + 0.032 * body.h_scale;
        let (rx_p, rz_p) = body.torso_radii_at_y(y_pelvis);
        let r_small = (lerp_f32(body.r_knee, body.r_thigh, 0.65) * 0.89).min(rz_p * 0.93);
        let dx_center = (rx_p * 0.942 - r_small).max(0.0);
        let dz_p = (rz_p * 0.925 - r_small).max(0.0);
        body_caps.push(Capsule3 {
            a: [-dx_center, y_pelvis + dy, 0.0],
            b: [dx_center, y_pelvis + dy, 0.0],
            radius: r_small,
        });
        if dz_p > 0.004 {
            let dx_rim = dx_center * 0.78;
            for z_off in [-dz_p, dz_p] {
                body_caps.push(Capsule3 {
                    a: [-dx_rim, y_pelvis + dy, z_off],
                    b: [dx_rim, y_pelvis + dy, z_off],
                    radius: r_small,
                });
            }
        }
    }
    // Horizontal X-symmetric stadium torso slices starting at `t_torso = 0.22` (`~y_waist`).
    for t_torso in [0.22_f32, 0.40, 0.58, 0.76, 0.92] {
        let y_lvl = lerp_f32(body.y_hip, body.y_shoulder - 0.02 * body.h_scale, t_torso);
        let (rx_lvl, rz_lvl) = body.torso_radii_at_y(y_lvl);
        let r_small = (body.r_thigh * 1.04).min(rz_lvl * 0.935);
        let dx_center = (rx_lvl * 0.942 - r_small).max(0.0);
        let dz_lvl = (rz_lvl * 0.928 - r_small).max(0.0);
        body_caps.push(Capsule3 {
            a: [-dx_center, y_lvl + dy, 0.0],
            b: [dx_center, y_lvl + dy, 0.0],
            radius: r_small,
        });
        if dz_lvl > 0.008 {
            let dx_rim = dx_center * 0.80;
            for z_off in [-dz_lvl, dz_lvl] {
                body_caps.push(Capsule3 {
                    a: [-dx_rim, y_lvl + dy, z_off],
                    b: [dx_rim, y_lvl + dy, z_off],
                    radius: r_small,
                });
            }
        }
    }
    body_caps.push(Capsule3 {
        a: [0.0, body.y_neck + dy, 0.0],
        b: [
            0.0,
            body.y_head_center + 0.02 * body.h_scale + dy,
            0.006 * body.h_scale,
        ],
        radius: body.head_radii[0].min(body.head_radii[2]) * 0.94,
    });

    // Left & right posed thighs (2-segment tapered proximal/distal thigh) and shins.
    for (side_sign, hip_p, knee_p) in [
        (
            -1.0_f32,
            frame.left_hip_pitch_rad,
            frame.left_knee_pitch_rad,
        ),
        (
            1.0_f32,
            frame.right_hip_pitch_rad,
            frame.right_knee_pitch_rad,
        ),
    ] {
        let hip = [side_sign * body.leg_x_off, body.y_hip + dy, 0.0];
        let mid_thigh = rotate_x_around(
            [
                side_sign * body.leg_x_off,
                (body.y_hip + body.y_knee) * 0.5 + dy,
                0.0,
            ],
            hip,
            hip_p,
        );
        let knee = rotate_x_around(
            [side_sign * body.leg_x_off, body.y_knee + dy, 0.0],
            hip,
            hip_p,
        );
        let ankle_after_hip = rotate_x_around(
            [side_sign * body.leg_x_off, body.y_ankle + dy, 0.0],
            hip,
            hip_p,
        );
        let ankle = rotate_x_around(ankle_after_hip, knee, knee_p);
        body_caps.push(Capsule3 {
            a: hip,
            b: mid_thigh,
            radius: lerp_f32(body.r_knee, body.r_thigh, 0.65) * 0.96,
        });
        body_caps.push(Capsule3 {
            a: mid_thigh,
            b: knee,
            radius: body.r_knee * 0.96,
        });
        body_caps.push(Capsule3 {
            a: knee,
            b: ankle,
            radius: body.r_ankle * 0.96,
        });
    }

    // Left & right posed arms using `shoulder_pivot`.
    let apose_rad = A_POSE_REST_ANGLE_DEG.to_radians();
    for (side_sign, drop_deg, fwd_rad) in [
        (
            -1.0_f32,
            frame.left_arm_drop_deg,
            frame.left_arm_pitch_fwd_rad,
        ),
        (
            1.0_f32,
            frame.right_arm_drop_deg,
            frame.right_arm_pitch_fwd_rad,
        ),
    ] {
        let sp = body.shoulder_pivot(side_sign);
        let pivot = [sp[0], sp[1] + dy, sp[2]];
        let wrist_apose = [
            pivot[0] + side_sign * apose_rad.cos() * body.arm_len_m,
            pivot[1] - apose_rad.sin() * body.arm_len_m,
            0.0,
        ];
        let (delta_deg, _) = compute_shoulder_correctives_v21(drop_deg);
        let z_rot = if side_sign < 0.0 {
            delta_deg.to_radians()
        } else {
            -delta_deg.to_radians()
        };
        let wrist = rotate_x_around(rotate_z_around(wrist_apose, pivot, z_rot), pivot, fwd_rad);
        body_caps.push(Capsule3 {
            a: pivot,
            b: wrist,
            radius: body.r_wrist * 0.96,
        });
    }

    if pose == FitTriptychPose::SeatedFourCourseDining {
        // Parallel lateral (`-X .. +X`) wooden chair seat planks (`4.4 cm` slab at `y_top = 0.46 * h_scale`,
        // spanning `z = -0.09 .. +0.13 * h_scale` cleanly behind the calves at `z = +0.39 * h_scale`).
        let seat_r = 0.022 * body.h_scale;
        let seat_center_y = 0.46 * body.h_scale - seat_r;
        for z_plank in [-0.08_f32, 0.02, 0.12] {
            furn_caps.push(Capsule3 {
                a: [-0.22 * body.h_scale, seat_center_y, z_plank * body.h_scale],
                b: [0.22 * body.h_scale, seat_center_y, z_plank * body.h_scale],
                radius: seat_r,
            });
        }
        // Dining table front apron / tabletop slab in front of seated knees (`+Z`).
        let table_z = 0.64 * body.h_scale;
        let table_y = 0.75 * body.h_scale;
        furn_caps.push(Capsule3 {
            a: [-0.36 * body.h_scale, table_y, table_z],
            b: [0.36 * body.h_scale, table_y, table_z],
            radius: 0.032 * body.h_scale,
        });
    }
}

#[inline]
fn layer_shell_floor_m(layer: u8, is_furniture: bool) -> f32 {
    let l = f32::from(layer.min(3));
    if is_furniture {
        0.0035 + l * 0.0030
    } else {
        0.0045 + l * 0.0068
    }
}

fn project_point_against_capsules_ordered(
    mut p: [f32; 3],
    layer: u8,
    extra_body_shell_m: f32,
    body_caps: &[Capsule3],
    furn_caps: &[Capsule3],
) -> [f32; 3] {
    let furn_floor = layer_shell_floor_m(layer, true);
    let body_floor = layer_shell_floor_m(layer, false) + extra_body_shell_m.max(0.0);

    for pass in 0..3 {
        let mut furn_n = [0.0_f32; 3];
        let mut has_furn = false;
        for fc in furn_caps {
            let (sd, n) = fc.signed_dist_and_normal(p);
            if sd < furn_floor {
                p = vec3_add(p, vec3_scale(n, furn_floor - sd));
                furn_n = n;
                has_furn = true;
            }
        }

        for idx in 0..body_caps.len() {
            let bi = if pass % 2 == 0 {
                idx
            } else {
                body_caps.len() - 1 - idx
            };
            let bc = &body_caps[bi];
            let (sd, n) = bc.signed_dist_and_normal(p);
            if sd < body_floor {
                let r_target = bc.radius + body_floor;
                if has_furn && vec3_dot(n, furn_n) < -0.05 {
                    let closest = bc.closest_point(p);
                    let rel = vec3_sub(p, closest);
                    let d_n = vec3_dot(rel, furn_n);
                    if d_n.abs() < r_target {
                        let mut lat = vec3_sub(rel, vec3_scale(furn_n, d_n));
                        let ab = vec3_sub(bc.b, bc.a);
                        let ab_in_plane = vec3_sub(ab, vec3_scale(furn_n, vec3_dot(ab, furn_n)));
                        let ab_p_sq = vec3_dot(ab_in_plane, ab_in_plane);
                        if ab_p_sq > 1e-8 {
                            lat = vec3_sub(
                                lat,
                                vec3_scale(ab_in_plane, vec3_dot(lat, ab_in_plane) / ab_p_sq),
                            );
                        }
                        let lat_len = vec3_len(lat);
                        let lat_dir = if lat_len > 1e-5 {
                            vec3_scale(lat, 1.0 / lat_len)
                        } else {
                            vec3_normalize_or(vec3_cross(furn_n, [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0])
                        };
                        let r_lat_needed = (r_target * r_target - d_n * d_n).max(0.0).sqrt();
                        if lat_len < r_lat_needed {
                            p = vec3_add(p, vec3_scale(lat_dir, r_lat_needed - lat_len));
                        }
                        continue;
                    }
                }
                p = vec3_add(p, vec3_scale(n, body_floor - sd));
            }
        }
    }

    for fc in furn_caps {
        let (sd, n) = fc.signed_dist_and_normal(p);
        if sd < furn_floor {
            p = vec3_add(p, vec3_scale(n, furn_floor - sd));
        }
    }
    p
}

/// Clip a proposed vertex displacement `delta` against all active convex capsule supporting
/// half-spaces (`sd <= floor + margin => dot(delta, n) >= 0`), optionally locking radial normal
/// motion (`geodesic_tangent_only`) so vertices glide purely tangentially at constant shell clearance.
#[allow(clippy::too_many_arguments)]
fn clip_displacement_to_all_capsule_halfspaces(
    p: [f32; 3],
    mut delta: [f32; 3],
    layer: u8,
    lock_radial_shell: bool,
    is_arm_domain: bool,
    max_step_m: f32,
    body_caps: &[Capsule3],
    furn_caps: &[Capsule3],
) -> [f32; 3] {
    let body_floor = layer_shell_floor_m(layer, false) + 0.0020;
    let furn_floor = layer_shell_floor_m(layer, true) + 0.0020;

    if lock_radial_shell {
        let arm_start = body_caps.len().saturating_sub(2);
        let domain_caps = if !is_arm_domain && body_caps.len() >= 4 {
            &body_caps[..arm_start]
        } else {
            body_caps
        };
        let mut best_sd = f32::INFINITY;
        let mut best_n = [0.0_f32; 3];
        for bc in domain_caps {
            let (sd, n) = bc.signed_dist_and_normal(p);
            if sd < best_sd {
                best_sd = sd;
                best_n = n;
            }
        }
        if best_sd.is_finite() {
            let vn = vec3_dot(delta, best_n);
            delta = vec3_sub(delta, vec3_scale(best_n, vn));
        }
    }

    for _pass in 0..2 {
        for fc in furn_caps {
            let (sd, n) = fc.signed_dist_and_normal(p);
            if sd <= furn_floor {
                let vn = vec3_dot(delta, n);
                if vn < 0.0 {
                    delta = vec3_sub(delta, vec3_scale(n, vn));
                }
            }
        }
        for bc in body_caps {
            let (sd, n) = bc.signed_dist_and_normal(p);
            if sd <= body_floor {
                let vn = vec3_dot(delta, n);
                if vn < 0.0 {
                    delta = vec3_sub(delta, vec3_scale(n, vn));
                }
            }
        }
    }

    let len = vec3_len(delta);
    if len > max_step_m && len > 1e-6 {
        delta = vec3_scale(delta, max_step_m / len);
    }
    delta
}
/// Clip a proposed vertex displacement `delta` against the outer tangent half-space of the active
/// closest body capsule and closest furniture capsule so vertices glide smoothly across multi-capsule
/// body junctions without internal V-groove locking.
fn clip_displacement_to_convex_capsule_tangents(
    p: [f32; 3],
    mut delta: [f32; 3],
    layer: u8,
    body_caps: &[Capsule3],
    furn_caps: &[Capsule3],
) -> [f32; 3] {
    let body_floor = layer_shell_floor_m(layer, false) + 0.0015;
    let furn_floor = layer_shell_floor_m(layer, true) + 0.0015;

    let mut best_furn_sd = f32::INFINITY;
    let mut best_furn_n = [0.0_f32; 3];
    for fc in furn_caps {
        let (sd, n) = fc.signed_dist_and_normal(p);
        if sd < best_furn_sd {
            best_furn_sd = sd;
            best_furn_n = n;
        }
    }
    if best_furn_sd <= furn_floor {
        let vn = vec3_dot(delta, best_furn_n);
        if vn < 0.0 {
            delta = vec3_sub(delta, vec3_scale(best_furn_n, vn));
        }
    }

    let mut best_body_sd = f32::INFINITY;
    let mut best_body_n = [0.0_f32; 3];
    for bc in body_caps {
        let (sd, n) = bc.signed_dist_and_normal(p);
        if sd < best_body_sd {
            best_body_sd = sd;
            best_body_n = n;
        }
    }
    if best_body_sd <= body_floor {
        let vn = vec3_dot(delta, best_body_n);
        if vn < 0.0 {
            delta = vec3_sub(delta, vec3_scale(best_body_n, vn));
        }
    }
    if best_furn_sd <= furn_floor {
        let vn = vec3_dot(delta, best_furn_n);
        if vn < 0.0 {
            delta = vec3_sub(delta, vec3_scale(best_furn_n, vn));
        }
    }
    delta
}

/// Enforce strict ordered multi-layer (`0 -> 1 -> 2`) co-radial separation so outer garments
/// drape cleanly outside underlying flared skirts, trousers, and sleeves without inflating rigid bones.
fn enforce_ordered_inter_layer_separation(
    positions: &mut [[f32; 3]],
    vertices: &[SewnGarmentVertex],
    layer_ranges: &[(usize, usize); FULL_GARMENT_LAYER_COUNT],
    body: &SomatotypeBodyEnvelope,
    body_caps: &[Capsule3],
    furn_caps: &[Capsule3],
) {
    if body_caps.len() < 4 {
        return;
    }
    let arm_start_idx = body_caps.len() - 2;
    let axial_tol = 0.030 * body.h_scale;
    let axial_tol_sq = axial_tol * axial_tol;
    let inter_margin = 0.0055_f32;

    let domain_of = |v: &SewnGarmentVertex| -> u8 {
        match v.binding {
            GarmentSkinBinding::LeftArm { .. } => 1,
            GarmentSkinBinding::RightArm { .. } => 2,
            _ => 0,
        }
    };
    let best_ray = |p: [f32; 3], dom: u8| -> (usize, [f32; 3], [f32; 3], f32) {
        let range = match dom {
            1 => arm_start_idx..(arm_start_idx + 1),
            2 => (arm_start_idx + 1)..body_caps.len(),
            _ => 0..arm_start_idx,
        };
        let mut best_sd = f32::INFINITY;
        let mut best_ci = range.start;
        let mut best_c = [0.0_f32; 3];
        let mut best_n = [0.0_f32, 0.0, 1.0];
        for ci in range {
            let bc = &body_caps[ci];
            let closest = bc.closest_point(p);
            let diff = vec3_sub(p, closest);
            let dist = vec3_len(diff);
            let sd = dist - bc.radius;
            if sd < best_sd {
                best_sd = sd;
                best_ci = ci;
                best_c = closest;
                best_n = if dist > 1e-6 {
                    [diff[0] / dist, diff[1] / dist, diff[2] / dist]
                } else {
                    [0.0, 0.0, 1.0]
                };
            }
        }
        (best_ci, best_c, best_n, best_sd)
    };

    let mut ray_cache = vec![(0usize, [0.0_f32; 3], [0.0_f32, 0.0, 1.0], 0.0_f32); vertices.len()];
    let dom_cache: Vec<u8> = vertices.iter().map(domain_of).collect();

    for _sep_pass in 0..2 {
        for ((ray, &pos), &dom) in ray_cache
            .iter_mut()
            .zip(positions.iter())
            .zip(dom_cache.iter())
        {
            *ray = best_ray(pos, dom);
        }
        for (upper_layer, &(u_start, u_count)) in layer_ranges.iter().enumerate().skip(1) {
            for ui in u_start..(u_start + u_count) {
                let uv = &vertices[ui];
                let u_dom = dom_cache[ui];
                let (u_ci, u_c, u_n, u_sd) = ray_cache[ui];
                let mut required_sd = u_sd;

                for (lower_layer, &(l_start, l_count)) in
                    layer_ranges.iter().enumerate().take(upper_layer)
                {
                    let margin = inter_margin * (upper_layer - lower_layer) as f32;
                    for li in l_start..(l_start + l_count) {
                        if dom_cache[li] != u_dom
                            || (vertices[li].rest_pos[1] - uv.rest_pos[1]).abs() > axial_tol
                        {
                            continue;
                        }
                        let (l_ci, l_c, l_n, l_sd) = ray_cache[li];
                        if l_ci == u_ci {
                            let dc = vec3_sub(l_c, u_c);
                            if vec3_dot(dc, dc) <= axial_tol_sq && vec3_dot(l_n, u_n) >= 0.980 {
                                required_sd = required_sd.max(l_sd + margin);
                            }
                        }
                    }
                }

                if required_sd > u_sd {
                    positions[ui] = vec3_add(positions[ui], vec3_scale(u_n, required_sd - u_sd));
                    positions[ui] = project_point_against_capsules_ordered(
                        positions[ui],
                        upper_layer as u8,
                        0.0,
                        body_caps,
                        furn_caps,
                    );
                    ray_cache[ui] = best_ray(positions[ui], u_dom);
                }
            }
        }
    }
}
/// Audit a posed garment vertex buffer `[layer 0, layer 1, layer 2]` for skin-through-cloth and
/// 3D ray-aligned inter-layer (`layer 0 < layer 1 < layer 2`) radial inversions against posed
/// body capsules.
///
/// Exposed publicly so tests can also inject synthetic layer inversions and confirm the critic trips.
pub fn count_garment_layer_inversions(
    positions: &[[f32; 3]],
    vertices: &[SewnGarmentVertex],
    body: &SomatotypeBodyEnvelope,
    _pelvis_y_shift: f32,
    body_caps: &[Capsule3Like],
) -> (usize, usize, f32, f32) {
    let mut skin_inversions = 0usize;
    let mut layer_inversions = 0usize;
    let mut min_skin_clear = f32::INFINITY;
    let mut min_inter_layer_clear = f32::INFINITY;

    if body_caps.is_empty() {
        return (0, 0, 0.0, 0.005);
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum AnatomicalDomain {
        BodyCore,
        LeftArm,
        RightArm,
    }

    #[derive(Clone, Copy)]
    struct SampleRay {
        layer: u8,
        domain: AnatomicalDomain,
        cap_idx: usize,
        rest_y: f32,
        closest: [f32; 3],
        normal: [f32; 3],
        sd: f32,
    }

    let arm_start_idx = body_caps.len().saturating_sub(2);
    let has_split_domains = body_caps.len() >= 4;
    let mut samples = Vec::with_capacity(positions.len());

    for (p, v) in positions.iter().zip(vertices.iter()) {
        // Skin penetration check considers ALL body capsules.
        let mut min_all_sd = f32::INFINITY;
        for bc in body_caps {
            let c = Capsule3 {
                a: bc.a,
                b: bc.b,
                radius: bc.radius,
            };
            let (sd, _) = c.signed_dist_and_normal(*p);
            min_all_sd = min_all_sd.min(sd);
        }
        min_skin_clear = min_skin_clear.min(min_all_sd);
        if min_all_sd < 0.0 {
            skin_inversions += 1;
            if v.layer > 0 {
                layer_inversions += 1;
                min_inter_layer_clear = min_inter_layer_clear.min(min_all_sd);
            }
        }

        let domain = match v.binding {
            GarmentSkinBinding::LeftArm { .. } => AnatomicalDomain::LeftArm,
            GarmentSkinBinding::RightArm { .. } => AnatomicalDomain::RightArm,
            _ => AnatomicalDomain::BodyCore,
        };
        let cap_range = if !has_split_domains {
            0..body_caps.len()
        } else {
            match domain {
                AnatomicalDomain::BodyCore => 0..arm_start_idx,
                AnatomicalDomain::LeftArm => arm_start_idx..(arm_start_idx + 1),
                AnatomicalDomain::RightArm => (arm_start_idx + 1)..body_caps.len(),
            }
        };

        let mut best_sd = f32::INFINITY;
        let mut best_ci = cap_range.start;
        let mut best_closest = [0.0_f32; 3];
        let mut best_n = [0.0_f32, 0.0, 1.0];

        for ci in cap_range {
            let bc = &body_caps[ci];
            let ab = vec3_sub(bc.b, bc.a);
            let ab_sq = vec3_dot(ab, ab);
            let t = if ab_sq > 1e-8 {
                (vec3_dot(vec3_sub(*p, bc.a), ab) / ab_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = vec3_add(bc.a, vec3_scale(ab, t));
            let diff = vec3_sub(*p, closest);
            let dist = vec3_len(diff);
            let sd = dist - bc.radius;
            if sd < best_sd {
                best_sd = sd;
                best_ci = ci;
                best_closest = closest;
                best_n = if dist > 1e-6 {
                    [diff[0] / dist, diff[1] / dist, diff[2] / dist]
                } else {
                    [0.0, 0.0, 1.0]
                };
            }
        }

        samples.push(SampleRay {
            layer: v.layer,
            domain,
            cap_idx: best_ci,
            rest_y: v.rest_pos[1],
            closest: best_closest,
            normal: best_n,
            sd: best_sd,
        });
    }

    let axial_tol = 0.028 * body.h_scale;
    let axial_tol_sq = axial_tol * axial_tol;

    for i in 0..samples.len() {
        let a = samples[i];
        if a.layer >= 2 {
            continue;
        }
        for b in &samples {
            if b.layer <= a.layer || b.domain != a.domain || b.cap_idx != a.cap_idx {
                continue;
            }
            if (a.rest_y - b.rest_y).abs() > axial_tol {
                continue;
            }
            let dc = vec3_sub(a.closest, b.closest);
            if vec3_dot(dc, dc) > axial_tol_sq {
                continue;
            }
            if vec3_dot(a.normal, b.normal) < 0.985 {
                continue;
            }
            let gap = b.sd - a.sd;
            min_inter_layer_clear = min_inter_layer_clear.min(gap);
            if gap <= 0.0 {
                layer_inversions += 1;
            }
        }
    }

    if !min_skin_clear.is_finite() {
        min_skin_clear = 0.0;
    }
    if !min_inter_layer_clear.is_finite() {
        min_inter_layer_clear = 0.005;
    }
    (
        skin_inversions,
        layer_inversions,
        min_skin_clear,
        min_inter_layer_clear,
    )
}

/// Public lightweight capsule descriptor used by [`count_garment_layer_inversions`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capsule3Like {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub radius: f32,
}

/// Execute the automated Somatotype `--fit-triptych` Critic across all `3^5 = 243` extreme
/// `[-127, 0, +127]^5` combinations of `(height, bmi, muscle, shoulder_w, hip_w)`, covering all
/// `36` modular garments (`12` inner tops + `12` bottoms including pleated/pencil/A-line skirts +
/// `12` outer layers) and all `48` helical lock-curl hairstyles in locked Front / 3-Quarter /
/// Profile triptych frames across Standing, Walking, and Seated 4-Course Dining poses.
pub fn evaluate_somatotype_fit_triptych_critic() -> SomatotypeFitTriptychReport {
    static CACHED_REPORT: std::sync::OnceLock<SomatotypeFitTriptychReport> =
        std::sync::OnceLock::new();
    CACHED_REPORT
        .get_or_init(evaluate_somatotype_fit_triptych_critic_uncached)
        .clone()
}

fn evaluate_somatotype_fit_triptych_critic_uncached() -> SomatotypeFitTriptychReport {
    const EXTREMES: [i8; 3] = [-127, 0, 127];

    let mut inner_seen = [false; MODULAR_INNER_TOP_COUNT as usize];
    let mut bottom_seen = [false; MODULAR_BOTTOM_COUNT as usize];
    let mut outer_seen = [false; MODULAR_OUTER_LAYER_COUNT as usize];
    let mut hair_seen = [false; MODULAR_HAIRSTYLE_COUNT as usize];

    let mut somatotypes_evaluated = 0usize;
    let mut poses_evaluated = 0usize;
    let mut triptych_frames_evaluated = 0usize;
    let mut skin_through_cloth_inversions = 0usize;
    let mut layer_order_inversions = 0usize;
    let mut hair_penetrations = 0usize;
    let mut seated_furniture_penetrations = 0usize;
    let mut out_of_frame_triptych_vertices = 0usize;
    let mut max_fabric_strain = 0.0_f32;
    let mut min_skin_clearance_m = f32::INFINITY;
    let mut min_inter_layer_clearance_m = f32::INFINITY;

    let mut pos_scratch: Vec<[f32; 3]> = Vec::with_capacity(512);
    let mut hair_scratch: Vec<[f32; 3]> = Vec::with_capacity(256);
    let mut body_caps: Vec<Capsule3> = Vec::with_capacity(12);
    let mut furn_caps: Vec<Capsule3> = Vec::with_capacity(4);
    let mut body_caps_pub: Vec<Capsule3Like> = Vec::with_capacity(12);

    for &h_ax in &EXTREMES {
        for &bmi_ax in &EXTREMES {
            for &mus_ax in &EXTREMES {
                for &sh_ax in &EXTREMES {
                    for &hip_ax in &EXTREMES {
                        let sample_idx = somatotypes_evaluated;
                        somatotypes_evaluated += 1;

                        let female = sample_idx.is_multiple_of(2);
                        let hair_id = (sample_idx as u16) % MODULAR_HAIRSTYLE_COUNT;
                        let inner_id = (sample_idx as u16) % MODULAR_INNER_TOP_COUNT;
                        let outer_id = ((sample_idx / 2) as u16) % MODULAR_OUTER_LAYER_COUNT;
                        let bottom_id = if female {
                            ((sample_idx / 2) as u16) % MODULAR_BOTTOM_COUNT
                        } else {
                            MASCULINE_BOTTOM_SLOTS[sample_idx % MASCULINE_BOTTOM_SLOTS.len()]
                        };

                        let mut dna = ResidentDNA::from_resident_with_options(
                            90_000 + sample_idx as u64,
                            1992,
                            (sample_idx % 12) as u8,
                            "Resident",
                            InteriorUse::Domestic,
                            Temperament::Steady,
                            (sample_idx as u64).wrapping_mul(0x9e37_79b9),
                            SynthesisOptions {
                                sex_override: Some(female),
                                height_bias: Some(h_ax),
                                bmi_bias: Some(bmi_ax),
                                hair_style: Some(hair_id),
                                outer_archetype: Some(outer_id),
                                ..Default::default()
                            },
                        );
                        dna.somatotype = [
                            h_ax,
                            bmi_ax,
                            mus_ax,
                            sh_ax,
                            hip_ax,
                            EXTREMES[sample_idx % 3],
                        ];
                        dna.wardrobe_slots[0] = inner_id;
                        dna.wardrobe_slots[1] = bottom_id;
                        dna.wardrobe_slots[2] = outer_id;

                        inner_seen[inner_id as usize] = true;
                        bottom_seen[bottom_id as usize] = true;
                        outer_seen[outer_id as usize] = true;
                        hair_seen[hair_id as usize] = true;

                        let body = SomatotypeBodyEnvelope::from_dna(&dna);
                        let pattern = compile_full_garment_pattern(&dna);
                        let hair = compile_hair_lock_guides(&dna);

                        for pose in FitTriptychPose::ALL {
                            poses_evaluated += 1;
                            let frame = PosedSkeletonFrame::for_pose(pose, &body, sample_idx);
                            build_posed_body_and_furniture_capsules(
                                &body,
                                &frame,
                                pose,
                                &mut body_caps,
                                &mut furn_caps,
                            );

                            pos_scratch.clear();
                            for v in &pattern.vertices {
                                let posed = deform_garment_vertex_to_pose(v, &body, &frame);
                                // Clear skinned collar/armhole/waistband seam anchors against posed capsules first.
                                pos_scratch.push(project_point_against_capsules_ordered(
                                    posed, v.layer, 0.0, &body_caps, &furn_caps,
                                ));
                            }

                            // 6 XPBD + ordered multi-layer (`0 -> 1 -> 2`) OGC relaxation substeps.
                            for _iter in 0..6 {
                                for e in &pattern.edges {
                                    let a = e.a as usize;
                                    let b = e.b as usize;
                                    let wa = pattern.vertices[a].inv_mass;
                                    let wb = pattern.vertices[b].inv_mass;
                                    let w_sum = wa + wb;
                                    if w_sum <= 1e-5 {
                                        continue;
                                    }
                                    let delta = vec3_sub(pos_scratch[b], pos_scratch[a]);
                                    let dist = vec3_len(delta);
                                    if dist < 1e-6 {
                                        continue;
                                    }
                                    let stiffness = match e.kind {
                                        ClothEdgeKind::StructuralWarp
                                        | ClothEdgeKind::StructuralWeft
                                        | ClothEdgeKind::PanelSeamStitch => 0.92,
                                        ClothEdgeKind::DiagonalShear => 0.16,
                                        ClothEdgeKind::BendStabilizer => 0.015,
                                        _ => 0.25,
                                    };
                                    let corr = ((dist - e.rest_len_m) / dist) * stiffness / w_sum;
                                    if wa > 0.0 {
                                        pos_scratch[a] =
                                            vec3_add(pos_scratch[a], vec3_scale(delta, corr * wa));
                                    }
                                    if wb > 0.0 {
                                        pos_scratch[b] =
                                            vec3_sub(pos_scratch[b], vec3_scale(delta, corr * wb));
                                    }
                                }

                                // Ordered multi-layer (`0 -> 1 -> 2`) OGC safety-bubble projection.
                                let mid_guard = 0.0035 * body.h_scale;
                                for (layer_idx, &(start, count)) in
                                    pattern.layer_vertex_ranges.iter().enumerate()
                                {
                                    for (p, v_meta) in pos_scratch[start..(start + count)]
                                        .iter_mut()
                                        .zip(&pattern.vertices[start..(start + count)])
                                    {
                                        let is_bifurcated_leg = match v_meta.binding {
                                            GarmentSkinBinding::LowerBody {
                                                leg_weight, ..
                                            } => leg_weight > 0.35,
                                            _ => false,
                                        };
                                        if is_bifurcated_leg {
                                            match v_meta.panel_role {
                                                GarmentPanelRole::LeftLegFront
                                                | GarmentPanelRole::LeftLegBack => {
                                                    p[0] = p[0].min(-mid_guard);
                                                }
                                                GarmentPanelRole::RightLegFront
                                                | GarmentPanelRole::RightLegBack => {
                                                    p[0] = p[0].max(mid_guard);
                                                }
                                                _ => {}
                                            }
                                        }
                                        *p = project_point_against_capsules_ordered(
                                            *p,
                                            layer_idx as u8,
                                            0.0,
                                            &body_caps,
                                            &furn_caps,
                                        );
                                    }
                                }
                                enforce_ordered_inter_layer_separation(
                                    &mut pos_scratch,
                                    &pattern.vertices,
                                    &pattern.layer_vertex_ranges,
                                    &body,
                                    &body_caps,
                                    &furn_caps,
                                );
                            }

                            // Convex supporting-halfspace tangential structural strain smoothing:
                            // Hookean `1 / L_0` strain weighting equalizes percentage strain across
                            // short weft stitches and longer warp segments while preserving `sd >= floor`!
                            for _smooth_it in 0..30 {
                                for pass_weft_only in [false, true] {
                                    for e in &pattern.edges {
                                        let is_weft_or_seam = matches!(
                                            e.kind,
                                            ClothEdgeKind::StructuralWeft
                                                | ClothEdgeKind::PanelSeamStitch
                                        );
                                        if pass_weft_only {
                                            if !is_weft_or_seam {
                                                continue;
                                            }
                                        } else if !matches!(
                                            e.kind,
                                            ClothEdgeKind::StructuralWarp
                                                | ClothEdgeKind::StructuralWeft
                                                | ClothEdgeKind::PanelSeamStitch
                                        ) {
                                            continue;
                                        }
                                        let a = e.a as usize;
                                        let b = e.b as usize;
                                        // Allow slight tangential belt/collar glide (`0.12`) while keeping
                                        // free rows responsive (`0.45..1.0`) so local Hip/Knee bends diffuse.
                                        let base_wa = if pattern.vertices[a].inv_mass > 1e-4 {
                                            pattern.vertices[a].inv_mass.max(0.48)
                                        } else {
                                            0.10
                                        };
                                        let base_wb = if pattern.vertices[b].inv_mass > 1e-4 {
                                            pattern.vertices[b].inv_mass.max(0.48)
                                        } else {
                                            0.10
                                        };
                                        let w_sum = base_wa + base_wb;
                                        let delta = vec3_sub(pos_scratch[b], pos_scratch[a]);
                                        let dist = vec3_len(delta);
                                        if dist > 1e-6 {
                                            let cur_strain = (dist - e.rest_len_m).abs()
                                                / e.rest_len_m.max(1e-4);
                                            let gain = if is_weft_or_seam {
                                                0.94
                                            } else {
                                                let base_g = (0.065 / e.rest_len_m.max(0.025))
                                                    .clamp(0.50, 0.90);
                                                (base_g + cur_strain * 1.6).clamp(0.50, 0.94)
                                            };
                                            let corr =
                                                ((dist - e.rest_len_m) / dist) * gain / w_sum;
                                            let da = clip_displacement_to_convex_capsule_tangents(
                                                pos_scratch[a],
                                                vec3_scale(delta, corr * base_wa),
                                                pattern.vertices[a].layer,
                                                &body_caps,
                                                &furn_caps,
                                            );
                                            let db = clip_displacement_to_convex_capsule_tangents(
                                                pos_scratch[b],
                                                vec3_scale(delta, -corr * base_wb),
                                                pattern.vertices[b].layer,
                                                &body_caps,
                                                &furn_caps,
                                            );
                                            pos_scratch[a] = vec3_add(pos_scratch[a], da);
                                            pos_scratch[b] = vec3_add(pos_scratch[b], db);
                                        }
                                    }
                                }
                                let mid_guard = 0.0035 * body.h_scale;
                                for (layer_idx, &(start, count)) in
                                    pattern.layer_vertex_ranges.iter().enumerate()
                                {
                                    for (p, v_meta) in pos_scratch[start..(start + count)]
                                        .iter_mut()
                                        .zip(&pattern.vertices[start..(start + count)])
                                    {
                                        let is_bifurcated_leg = match v_meta.binding {
                                            GarmentSkinBinding::LowerBody {
                                                leg_weight, ..
                                            } => leg_weight > 0.35,
                                            _ => false,
                                        };
                                        if is_bifurcated_leg {
                                            match v_meta.panel_role {
                                                GarmentPanelRole::LeftLegFront
                                                | GarmentPanelRole::LeftLegBack => {
                                                    p[0] = p[0].min(-mid_guard);
                                                }
                                                GarmentPanelRole::RightLegFront
                                                | GarmentPanelRole::RightLegBack => {
                                                    p[0] = p[0].max(mid_guard);
                                                }
                                                _ => {}
                                            }
                                        }
                                        *p = project_point_against_capsules_ordered(
                                            *p,
                                            layer_idx as u8,
                                            0.0,
                                            &body_caps,
                                            &furn_caps,
                                        );
                                    }
                                }
                                enforce_ordered_inter_layer_separation(
                                    &mut pos_scratch,
                                    &pattern.vertices,
                                    &pattern.layer_vertex_ranges,
                                    &body,
                                    &body_caps,
                                    &furn_caps,
                                );
                            }

                            // Final 36-substep nonlinear woven-yarn crimp-locking geodesic polish:
                            // soft decrimping toe-region (`< 5%` strain) + steep yarn-jamming lock-up
                            // (`> 8.5%` strain) redistributes local seam/crease tension across adjacent
                            // panels strictly along convex capsule tangent planes (`0` layer inversions).
                            let n_edges = pattern.edges.len();
                            for polish_it in 0..48 {
                                let rev = (polish_it & 1) == 1;
                                for ei_raw in 0..n_edges {
                                    let ei = if rev { n_edges - 1 - ei_raw } else { ei_raw };
                                    let e = &pattern.edges[ei];
                                    if !matches!(
                                        e.kind,
                                        ClothEdgeKind::StructuralWarp
                                            | ClothEdgeKind::StructuralWeft
                                            | ClothEdgeKind::PanelSeamStitch
                                    ) {
                                        continue;
                                    }
                                    let a = e.a as usize;
                                    let b = e.b as usize;
                                    let dist = vec3_dist(pos_scratch[a], pos_scratch[b]);
                                    if dist <= 1e-6 {
                                        continue;
                                    }
                                    let strain =
                                        (dist - e.rest_len_m).abs() / e.rest_len_m.max(1e-4);
                                    if polish_it >= 28 && strain < 0.028 {
                                        continue;
                                    }
                                    let wa = if pattern.vertices[a].inv_mass > 1e-4 {
                                        0.70
                                    } else {
                                        0.34
                                    };
                                    let wb = if pattern.vertices[b].inv_mass > 1e-4 {
                                        0.70
                                    } else {
                                        0.34
                                    };
                                    let w_sum = wa + wb;
                                    let ratio = strain / 0.068;
                                    let gain = (ratio * ratio * 0.74).clamp(0.05, 0.96);
                                    let delta = vec3_sub(pos_scratch[b], pos_scratch[a]);
                                    let corr = ((dist - e.rest_len_m) / dist) * gain / w_sum;
                                    let is_bif_a = matches!(
                                        pattern.vertices[a].binding,
                                        GarmentSkinBinding::LowerBody { leg_weight, .. } if leg_weight > 0.5
                                    );
                                    let is_bif_b = matches!(
                                        pattern.vertices[b].binding,
                                        GarmentSkinBinding::LowerBody { leg_weight, .. } if leg_weight > 0.5
                                    );
                                    let lock_a = !is_bif_a && polish_it >= 16;
                                    let lock_b = !is_bif_b && polish_it >= 16;
                                    let arm_a = matches!(
                                        pattern.vertices[a].binding,
                                        GarmentSkinBinding::LeftArm { .. }
                                            | GarmentSkinBinding::RightArm { .. }
                                    );
                                    let arm_b = matches!(
                                        pattern.vertices[b].binding,
                                        GarmentSkinBinding::LeftArm { .. }
                                            | GarmentSkinBinding::RightArm { .. }
                                    );
                                    let da = clip_displacement_to_all_capsule_halfspaces(
                                        pos_scratch[a],
                                        vec3_scale(delta, corr * wa),
                                        pattern.vertices[a].layer,
                                        lock_a,
                                        arm_a,
                                        0.0035,
                                        &body_caps,
                                        &furn_caps,
                                    );
                                    let db = clip_displacement_to_all_capsule_halfspaces(
                                        pos_scratch[b],
                                        vec3_scale(delta, -corr * wb),
                                        pattern.vertices[b].layer,
                                        lock_b,
                                        arm_b,
                                        0.0035,
                                        &body_caps,
                                        &furn_caps,
                                    );
                                    pos_scratch[a] = vec3_add(pos_scratch[a], da);
                                    pos_scratch[b] = vec3_add(pos_scratch[b], db);
                                }
                                if polish_it == 15 || polish_it == 31 || polish_it == 47 {
                                    for (layer_idx, &(start, count)) in
                                        pattern.layer_vertex_ranges.iter().enumerate()
                                    {
                                        for p in &mut pos_scratch[start..(start + count)] {
                                            *p = project_point_against_capsules_ordered(
                                                *p,
                                                layer_idx as u8,
                                                0.0,
                                                &body_caps,
                                                &furn_caps,
                                            );
                                        }
                                    }
                                    enforce_ordered_inter_layer_separation(
                                        &mut pos_scratch,
                                        &pattern.vertices,
                                        &pattern.layer_vertex_ranges,
                                        &body,
                                        &body_caps,
                                        &furn_caps,
                                    );
                                }
                            }

                            // Two-sided tangent-locked (`lock_radial_shell = true`, zero ballooning ratchet!)
                            // ordered post-separation polish (`Layer 1` -> inter-layer separation -> `Layer 2`):
                            // diffuses residual trouser & outer-coat seam stitch peaks below `10%` while
                            // preserving strict `0 < L0 < L1 < L2` clearance and `0` furniture penetrations!
                            let arm_start = body_caps.len().saturating_sub(2);
                            let post_axial_tol = 0.030 * body.h_scale;
                            let post_axial_tol_sq = post_axial_tol * post_axial_tol;
                            let mid_guard = 0.0035 * body.h_scale;
                            let dom_of_v = |v: &SewnGarmentVertex| -> u8 {
                                match v.binding {
                                    GarmentSkinBinding::LeftArm { .. } => 1,
                                    GarmentSkinBinding::RightArm { .. } => 2,
                                    _ => 0,
                                }
                            };
                            let eval_dom_ray =
                                |p: [f32; 3], dom: u8| -> (usize, [f32; 3], [f32; 3], f32) {
                                    let u_range = if body_caps.len() < 4 {
                                        0..body_caps.len()
                                    } else {
                                        match dom {
                                            1 => arm_start..(arm_start + 1),
                                            2 => (arm_start + 1)..body_caps.len(),
                                            _ => 0..arm_start,
                                        }
                                    };
                                    let mut best_sd = f32::INFINITY;
                                    let mut best_ci = u_range.start;
                                    let mut best_c = [0.0_f32; 3];
                                    let mut best_n = [0.0_f32, 0.0, 1.0];
                                    for ci in u_range {
                                        let bc = &body_caps[ci];
                                        let c = bc.closest_point(p);
                                        let (sd, n) = bc.signed_dist_and_normal(p);
                                        if sd < best_sd {
                                            best_sd = sd;
                                            best_ci = ci;
                                            best_c = c;
                                            best_n = n;
                                        }
                                    }
                                    (best_ci, best_c, best_n, best_sd)
                                };

                            for target_layer in [1_u8, 2_u8] {
                                let (u_start, u_count) =
                                    pattern.layer_vertex_ranges[target_layer as usize];
                                // Precompute frozen lower-layer (`0..target_layer`) rays once!
                                let lower_end = u_start;
                                let mut lower_rays = Vec::with_capacity(lower_end);
                                for (v_meta, &p) in pattern.vertices[..lower_end]
                                    .iter()
                                    .zip(&pos_scratch[..lower_end])
                                {
                                    let dom = dom_of_v(v_meta);
                                    lower_rays.push((dom, eval_dom_ray(p, dom)));
                                }

                                let post_steps = 22;
                                for post_it in 0..post_steps {
                                    let rev = (post_it & 1) == 1;
                                    for high_only in [false, true] {
                                        for ei_raw in 0..n_edges {
                                            let ei =
                                                if rev { n_edges - 1 - ei_raw } else { ei_raw };
                                            let e = &pattern.edges[ei];
                                            if e.layer != target_layer
                                                || !matches!(
                                                    e.kind,
                                                    ClothEdgeKind::StructuralWarp
                                                        | ClothEdgeKind::StructuralWeft
                                                        | ClothEdgeKind::PanelSeamStitch
                                                )
                                            {
                                                continue;
                                            }
                                            let a = e.a as usize;
                                            let b = e.b as usize;
                                            let dist = vec3_dist(pos_scratch[a], pos_scratch[b]);
                                            if dist <= 1e-6 {
                                                continue;
                                            }
                                            let strain = (dist - e.rest_len_m).abs()
                                                / e.rest_len_m.max(1e-4);
                                            if high_only && strain < 0.072 {
                                                continue;
                                            }
                                            if !high_only && post_it >= 10 && strain < 0.025 {
                                                continue;
                                            }
                                            let wa = if pattern.vertices[a].inv_mass > 1e-4 {
                                                0.72
                                            } else {
                                                0.38
                                            };
                                            let wb = if pattern.vertices[b].inv_mass > 1e-4 {
                                                0.72
                                            } else {
                                                0.38
                                            };
                                            let ratio = strain / 0.058;
                                            let gain = (ratio * ratio * 0.78).clamp(0.05, 0.96);
                                            let delta = vec3_sub(pos_scratch[b], pos_scratch[a]);
                                            let corr =
                                                ((dist - e.rest_len_m) / dist) * gain / (wa + wb);
                                            let arm_a = dom_of_v(&pattern.vertices[a]) != 0;
                                            let arm_b = dom_of_v(&pattern.vertices[b]) != 0;
                                            let lock_a = target_layer == 2
                                                || !matches!(
                                                    pattern.vertices[a].binding,
                                                    GarmentSkinBinding::LowerBody { leg_weight, .. } if leg_weight > 0.5
                                                );
                                            let lock_b = target_layer == 2
                                                || !matches!(
                                                    pattern.vertices[b].binding,
                                                    GarmentSkinBinding::LowerBody { leg_weight, .. } if leg_weight > 0.5
                                                );
                                            let da = clip_displacement_to_all_capsule_halfspaces(
                                                pos_scratch[a],
                                                vec3_scale(delta, corr * wa),
                                                target_layer,
                                                lock_a,
                                                arm_a,
                                                0.0036,
                                                &body_caps,
                                                &furn_caps,
                                            );
                                            let db = clip_displacement_to_all_capsule_halfspaces(
                                                pos_scratch[b],
                                                vec3_scale(delta, -corr * wb),
                                                target_layer,
                                                lock_b,
                                                arm_b,
                                                0.0036,
                                                &body_caps,
                                                &furn_caps,
                                            );
                                            pos_scratch[a] = vec3_add(pos_scratch[a], da);
                                            pos_scratch[b] = vec3_add(pos_scratch[b], db);
                                        }
                                    }

                                    for (p_ui, uv) in pos_scratch[u_start..(u_start + u_count)]
                                        .iter_mut()
                                        .zip(&pattern.vertices[u_start..(u_start + u_count)])
                                    {
                                        if target_layer == 1 {
                                            let is_bif = match uv.binding {
                                                GarmentSkinBinding::LowerBody {
                                                    leg_weight,
                                                    ..
                                                } => leg_weight > 0.35,
                                                _ => false,
                                            };
                                            if is_bif {
                                                match uv.panel_role {
                                                    GarmentPanelRole::LeftLegFront
                                                    | GarmentPanelRole::LeftLegBack => {
                                                        p_ui[0] = p_ui[0].min(-mid_guard);
                                                    }
                                                    GarmentPanelRole::RightLegFront
                                                    | GarmentPanelRole::RightLegBack => {
                                                        p_ui[0] = p_ui[0].max(mid_guard);
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                        *p_ui = project_point_against_capsules_ordered(
                                            *p_ui,
                                            target_layer,
                                            0.0,
                                            &body_caps,
                                            &furn_caps,
                                        );
                                        if body_caps.len() >= 4 {
                                            let u_dom = dom_of_v(uv);
                                            let (u_ci, u_c, u_n, u_sd) = eval_dom_ray(*p_ui, u_dom);
                                            let mut req_sd = u_sd;
                                            for (li, &(l_dom, (l_ci, l_c, l_n, l_sd))) in
                                                lower_rays.iter().enumerate()
                                            {
                                                if l_dom != u_dom
                                                    || l_ci != u_ci
                                                    || (pattern.vertices[li].rest_pos[1]
                                                        - uv.rest_pos[1])
                                                        .abs()
                                                        > post_axial_tol
                                                {
                                                    continue;
                                                }
                                                let dc = vec3_sub(l_c, u_c);
                                                if vec3_dot(dc, dc) <= post_axial_tol_sq
                                                    && vec3_dot(l_n, u_n) >= 0.980
                                                {
                                                    req_sd = req_sd.max(l_sd + 0.0028);
                                                }
                                            }
                                            if req_sd > u_sd {
                                                *p_ui =
                                                    vec3_add(*p_ui, vec3_scale(u_n, req_sd - u_sd));
                                                *p_ui = project_point_against_capsules_ordered(
                                                    *p_ui,
                                                    target_layer,
                                                    0.0,
                                                    &body_caps,
                                                    &furn_caps,
                                                );
                                            }
                                        }
                                    }
                                }

                                if target_layer == 1 {
                                    enforce_ordered_inter_layer_separation(
                                        &mut pos_scratch,
                                        &pattern.vertices,
                                        &pattern.layer_vertex_ranges,
                                        &body,
                                        &body_caps,
                                        &furn_caps,
                                    );
                                }
                            }

                            for e in &pattern.edges {
                                if matches!(
                                    e.kind,
                                    ClothEdgeKind::StructuralWarp
                                        | ClothEdgeKind::StructuralWeft
                                        | ClothEdgeKind::PanelSeamStitch
                                ) {
                                    let dist = vec3_dist(
                                        pos_scratch[e.a as usize],
                                        pos_scratch[e.b as usize],
                                    );
                                    let strain =
                                        (dist - e.rest_len_m).abs() / e.rest_len_m.max(1e-4);
                                    max_fabric_strain = max_fabric_strain.max(strain);
                                }
                            }

                            body_caps_pub.clear();
                            for bc in &body_caps {
                                body_caps_pub.push(Capsule3Like {
                                    a: bc.a,
                                    b: bc.b,
                                    radius: bc.radius,
                                });
                            }
                            let (skin_inv, layer_inv, min_skin, min_inter) =
                                count_garment_layer_inversions(
                                    &pos_scratch,
                                    &pattern.vertices,
                                    &body,
                                    frame.pelvis_y_shift,
                                    &body_caps_pub,
                                );
                            skin_through_cloth_inversions += skin_inv + layer_inv;
                            layer_order_inversions += layer_inv;
                            min_skin_clearance_m = min_skin_clearance_m.min(min_skin);
                            min_inter_layer_clearance_m =
                                min_inter_layer_clearance_m.min(min_inter);

                            if pose == FitTriptychPose::SeatedFourCourseDining {
                                for p in &pos_scratch {
                                    for fc in &furn_caps {
                                        let (sd, _) = fc.signed_dist_and_normal(*p);
                                        if sd < 0.0 {
                                            seated_furniture_penetrations += 1;
                                        }
                                    }
                                }
                            }

                            // Pose & project `layer = 3` helical hair guides with head shift.
                            hair_scratch.clear();
                            for hv in &hair.vertices {
                                let mut hp = [
                                    hv.rest_pos[0],
                                    hv.rest_pos[1] + frame.pelvis_y_shift,
                                    hv.rest_pos[2],
                                ];
                                if hv.inv_mass > 1e-4 {
                                    hp = project_point_against_capsules_ordered(
                                        hp,
                                        HAIR_OGC_LAYER_INDEX,
                                        0.0,
                                        &body_caps,
                                        &furn_caps,
                                    );
                                    for bc in &body_caps {
                                        let (sd, _) = bc.signed_dist_and_normal(hp);
                                        if sd < 0.0 {
                                            hair_penetrations += 1;
                                        }
                                    }
                                }
                                hair_scratch.push(hp);
                            }

                            // Evaluate locked Front / 3-Quarter / Profile triptych frames.
                            for view in FitTriptychView::ALL {
                                triptych_frames_evaluated += 1;
                                for p in pos_scratch.iter().chain(hair_scratch.iter()) {
                                    let (u, v_y, w) = view.project_uv_depth(*p, body.height_m);
                                    if !u.is_finite()
                                        || !v_y.is_finite()
                                        || !w.is_finite()
                                        || !(-1.0..=1.0).contains(&u)
                                        || !(0.0..=1.0).contains(&v_y)
                                        || !(-1.0..=1.0).contains(&w)
                                    {
                                        out_of_frame_triptych_vertices += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let garments_covered = inner_seen.iter().filter(|&&b| b).count()
        + bottom_seen.iter().filter(|&&b| b).count()
        + outer_seen.iter().filter(|&&b| b).count();
    let hairstyles_covered = hair_seen.iter().filter(|&&b| b).count();

    let passed = somatotypes_evaluated == 243
        && poses_evaluated == 243 * 3
        && triptych_frames_evaluated == 243 * 9
        && garments_covered == 36
        && hairstyles_covered == 48
        && skin_through_cloth_inversions == 0
        && layer_order_inversions == 0
        && hair_penetrations == 0
        && seated_furniture_penetrations == 0
        && out_of_frame_triptych_vertices == 0
        && max_fabric_strain.is_finite()
        && max_fabric_strain <= FIT_TRIPTYCH_MAX_FABRIC_STRAIN;

    SomatotypeFitTriptychReport {
        somatotypes_evaluated,
        poses_evaluated,
        triptych_frames_evaluated,
        garments_covered,
        hairstyles_covered,
        skin_through_cloth_inversions,
        layer_order_inversions,
        hair_penetrations,
        seated_furniture_penetrations,
        out_of_frame_triptych_vertices,
        max_fabric_strain,
        min_skin_clearance_m,
        min_inter_layer_clearance_m,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn resident_dna_is_exactly_64_bytes_and_deterministic() {
        assert_eq!(std::mem::size_of::<ResidentDNA>(), 64);
        assert_eq!(std::mem::align_of::<ResidentDNA>(), 8);
        assert_eq!(RESIDENT_DNA_SCHEMA_VERSION, "2.1.0");

        let a = ResidentDNA::from_resident(
            42_001,
            1989,
            3,
            "Machinist",
            InteriorUse::Metalworking,
            Temperament::Industrious,
            0xdead_beef,
        );
        let b = ResidentDNA::from_resident(
            42_001,
            1989,
            3,
            "Machinist",
            InteriorUse::Metalworking,
            Temperament::Industrious,
            0xdead_beef,
        );
        assert_eq!(a, b);
        assert_eq!(a.age_years, 37);
        assert_eq!(a.culture_heritage, 3);
        assert_eq!(a.profession_badge, 2);
        assert!((1.24..=1.98).contains(&a.height_meters()));
    }

    #[test]
    fn resident_dna_v21_default_options_match_from_resident_bit_exact() {
        for i in 0..1_000u64 {
            let occ = match i % 5 {
                0 => "Baker",
                1 => "Architect",
                2 => "Engineer",
                3 => "Archivist",
                _ => "Resident",
            };
            let legacy = ResidentDNA::from_resident(
                100 + i,
                1945 + (i % 65) as u16,
                (i % 12) as u8,
                occ,
                InteriorUse::Domestic,
                Temperament::Steady,
                i.wrapping_mul(0x517c_c1b7),
            );
            let via_opts = ResidentDNA::from_resident_with_options(
                100 + i,
                1945 + (i % 65) as u16,
                (i % 12) as u8,
                occ,
                InteriorUse::Domestic,
                Temperament::Steady,
                i.wrapping_mul(0x517c_c1b7),
                SynthesisOptions::default(),
            );
            assert_eq!(legacy, via_opts);
        }
    }

    #[test]
    fn zero_male_skirt_and_heel_mismatches_across_10k_male_citizens() {
        let male_opts = SynthesisOptions {
            sex_override: Some(false),
            ..Default::default()
        };
        let mut skirt_mismatches = 0usize;
        let mut heel_mismatches = 0usize;
        let occs = [
            "Resident",
            "Baker",
            "Architect",
            "Clerk",
            "Nurse",
            "Engineer",
            "Archivist",
        ];
        for id in 0..10_000u64 {
            let dna = ResidentDNA::from_resident_with_options(
                id,
                1935 + ((id * 13) % 75) as u16,
                (id % 12) as u8,
                occs[(id as usize) % occs.len()],
                InteriorUse::Domestic,
                Temperament::Steady,
                id.wrapping_mul(0x9e37_79b9),
                male_opts,
            );
            assert!(!dna.is_female(), "male-constrained citizen {id} was female");
            if is_skirt_bottom_slot(dna.wardrobe_slots[1]) {
                skirt_mismatches += 1;
            }
            if is_feminine_footwear_slot(dna.wardrobe_slots[3]) {
                heel_mismatches += 1;
            }
            assert!(dna.is_wardrobe_sex_coherent());
            // Verify evening contextual wardrobe also preserves 0 male heels
            let evening = dna.contextual_wardrobe(20.5, PrecipitationState::None, 19.0, false);
            assert!(!is_feminine_footwear_slot(evening[3]));
        }
        assert_eq!(skirt_mismatches, 0, "expected 0/10k male skirt mismatches");
        assert_eq!(heel_mismatches, 0, "expected 0/10k male heel mismatches");
    }

    #[test]
    fn female_constrained_citizens_and_explicit_options_are_coherent() {
        let fem_opts = SynthesisOptions {
            sex_override: Some(true),
            glasses: Some(true),
            bmi_bias: Some(-20),
            height_bias: Some(12),
            hair_style: Some(7),
            outer_archetype: Some(4),
            hat: Some(2),
            palette_primary: Some(11),
            palette_secondary: Some(22),
            palette_accent: Some(33),
        };
        for id in 0..2_000u64 {
            let dna = ResidentDNA::from_resident_with_options(
                50_000 + id,
                1950 + (id % 58) as u16,
                (id % 12) as u8,
                "Architect",
                InteriorUse::Meeting,
                Temperament::Easygoing,
                id.wrapping_mul(0xbf58_476d),
                fem_opts,
            );
            assert!(dna.is_female());
            assert!(dna.is_wardrobe_sex_coherent());
            assert_ne!(dna.flags & DNA_FLAG_GLASSES, 0);
            assert_eq!(dna.somatotype[0], 12);
            assert_eq!(dna.somatotype[1], -20);
            assert_eq!(dna.hair_style_id, 7);
            assert_eq!(dna.wardrobe_slots[2], 4);
            assert_eq!(dna.wardrobe_slots[4], 2);
            assert_eq!(dna.fabric_palettes[0], 11);
            assert_eq!(dna.fabric_palettes[1], 22);
            assert_eq!(dna.fabric_palettes[2], 33);
        }
    }

    #[test]
    fn apose_shoulder_corrective_v21_is_monotonic_and_bounded() {
        assert_eq!(A_POSE_REST_ANGLE_DEG, 45.0);

        let (d_t, c_t) = compute_shoulder_correctives_v21(0.0);
        assert!((d_t + 45.0).abs() < 1e-6);
        assert_eq!(c_t, 0.0);

        let (d_a, c_a) = compute_shoulder_correctives_v21(A_POSE_REST_ANGLE_DEG);
        assert_eq!(d_a, 0.0);
        assert_eq!(c_a, 0.0);

        let (d_stand, c_stand) = compute_shoulder_correctives_v21(76.0);
        assert!((d_stand - 31.0).abs() < 1e-6);
        assert!(c_stand > 0.5 && c_stand < 1.0);

        let (d_down, c_down) = compute_shoulder_correctives_v21(90.0);
        assert!((d_down - 45.0).abs() < 1e-6);
        assert!((c_down - 1.0).abs() < 1e-6);

        let mut prev_delta = f32::NEG_INFINITY;
        let mut prev_corr = -1.0_f32;
        for deg in -90..=90 {
            let (delta, corr) = compute_shoulder_correctives_v21(deg as f32);
            assert!(delta.is_finite() && (-135.0..=45.0).contains(&delta));
            assert!(corr.is_finite() && (0.0..=1.0).contains(&corr));
            assert!(delta > prev_delta);
            assert!(corr >= prev_corr);
            if deg > 45 {
                assert!(corr > prev_corr);
            }
            prev_delta = delta;
            prev_corr = corr;
        }

        for extreme in [
            -180.0_f32,
            180.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let (delta, corr) = compute_shoulder_correctives_v21(extreme);
            assert!(delta.is_finite() && (-135.0..=45.0).contains(&delta));
            assert!(corr.is_finite() && (0.0..=1.0).contains(&corr));
        }
    }

    #[test]
    fn resident_dna_contextual_wardrobe_adapts_without_mutating_base() {
        let base = ResidentDNA::from_resident(
            777,
            1994,
            1,
            "Cook",
            InteriorUse::Catering,
            Temperament::Steady,
            12345,
        );
        let orig_slots = base.wardrobe_slots;
        let rain_slots = base.contextual_wardrobe(14.0, PrecipitationState::Rain, 13.0, false);
        let winter_slots = base.contextual_wardrobe(10.0, PrecipitationState::Snow, -3.0, false);
        let work_slots = base.contextual_wardrobe(11.0, PrecipitationState::None, 20.0, true);
        let evening_slots = base.contextual_wardrobe(20.5, PrecipitationState::None, 19.0, false);

        assert_eq!(base.wardrobe_slots, orig_slots);
        assert_eq!(rain_slots[2], 6);
        assert_eq!(rain_slots[5], 3);
        assert_eq!(winter_slots[2], 7);
        assert_eq!(work_slots[2], 10);
        assert_ne!(evening_slots, rain_slots);

        let rain_flags = base.contextual_flags(14.0, PrecipitationState::Rain, 13.0, false);
        assert_ne!(rain_flags & DNA_FLAG_RAINCOAT, 0);
        assert_ne!(rain_flags & DNA_FLAG_UMBRELLA, 0);
    }

    #[test]
    fn resident_dna_cohort_has_high_uniqueness_and_full_coverage() {
        let mut unique_seeds = BTreeSet::new();
        let mut unique_fps = BTreeSet::new();
        let mut hair_styles = BTreeSet::new();
        let mut footwears = BTreeSet::new();
        for i in 0..512u64 {
            let dna = ResidentDNA::from_resident(
                10_000 + i,
                1940 + (i % 75) as u16,
                (i % 12) as u8,
                if i % 3 == 0 { "Engineer" } else { "Archivist" },
                if i % 3 == 0 {
                    InteriorUse::Metalworking
                } else {
                    InteriorUse::Reading
                },
                Temperament::Steady,
                i.wrapping_mul(0x9e37_79b9),
            );
            unique_seeds.insert(dna.seed);
            unique_fps.insert(dna.visual_fingerprint());
            hair_styles.insert(dna.hair_style_id);
            footwears.insert(dna.wardrobe_slots[3]);
            assert!(dna.is_wardrobe_sex_coherent());
        }
        assert_eq!(unique_seeds.len(), 512);
        assert_eq!(unique_fps.len(), 512);
        assert!(hair_styles.len() >= 40);
        assert!(footwears.len() >= 8);
    }

    #[test]
    fn resident_dna_persists_across_json_and_binary_and_derives_from_legacy_saves() {
        let mut world = crate::Sandbox::new(42);
        let entrance = world.first_outpost();
        let building = world
            .buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|b| b.id == entrance)
            .expect("first_outpost building");
        let inside = building
            .room_tiles
            .iter()
            .map(|&(p, _)| p)
            .find(|&p| p != entrance && world.is_walkable(p))
            .expect("walkable interior tile");
        assert!(world.restore_position(worldgen::storeys::StoreyPosition {
            point: inside,
            level: 0,
        }));
        for _ in 0..8 {
            world.advance_inhabitants();
        }
        let residents_before = world.inhabitants();
        assert!(!residents_before.is_empty());
        assert!(residents_before.iter().all(|r| r.dna.is_some()));

        // Full JSON round-trip preserves ResidentDNA identically
        let json = world.to_json().expect("to_json");
        let from_json = crate::Sandbox::from_json(&json).expect("from_json");
        assert_eq!(from_json.inhabitants(), residents_before);

        // Full SLSAVE01 binary round-trip preserves ResidentDNA identically
        let bin = world.to_binary().expect("to_binary");
        let from_bin = crate::Sandbox::from_binary(&bin).expect("from_binary");
        assert_eq!(from_bin.inhabitants(), residents_before);

        // Backward-compatibility: strip `resident_dna` from JSON (simulating old save without `dna`)
        let mut legacy_val: serde_json::Value = serde_json::from_str(&json).expect("parse json");
        if let Some(obj) = legacy_val.as_object_mut() {
            obj.remove("resident_dna");
        }
        let legacy_json = legacy_val.to_string();
        let from_legacy = crate::Sandbox::from_json(&legacy_json).expect("legacy json load");
        let residents_legacy = from_legacy.inhabitants();
        assert_eq!(residents_legacy.len(), residents_before.len());
        for (a, b) in residents_before.iter().zip(residents_legacy.iter()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.dna, b.dna);
        }
    }

    #[test]
    fn full_garment_2d_sewing_patterns_cover_all_36_slots_and_preserve_apose_layer_order() {
        for slot in 0..12u16 {
            let inner = GarmentSewingPatternSpec::inner_top(slot);
            let bottom = GarmentSewingPatternSpec::bottom(slot);
            let outer = GarmentSewingPatternSpec::outer_layer(slot);
            assert_eq!(inner.layer, GarmentLayerKind::InnerTop);
            assert_eq!(bottom.layer, GarmentLayerKind::Bottom);
            assert_eq!(outer.layer, GarmentLayerKind::OuterLayer);
            assert_eq!(bottom.is_skirt, is_skirt_bottom_slot(slot));
            assert_eq!(bottom.is_bifurcated_legs, !is_skirt_bottom_slot(slot));
            assert!(inner.base_ease_m < bottom.base_ease_m);
            assert!(bottom.base_ease_m < outer.base_ease_m);
        }

        for &skirt_slot in &SKIRT_BOTTOM_SLOTS {
            let mut fem = ResidentDNA::from_resident_with_options(
                12_345 + u64::from(skirt_slot),
                1996,
                2,
                "Architect",
                InteriorUse::Meeting,
                Temperament::Steady,
                77,
                SynthesisOptions {
                    sex_override: Some(true),
                    outer_archetype: Some(5), // Belted Trench Coat over skirt
                    ..Default::default()
                },
            );
            fem.wardrobe_slots[1] = skirt_slot;
            let compiled = compile_full_garment_pattern(&fem);
            assert_eq!(compiled.apose_rest_angle_deg, A_POSE_REST_ANGLE_DEG);
            assert!(compiled.seam_stitch_count >= 16);
            assert!(!compiled.triangles.is_empty());
            assert!(
                compiled
                    .edges
                    .iter()
                    .any(|e| e.kind == ClothEdgeKind::StructuralWarp)
            );
            assert!(
                compiled
                    .edges
                    .iter()
                    .any(|e| e.kind == ClothEdgeKind::StructuralWeft)
            );
            assert!(
                compiled
                    .edges
                    .iter()
                    .any(|e| e.kind == ClothEdgeKind::PanelSeamStitch)
            );
            assert!(
                compiled
                    .edges
                    .iter()
                    .any(|e| e.kind == ClothEdgeKind::DiagonalShear)
            );
            assert!(
                compiled
                    .edges
                    .iter()
                    .any(|e| e.kind == ClothEdgeKind::BendStabilizer)
            );
        }
    }

    #[test]
    fn groomlab_helical_hair_guides_cover_all_48_styles_on_layer_3() {
        let mut distinct_signatures = BTreeSet::new();
        for style_id in 0..MODULAR_HAIRSTYLE_COUNT {
            let dna = ResidentDNA::from_resident_with_options(
                40_000 + u64::from(style_id),
                1995,
                (style_id % 12) as u8,
                "Resident",
                InteriorUse::Domestic,
                Temperament::Easygoing,
                u64::from(style_id) * 131,
                SynthesisOptions {
                    hair_style: Some(style_id),
                    ..Default::default()
                },
            );
            let guides = compile_hair_lock_guides(&dna);
            assert_eq!(guides.spec.style_id, style_id);
            assert_eq!(guides.spec.ogc_layer, HAIR_OGC_LAYER_INDEX);
            assert_eq!(guides.locks.len(), usize::from(guides.spec.lock_count));
            assert!(!guides.vertices.is_empty());
            assert!(!guides.triangles.is_empty());
            assert!(guides.edges.iter().all(|e| e.layer == HAIR_OGC_LAYER_INDEX));
            for lock in &guides.locks {
                assert_eq!(lock.inv_masses[0], 0.0, "scalp root must stay pinned");
                assert!(
                    *lock.inv_masses.last().unwrap_or(&0.0) > 0.40,
                    "hair lock tip must remain mobile"
                );
            }
            distinct_signatures.insert((
                (guides.spec.strand_length_m * 10_000.0).round() as i32,
                (guides.spec.helix_turns * 1_000.0).round() as i32,
                guides.spec.lock_count,
            ));
        }
        assert_eq!(distinct_signatures.len(), MODULAR_HAIRSTYLE_COUNT as usize);
    }

    #[test]
    fn somatotype_fit_triptych_critic_sweeps_243_extremes_with_zero_layer_inversions() {
        let rep = evaluate_somatotype_fit_triptych_critic();
        assert!(rep.passed, "Fit-triptych critic failed: {rep:#?}");
        assert_eq!(rep.somatotypes_evaluated, 243);
        assert_eq!(rep.poses_evaluated, 243 * 3);
        assert_eq!(rep.triptych_frames_evaluated, 243 * 9);
        assert_eq!(rep.garments_covered, 36);
        assert_eq!(rep.hairstyles_covered, 48);
        assert_eq!(rep.skin_through_cloth_inversions, 0);
        assert_eq!(rep.layer_order_inversions, 0);
        assert_eq!(rep.hair_penetrations, 0);
        assert_eq!(rep.seated_furniture_penetrations, 0);
        assert_eq!(rep.out_of_frame_triptych_vertices, 0);
        assert!(rep.max_fabric_strain <= FIT_TRIPTYCH_MAX_FABRIC_STRAIN);
        assert!(rep.min_skin_clearance_m > 0.0);
        assert!(rep.min_inter_layer_clearance_m > 0.0);

        // Anti-fake negative check: collapsing a Layer 2 coat vertex inside Layer 0 / skin
        // must immediately register skin & layer-order inversions.
        let dna = ResidentDNA::default();
        let body = SomatotypeBodyEnvelope::from_dna(&dna);
        let pattern = compile_full_garment_pattern(&dna);
        let mut bad_pos: Vec<[f32; 3]> = pattern.vertices.iter().map(|v| v.rest_pos).collect();
        let (l2_start, l2_count) = pattern.layer_vertex_ranges[2];
        assert!(l2_count > 0);
        bad_pos[l2_start] = [0.0, body.y_waist - 0.02 * body.h_scale, 0.0];
        let torso_cap = Capsule3Like {
            a: [0.0, body.y_hip, 0.0],
            b: [0.0, body.y_chest, 0.0],
            radius: body.rz_waist.min(body.rx_waist) * 0.92,
        };
        let (skin_inv, layer_inv, _, _) =
            count_garment_layer_inversions(&bad_pos, &pattern.vertices, &body, 0.0, &[torso_cap]);
        assert!(skin_inv > 0 && layer_inv > 0);
    }
}
