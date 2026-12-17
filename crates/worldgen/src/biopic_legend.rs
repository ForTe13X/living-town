//! Report 38 (`v27`): Bergsonian-Spinozan Culinary Legend Biopic Atomic Units & Creative Evolution.
//!
//! Models reusable atomic units across extreme biomes, rare terroir ingredients, legendary
//! cookware relics, instrumental means-skills (martial, stealth, trade, capital, diplomacy),
//! Spinozan affective dynamics (`Conatus`, active joy vs passive envy), and Bergsonian
//! `MemoryCone` contraction into open-ended `CreativeEvolutionDish` synthesis.

use crate::gastronomy::FlavorVector;
use serde::Serialize;

/// Nine extreme geographic & architectural arenas traversed by a culinary legend.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum ExtremeBiome {
    SmallVillage,
    ScorchingDesert,
    MiasmaSwamp,
    GlacierPeak,
    TropicCanopy,
    VolcanicCaldera,
    AbyssalOcean,
    SecludedMountainMonastery,
    ViceroyVaultMansion,
}

/// Ten instrumental means-skills organically acquired to serve the culinary `Conatus`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum MeansSkill {
    CulinaryAlchemy,
    MartialBalance,
    StrengthAgility,
    StealthInfiltration,
    TradeNegotiation,
    CapitalFinance,
    BotanicalGeology,
    SocialDiplomacy,
    MentorshipLeadership,
    AestheticSubversion,
}

/// Spinozan affective tone governing whether an event expands (active joy) or contracts (sad envy/hubris) `Conatus`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum SpinozaAffect {
    /// Active joyful striving expanding power of acting (`Conatus +`).
    ActiveJoy,
    /// Devotional awe & luminous intuitive clarity ("divine guidance").
    AmorIntellectualis,
    /// Tender partnership, friendship, and shared nourishment (*The Taste of Things*).
    BelovedBond,
    /// Passive prideful hubris narrowing perception (*Shishen* fall).
    PrideHubris,
    /// Passive sad envy & aristocratic malice from rivals/syndicates (*The Cook, the Thief*).
    EnvyMalice,
    /// Humbling sorrow that breaks illusion and unlocks street-level truth (*Shishen* redemption).
    GriefRedemption,
    /// Bizarre avant-garde tension exposing decadent patronage (*Flux Gourmet* / *The Menu*).
    SubversiveSatire,
}

/// Cinematic & literary touchstone tags grounding each atomic narrative beat.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum CinematicTouchstone {
    TasteOfThings,
    ZhonghuaXiaodangjia,
    Shishen,
    TheBear,
    FluxGourmet,
    TheMenu,
    CookThiefLover,
    ChefRoadTrip,
}

/// Rare extreme-biome culinary specimen anchoring expedition & vault-heist gameplay.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RareTerroirIngredient {
    pub id: &'static str,
    pub title: &'static str,
    pub biome: ExtremeBiome,
    pub hazard_difficulty: u8, // 10..=95
    pub primary_means: MeansSkill,
    pub secondary_means: MeansSkill,
    pub base_flavor: FlavorVector,
    pub market_scarcity_usd: u32,
    pub poetic_note: &'static str,
}

