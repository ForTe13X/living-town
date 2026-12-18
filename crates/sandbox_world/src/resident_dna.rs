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
}
