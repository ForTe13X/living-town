//! 6-axis personality `Traits` deterministically seeded from `stable_id`.

#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

/// 6-axis personality traits (`-100..=100`) modulating utility scores,
/// breakfast/coffee preferences, transit media, and evening leisure venue choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Traits {
    /// Work ethic & blackboard job eagerness (`-100..=100`).
    pub industriousness: i8,
    /// Preference for parties, karaoke, and dining out (`-100..=100`).
    pub sociability: i8,
    /// Preference for home cooking/moka pot/packed lunch over restaurants/shopping (`-100..=100`).
    pub frugality: i8,
    /// Preference for gyms, sports, salad/orange juice, and hygiene (`-100..=100`).
    pub health_conscious: i8,
    /// Late-evening tolerance vs early morning riser (`-100..=100`).
    pub night_owl: i8,
    /// Reading, handheld gaming, music/radio/TV engagement (`-100..=100`).
    pub curiosity: i8,
}

impl Traits {
    pub fn from_stable_id(stable_id: u64) -> Self {
        let mix = |salt: u64| -> i8 {
            let mut x = stable_id ^ salt;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            x ^= x >> 31;
            ((x % 201) as i16 - 100) as i8
        };
        Self {
            industriousness: mix(0x5452_4149_0001),
            sociability: mix(0x5452_4149_0002),
            frugality: mix(0x5452_4149_0003),
            health_conscious: mix(0x5452_4149_0004),
            night_owl: mix(0x5452_4149_0005),
            curiosity: mix(0x5452_4149_0006),
        }
    }

    #[inline]
    pub fn bonus(axis: i8, scale_permille: i32) -> i32 {
        (i32::from(axis) * scale_permille) / 100
    }
}