pub const RARE_TERROIR_CATALOG: &[RareTerroirIngredient] = &[
    RareTerroirIngredient {
        id: "village_stone_milled_rice",
        title: "Humble Village Stone-Milled Heirloom Rice",
        biome: ExtremeBiome::SmallVillage,
        hazard_difficulty: 12,
        primary_means: MeansSkill::CulinaryAlchemy,
        secondary_means: MeansSkill::BotanicalGeology,
        base_flavor: FlavorVector::new(22, 18, 12, 0, 56, 8, 64),
        market_scarcity_usd: 18,
        poetic_note: "First hearth memory — humble sweetness holding the soul of every future banquet",
    },
    RareTerroirIngredient {
        id: "desert_sun_cured_black_truffle",
        title: "Scorching Desert Sun-Cured Terfezia Black Truffle",
        biome: ExtremeBiome::ScorchingDesert,
        hazard_difficulty: 58,
        primary_means: MeansSkill::BotanicalGeology,
        secondary_means: MeansSkill::StrengthAgility,
        base_flavor: FlavorVector::new(30, 42, 18, 12, 24, 34, 96),
        market_scarcity_usd: 420,
        poetic_note: "Unearthed at dawn beneath mirage-baked dune roots — intoxicating earthen musk",
    },
    RareTerroirIngredient {
        id: "swamp_fermented_lotus_vinegar",
        title: "Miasma Swamp 40-Year Fermented Lotus-Root Black Vinegar",
        biome: ExtremeBiome::MiasmaSwamp,
        hazard_difficulty: 64,
        primary_means: MeansSkill::BotanicalGeology,
        secondary_means: MeansSkill::MartialBalance,
        base_flavor: FlavorVector::new(42, 12, 92, 16, 46, 28, 84),
        market_scarcity_usd: 360,
        poetic_note: "Velvet mahogany acidity balancing the richest braised meats on a knife-edge",
    },
    RareTerroirIngredient {
        id: "glacier_melt_lotus_salt",
        title: "Glacier Peak Crystalline Pink Melt-Lotus Salt",
        biome: ExtremeBiome::GlacierPeak,
        hazard_difficulty: 74,
        primary_means: MeansSkill::StrengthAgility,
        secondary_means: MeansSkill::MartialBalance,
        base_flavor: FlavorVector::new(94, 4, 34, 0, 16, 12, 48),
        market_scarcity_usd: 540,
        poetic_note: "Chiseled from 3,900 m blue-ice crevasses — electric clean salinity with zero harshness",
    },
    RareTerroirIngredient {
        id: "tropic_canopy_wild_cacao_vanilla",
        title: "Tropic Canopy Wild Criollo Cacao & Smoke-Cured Vanilla Pod",
        biome: ExtremeBiome::TropicCanopy,
        hazard_difficulty: 66,
        primary_means: MeansSkill::StrengthAgility,
        secondary_means: MeansSkill::TradeNegotiation,
        base_flavor: FlavorVector::new(10, 58, 28, 18, 72, 68, 44),
        market_scarcity_usd: 480,
        poetic_note: "Harvested 40 meters up rain-slicked lianas — orchestral floral smoke & dark velvet",
    },
    RareTerroirIngredient {
        id: "volcanic_caldera_basalt_pepper",
        title: "Volcanic Caldera Basalt-Roasted Crimson Ember Pepper",
        biome: ExtremeBiome::VolcanicCaldera,
        hazard_difficulty: 82,
        primary_means: MeansSkill::StrengthAgility,
        secondary_means: MeansSkill::MartialBalance,
        base_flavor: FlavorVector::new(28, 22, 44, 90, 26, 42, 72),
        market_scarcity_usd: 690,
        poetic_note: "Grown in warm obsidian ash fissures — crackling citrus-heat aroma without bitter scorch",
    },
    RareTerroirIngredient {
        id: "abyssal_bioluminescent_kelp",
        title: "Abyssal Trench Cold-Current Kombu & Sea-Urchin Roe",
        biome: ExtremeBiome::AbyssalOcean,
        hazard_difficulty: 78,
        primary_means: MeansSkill::StrengthAgility,
        secondary_means: MeansSkill::TradeNegotiation,
        base_flavor: FlavorVector::new(76, 62, 24, 4, 42, 18, 100),
        market_scarcity_usd: 820,
        poetic_note: "Dredged at slack tide from storm-swept reefs — pure oceanic umami suspension",
    },
    RareTerroirIngredient {
        id: "monastery_century_snow_tea",
        title: "Secluded Mountain Monastery 100-Year Cliff Snow-Tea",
        biome: ExtremeBiome::SecludedMountainMonastery,
        hazard_difficulty: 72,
        primary_means: MeansSkill::MartialBalance,
        secondary_means: MeansSkill::SocialDiplomacy,
        base_flavor: FlavorVector::new(8, 8, 48, 0, 38, 66, 70),
        market_scarcity_usd: 950,
        poetic_note: "Earned only through silent austere discipline — perfume of cedar mist and quiet clarity",
    },
    RareTerroirIngredient {
        id: "viceroy_vault_imperial_soy_saffron",
        title: "Viceroy Vault 300-Year Imperial Soy & Gold Saffron Mother",
        biome: ExtremeBiome::ViceroyVaultMansion,
        hazard_difficulty: 88,
        primary_means: MeansSkill::StealthInfiltration,
        secondary_means: MeansSkill::CapitalFinance,
        base_flavor: FlavorVector::new(84, 34, 46, 22, 44, 36, 100),
        market_scarcity_usd: 4200,
        poetic_note: "Hoarded behind tripled brass vault doors by a corrupt Viceroy — liberated for humanity's table",
    },
];

/// Eight legendary cookware & utensil relics (*Zhonghua Xiaodangjia* / master blacksmith lineage).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LegendaryCookwareRelic {
    pub id: &'static str,
    pub title: &'static str,
    pub origin_biome: ExtremeBiome,
    pub maillard_umami_boost: u8,
    pub precision_acid_balance: u8,
    pub aroma_subtlety_boost: u8,
    pub lore_note: &'static str,
}

pub const LEGENDARY_RELICS: &[LegendaryCookwareRelic] = &[
    LegendaryCookwareRelic {
        id: "meteoric_star_iron_wok",
        title: "Meteoric Star-Iron Wok of the Eighth Hearth",
        origin_biome: ExtremeBiome::VolcanicCaldera,
        maillard_umami_boost: 16,
        precision_acid_balance: 8,
        aroma_subtlety_boost: 14,
        lore_note: "Hammer-forged from nickel-iron skyfall; conducts instant wok-hei breath of fire without scorching",
    },
    LegendaryCookwareRelic {
        id: "glacier_quenched_cleaver",
        title: "Glacier-Quenched Folded Steel Cleaver",
        origin_biome: ExtremeBiome::GlacierPeak,
        maillard_umami_boost: 8,
        precision_acid_balance: 18,
        aroma_subtlety_boost: 12,
        lore_note: "Zero-crush cellular slicing preserves volatile herb oils and translucent sashimi texture",
    },
    LegendaryCookwareRelic {
        id: "volcanic_basalt_hearth_pot",
        title: "Volcanic Basalt Slow-Braising Earthenware Pot",
        origin_biome: ExtremeBiome::VolcanicCaldera,
        maillard_umami_boost: 18,
        precision_acid_balance: 6,
        aroma_subtlety_boost: 14,
        lore_note: "Far-infrared mineral heat transforms humble tough cuts and grains into silk",
    },
    LegendaryCookwareRelic {
        id: "alembic_copper_consomme_still",
        title: "Hand-Tinned Copper Consomme & Essence Still",
        origin_biome: ExtremeBiome::ViceroyVaultMansion,
        maillard_umami_boost: 10,
        precision_acid_balance: 14,
        aroma_subtlety_boost: 20,
        lore_note: "Distills crystal-clear aromatic essences worthy of Dodin Bouffant and avant-garde salons",
    },
    LegendaryCookwareRelic {
        id: "ancestral_village_cast_iron",
        title: "Ancestral Village Seasoned Cast-Iron Skillet",
        origin_biome: ExtremeBiome::SmallVillage,
        maillard_umami_boost: 14,
        precision_acid_balance: 10,
        aroma_subtlety_boost: 10,
        lore_note: "Seasoned across three generations — turns simple rice, egg, and scallion into tears of joy",
    },
    LegendaryCookwareRelic {
        id: "bamboo_mountain_steam_pagoda",
        title: "Monastery Cedar & Split-Bamboo Steam Pagoda",
        origin_biome: ExtremeBiome::SecludedMountainMonastery,
        maillard_umami_boost: 8,
        precision_acid_balance: 12,
        aroma_subtlety_boost: 18,
        lore_note: "Infuses delicate dumplings, fish, and snow-tea with gentle alpine wood aroma",
    },
    LegendaryCookwareRelic {
        id: "obsidian_spice_mortar",
        title: "Caldera Obsidian & Jade Spice Mortar",
        origin_biome: ExtremeBiome::ScorchingDesert,
        maillard_umami_boost: 12,
        precision_acid_balance: 16,
        aroma_subtlety_boost: 14,
        lore_note: "Cold-crushes desert truffles and volcanic peppers without frictional heat loss",
    },
    LegendaryCookwareRelic {
        id: "abyssal_shell_chilling_slab",
        title: "Abyssal Slate & Silver Ice-Carving Slab",
        origin_biome: ExtremeBiome::AbyssalOcean,
        maillard_umami_boost: 6,
        precision_acid_balance: 16,
        aroma_subtlety_boost: 16,
        lore_note: "Holds sub-zero thermal poise for raw ocean crudo, sorbets, and tempered chocolate",
    },
];

/// Bergson (*Matter and Memory*): a virtual plane of lived memory stored in the inverted cone `SAB`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MemoryConeSlice {
    pub age_years: u8,
    pub biome: ExtremeBiome,
    pub affect: SpinozaAffect,
    pub touchstone: CinematicTouchstone,
    pub memory_motif: &'static str,
    pub emotional_intensity_01: f32,
}

/// Bergson (*Creative Evolution*): an unprecedented dish born when virtual memory contracts into
/// extreme terroir + legendary cookware + Spinozan active `Conatus`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CreativeEvolutionDish {
    pub poetic_title: String,
    pub ingredient_id: &'static str,
    pub relic_id: &'static str,
    pub contracted_memories: usize,
    pub dominant_memory_motif: &'static str,
    pub flavor: FlavorVector,
    /// `0..=100` transcendent mastery & emotional resonance score.
    pub sublime_score: u8,
    pub spinoza_joy_delta: f32,
}

/// Deterministically synthesize a novel Bergsonian *Creative Evolution* dish by contracting the
/// accumulated `MemoryCone` (`AB`) into the present culinary action (`S`).
pub fn synthesize_transcendent_dish(
    ingredient: &RareTerroirIngredient,
    relic: &LegendaryCookwareRelic,
    memory_cone: &[MemoryConeSlice],
    culinary_mastery_0_100: f32,
    conatus_01: f32,
) -> CreativeEvolutionDish {
    let base = ingredient.base_flavor;
    let joy_count = memory_cone
        .iter()
        .filter(|m| {
            matches!(
                m.affect,
                SpinozaAffect::ActiveJoy
                    | SpinozaAffect::AmorIntellectualis
                    | SpinozaAffect::BelovedBond
                    | SpinozaAffect::GriefRedemption
            )
        })
        .count() as i32;
    let memory_depth_bonus = (memory_cone.len().min(12) as i32) * 2;
    let dominant = memory_cone
        .iter()
        .max_by(|a, b| {
            a.emotional_intensity_01
                .total_cmp(&b.emotional_intensity_01)
        })
        .map_or("Unspoken Village Hearth", |m| m.memory_motif);

    let umami =
        (base.umami as i32 + relic.maillard_umami_boost as i32 + joy_count).clamp(0, 100) as u8;
    let acid = (base.acid as i32 + relic.precision_acid_balance as i32).clamp(0, 100) as u8;
    let sweet = (base.sweet as i32 + (relic.aroma_subtlety_boost as i32 / 2)).clamp(0, 100) as u8;
    let salt = (base.salt as i32 + 6).clamp(0, 100) as u8;
    let fat = (base.fat as i32 + 12).clamp(0, 100) as u8;
    let heat = base.heat;
    let bitter = (base.bitter as i32 + 6).clamp(0, 100) as u8;

    let flavor = FlavorVector::new(salt, fat, acid, heat, sweet, bitter, umami);
    let raw_sublime = (culinary_mastery_0_100 * 0.48
        + conatus_01 * 26.0
        + flavor.balance_score() as f32 * 0.22
        + memory_depth_bonus as f32 * 0.65)
        .clamp(40.0, 100.0) as u8;

    let spinoza_joy_delta = (0.12 + (raw_sublime as f32 / 100.0) * 0.28).clamp(0.05, 0.45);
    let poetic_title = format!(
        "{} — Forged in {} (Memory of {})",
        ingredient.title, relic.title, dominant
    );

    CreativeEvolutionDish {
        poetic_title,
        ingredient_id: ingredient.id,
        relic_id: relic.id,
        contracted_memories: memory_cone.len(),
        dominant_memory_motif: dominant,
        flavor,
        sublime_score: raw_sublime,
        spinoza_joy_delta,
    }
}

pub fn find_rare_ingredient(id: &str) -> Option<&'static RareTerroirIngredient> {
    RARE_TERROIR_CATALOG.iter().find(|i| i.id == id)
}

pub fn find_relic(id: &str) -> Option<&'static LegendaryCookwareRelic> {
    LEGENDARY_RELICS.iter().find(|r| r.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn rare_terroir_covers_all_nine_extreme_biomes_and_eight_distinct_relics() {
        assert_eq!(RARE_TERROIR_CATALOG.len(), 9);
        assert_eq!(LEGENDARY_RELICS.len(), 8);
        let biomes: BTreeSet<ExtremeBiome> = RARE_TERROIR_CATALOG.iter().map(|i| i.biome).collect();
        assert_eq!(
            biomes.len(),
            9,
            "Every extreme biome must yield a unique rare specimen"
        );
        let relic_ids: BTreeSet<&str> = LEGENDARY_RELICS.iter().map(|r| r.id).collect();
        assert_eq!(relic_ids.len(), 8);
    }

    #[test]
    fn bergson_memory_cone_contraction_elevates_creative_evolution_dish_beyond_novice_execution() {
        let soy = find_rare_ingredient("viceroy_vault_imperial_soy_saffron").expect("soy");
        let wok = find_relic("meteoric_star_iron_wok").expect("wok");

        let novice = synthesize_transcendent_dish(soy, wok, &[], 35.0, 0.40);
        let full_cone = vec![
            MemoryConeSlice {
                age_years: 16,
                biome: ExtremeBiome::SmallVillage,
                affect: SpinozaAffect::BelovedBond,
                touchstone: CinematicTouchstone::TasteOfThings,
                memory_motif: "Mother's Rain-Night Rice Broth",
                emotional_intensity_01: 0.94,
            },
            MemoryConeSlice {
                age_years: 24,
                biome: ExtremeBiome::SmallVillage,
                affect: SpinozaAffect::GriefRedemption,
                touchstone: CinematicTouchstone::Shishen,
                memory_motif: "Sorrowful Rice After Pride's Fall",
                emotional_intensity_01: 0.96,
            },
            MemoryConeSlice {
                age_years: 36,
                biome: ExtremeBiome::ViceroyVaultMansion,
                affect: SpinozaAffect::AmorIntellectualis,
                touchstone: CinematicTouchstone::CookThiefLover,
                memory_motif: "Liberating the Viceroy's 300-Year Saffron Vault",
                emotional_intensity_01: 0.91,
            },
        ];
        let sage = synthesize_transcendent_dish(soy, wok, &full_cone, 94.0, 0.95);
        assert!(
            sage.sublime_score >= novice.sublime_score + 25,
            "Contracted Bergsonian memory cone + mastery must lift sublime score ({} vs {})",
            sage.sublime_score,
            novice.sublime_score
        );
        assert!(sage.sublime_score >= 92);
        assert_eq!(
            sage.dominant_memory_motif,
            "Sorrowful Rice After Pride's Fall"
        );
    }
}
