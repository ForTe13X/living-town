//! Report 38 (`v27`): Executable 12-Act Culinary Master Biopic Odyssey Simulation.
//!
//! Integrates Bergsonian *Durée* / *Memory Cone* / *Creative Evolution* with Spinozan
//! *Substance Monism*, *Conatus* (power of acting), and *Affectus* (active joy vs passive envy)
//! across extreme terrain foraging, a high-security Viceroy spice vault heist, secluded mountain
//! martial-culinary training, trade/capital accumulation, romance/marriage, discipleship, rival
//! syndicate trials, and legacy transmission.

use serde::Serialize;
use std::collections::BTreeMap;
use worldgen::biopic_legend::{
    CinematicTouchstone, CreativeEvolutionDish, ExtremeBiome, MeansSkill, MemoryConeSlice,
    SpinozaAffect, find_rare_ingredient, find_relic, synthesize_transcendent_dish,
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PowerWebActor {
    pub name: &'static str,
    pub role: &'static str,
    pub loyalty_or_rivalry: i8, // -100 (mortal envy) .. +100 (devoted love/discipleship)
    pub political_influence: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BiopicActOutcome {
    pub act_num: u8,
    pub age_years: u8,
    pub title: &'static str,
    pub biome: ExtremeBiome,
    pub touchstone: CinematicTouchstone,
    pub affect: SpinozaAffect,
    pub conatus_after: f32,
    pub capital_usd_after: i64,
    pub fame_0_100: u8,
    pub acquired_ingredient: Option<&'static str>,
    pub acquired_relic: Option<&'static str>,
    pub summary: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CulinaryBiopicReport {
    pub protagonist_name: &'static str,
    pub acts: Vec<BiopicActOutcome>,
    pub final_age: u8,
    pub final_conatus_01: f32,
    pub hubris_fall_conatus_trough: f32,
    pub divine_intuition_01: f32,
    pub capital_usd: i64,
    pub disciples_count: usize,
    pub married_partner: &'static str,
    pub skills: BTreeMap<MeansSkill, f32>,
    pub acquired_ingredients: Vec<&'static str>,
    pub acquired_relics: Vec<&'static str>,
    pub memory_cone: Vec<MemoryConeSlice>,
    pub power_web: Vec<PowerWebActor>,
    pub magnum_opus_dish: CreativeEvolutionDish,
}

fn train_skill(skills: &mut BTreeMap<MeansSkill, f32>, skill: MeansSkill, delta: f32) {
    let entry = skills.entry(skill).or_insert(12.0);
    *entry = (*entry + delta).clamp(0.0, 100.0);
}

struct OdysseyState {
    conatus: f32,
    capital_usd: i64,
    fame: u8,
    ingredients: Vec<&'static str>,
    relics: Vec<&'static str>,
    memory_cone: Vec<MemoryConeSlice>,
    acts: Vec<BiopicActOutcome>,
}

impl OdysseyState {
    #[allow(clippy::too_many_arguments)]
    fn record_act(
        &mut self,
        act_num: u8,
        age: u8,
        title: &'static str,
        biome: ExtremeBiome,
        touchstone: CinematicTouchstone,
        affect: SpinozaAffect,
        motif: &'static str,
        intensity: f32,
        conatus_delta: f32,
        capital_delta: i64,
        fame_new: u8,
        ing: Option<&'static str>,
        rel: Option<&'static str>,
        summary: &'static str,
    ) {
        self.conatus = (self.conatus + conatus_delta).clamp(0.10, 0.99);
        self.capital_usd += capital_delta;
        self.fame = fame_new;
        if let Some(i) = ing {
            self.ingredients.push(i);
        }
        if let Some(r) = rel {
            self.relics.push(r);
        }
        self.memory_cone.push(MemoryConeSlice {
            age_years: age,
            biome,
            affect,
            touchstone,
            memory_motif: motif,
            emotional_intensity_01: intensity,
        });
        self.acts.push(BiopicActOutcome {
            act_num,
            age_years: age,
            title,
            biome,
            touchstone,
            affect,
            conatus_after: self.conatus,
            capital_usd_after: self.capital_usd,
            fame_0_100: self.fame,
            acquired_ingredient: ing,
            acquired_relic: rel,
            summary,
        });
    }
}

/// Execute the full 12-Act life arc of **Lin-Dodin ("The Fanatic of the Eighth Hearth")**,
/// proving how Bergsonian memory contraction + Spinozan `Conatus` unify every game subsystem!
pub fn simulate_culinary_master_biopic() -> CulinaryBiopicReport {
    let mut skills: BTreeMap<MeansSkill, f32> = BTreeMap::from([
        (MeansSkill::CulinaryAlchemy, 26.0),
        (MeansSkill::MartialBalance, 10.0),
        (MeansSkill::StrengthAgility, 18.0),
        (MeansSkill::StealthInfiltration, 8.0),
        (MeansSkill::TradeNegotiation, 12.0),
        (MeansSkill::CapitalFinance, 8.0),
        (MeansSkill::BotanicalGeology, 16.0),
        (MeansSkill::SocialDiplomacy, 14.0),
        (MeansSkill::MentorshipLeadership, 10.0),
        (MeansSkill::AestheticSubversion, 14.0),
    ]);

    let mut st = OdysseyState {
        conatus: 0.42,
        capital_usd: 180,
        fame: 4,
        ingredients: Vec::new(),
        relics: Vec::new(),
        memory_cone: Vec::new(),
        acts: Vec::with_capacity(12),
    };
    let mut divine_intuition = 0.25_f32;
    let mut disciples_count: usize = 0;

    let mut power_web = vec![
        PowerWebActor {
            name: "Eugenie_BelovedChef",
            role: "Partner, Muse & Co-Master",
            loyalty_or_rivalry: 45,
            political_influence: 55,
        },
        PowerWebActor {
            name: "Grandmaster_Zhao",
            role: "Envious Dark Culinary Syndicate Chief",
            loyalty_or_rivalry: -65,
            political_influence: 88,
        },
        PowerWebActor {
            name: "Viceroy_Valmont",
            role: "Aristocratic Hoarder of Imperial Spices",
            loyalty_or_rivalry: -80,
            political_influence: 95,
        },
        PowerWebActor {
            name: "Marcus_FirstDisciple",
            role: "Devoted Patisserie & Brigade Heir",
            loyalty_or_rivalry: 78,
            political_influence: 40,
        },
    ];

    // ACT 1: Small Village Awakening (Age 16)
    train_skill(&mut skills, MeansSkill::CulinaryAlchemy, 18.0);
    train_skill(&mut skills, MeansSkill::BotanicalGeology, 12.0);
    st.record_act(
        1,
        16,
        "Small Village Hearth Awakening",
        ExtremeBiome::SmallVillage,
        CinematicTouchstone::TasteOfThings,
        SpinozaAffect::ActiveJoy,
        "Rain-Night Stone-Milled Village Rice",
        0.92,
        0.14,
        240,
        10,
        Some("village_stone_milled_rice"),
        Some("ancestral_village_cast_iron"),
        "Born in a poor river village; discovers luminous sensitivity to heat, grain, and water.",
    );

    // ACT 2: Talent, Diligence & Divine Guidance Breakthrough (Age 20)
    train_skill(&mut skills, MeansSkill::CulinaryAlchemy, 16.0);
    train_skill(&mut skills, MeansSkill::TradeNegotiation, 14.0);
    divine_intuition += 0.25;
    disciples_count += 2;
    st.record_act(
        2,
        20,
        "Luminous Breakthrough & Early Fame",
        ExtremeBiome::SmallVillage,
        CinematicTouchstone::ZhonghuaXiaodangjia,
        SpinozaAffect::AmorIntellectualis,
        "First Radiant Dawn Consomme",
        0.84,
        0.16,
        4_800,
        46,
        None,
        None,
        "Relentless midnight diligence meets sudden intuitive grace; attracts first disciples & fame.",
    );

    // ACT 3: Worldly Temptation, Syndicate Envy & Pride's Fall (Age 24 — Spinozan passive passion contracts Conatus!)
    train_skill(&mut skills, MeansSkill::CapitalFinance, 18.0);
    train_skill(&mut skills, MeansSkill::AestheticSubversion, 16.0);
    power_web[1].loyalty_or_rivalry = -92; // Envious syndicate springs trap!
    st.record_act(
        3,
        24,
        "Worldly Temptation, Syndicate Envy & Hubris Fall",
        ExtremeBiome::ViceroyVaultMansion,
        CinematicTouchstone::Shishen,
        SpinozaAffect::PrideHubris,
        "Betrayed Banquet & Shattered Pride",
        0.90,
        -0.36, // Passive hubris & envy sharply contract Conatus!
        -4_600,
        12,
        None,
        None,
        "Seduced by status and blindsided by Grandmaster Zhao's envy; loses restaurant, capital, and renown.",
    );
    let hubris_fall_conatus_trough = st.conatus;

    // ACT 4: Street-Level Humility, Friendship & Beloved Marriage (Age 26 — Taste of Things + Chef)
    train_skill(&mut skills, MeansSkill::CulinaryAlchemy, 12.0);
    train_skill(&mut skills, MeansSkill::SocialDiplomacy, 18.0);
    power_web[0].loyalty_or_rivalry = 98; // Deep love & marriage!
    disciples_count += 2;
    st.record_act(
        4,
        26,
        "Humble Street Hearth, Friendship & Marriage",
        ExtremeBiome::SmallVillage,
        CinematicTouchstone::ChefRoadTrip,
        SpinozaAffect::BelovedBond,
        "Sorrowful Rice Shared With Eugenie",
        0.97,
        0.30, // Active joy & love restore Conatus!
        3_200,
        28,
        None,
        None,
        "Rebuilds soul cooking honest street bowls beside Eugenie; marriage anchors active joy against envy.",
    );

    // ACT 5: Scorching Desert & Miasma Swamp Foraging (Age 29)
    train_skill(&mut skills, MeansSkill::BotanicalGeology, 34.0);
    train_skill(&mut skills, MeansSkill::StrengthAgility, 26.0);
    train_skill(&mut skills, MeansSkill::MartialBalance, 18.0);
    st.record_act(
        5,
        29,
        "Desert Mirage Truffle & Swamp Black Vinegar",
        ExtremeBiome::ScorchingDesert,
        CinematicTouchstone::ZhonghuaXiaodangjia,
        SpinozaAffect::ActiveJoy,
        "Dawn Mirage Over Black Truffle Dunes",
        0.80,
        0.08,
        -1_400,
        42,
        Some("desert_sun_cured_black_truffle"),
        Some("obsidian_spice_mortar"),
        "Endures scorching dunes and swamp fog to gather sun-cured Terfezia truffles & 40-year lotus vinegar.",
    );
    st.ingredients.push("swamp_fermented_lotus_vinegar");

    // ACT 6: Glacier Peak & Abyssal Ocean Trials (Age 32)
    train_skill(&mut skills, MeansSkill::StrengthAgility, 28.0);
    train_skill(&mut skills, MeansSkill::MartialBalance, 22.0);
    train_skill(&mut skills, MeansSkill::TradeNegotiation, 16.0);
    st.record_act(
        6,
        32,
        "Glacier Crevasse Salt & Abyssal Kelp Harvest",
        ExtremeBiome::GlacierPeak,
        CinematicTouchstone::ZhonghuaXiaodangjia,
        SpinozaAffect::AmorIntellectualis,
        "Blue-Ice Silence at 3900 Meters",
        0.86,
        0.08,
        -1_900,
        58,
        Some("glacier_melt_lotus_salt"),
        Some("glacier_quenched_cleaver"),
        "Climbs crevasses and dives freezing kelp reefs; quenches folded cleaver in glacier meltwater.",
    );
    st.ingredients.push("abyssal_bioluminescent_kelp");
    st.relics.push("abyssal_shell_chilling_slab");

    // ACT 7: Tropic Canopy & Volcanic Caldera Crucible (Age 35)
    train_skill(&mut skills, MeansSkill::StrengthAgility, 18.0);
    train_skill(&mut skills, MeansSkill::CulinaryAlchemy, 12.0);
    st.record_act(
        7,
        35,
        "Tropic Wild Cacao & Volcanic Star-Iron Forge",
        ExtremeBiome::VolcanicCaldera,
        CinematicTouchstone::ZhonghuaXiaodangjia,
        SpinozaAffect::ActiveJoy,
        "Hammering Sky-Iron Above Red Caldera Lava",
        0.89,
        0.06,
        -2_200,
        66,
        Some("volcanic_caldera_basalt_pepper"),
        Some("meteoric_star_iron_wok"),
        "Forages rainforest canopy cacao-vanilla and forges the Meteoric Star-Iron Wok beside volcanic vents.",
    );
    st.ingredients.push("tropic_canopy_wild_cacao_vanilla");
    st.relics.push("volcanic_basalt_hearth_pot");

    // ACT 8: Merchant Capital, Trade Web & Avant-Garde Patronage (Age 38 — Flux Gourmet)
    train_skill(&mut skills, MeansSkill::TradeNegotiation, 32.0);
    train_skill(&mut skills, MeansSkill::CapitalFinance, 42.0);
    train_skill(&mut skills, MeansSkill::SocialDiplomacy, 26.0);
    train_skill(&mut skills, MeansSkill::AestheticSubversion, 30.0);
    disciples_count += 4;
    st.record_act(
        8,
        38,
        "Merchant Trade Syndicate & Avant-Garde Salon",
        ExtremeBiome::ViceroyVaultMansion,
        CinematicTouchstone::FluxGourmet,
        SpinozaAffect::SubversiveSatire,
        "Funding the Brigade Through Sharp Trade",
        0.76,
        0.05,
        42_000,
        78,
        None,
        None,
        "Builds merchant capital and patron network purely as autonomous means to protect the craft & disciples.",
    );

    // ACT 9: Fanatical High-Security Viceroy Spice Vault Heist (Age 41 — Cook, Thief, Lover / The Menu)
    train_skill(&mut skills, MeansSkill::StealthInfiltration, 68.0);
    train_skill(&mut skills, MeansSkill::MartialBalance, 18.0);
    let heist_score = skills[&MeansSkill::StealthInfiltration] * 0.45
        + skills[&MeansSkill::MartialBalance] * 0.30
        + skills[&MeansSkill::StrengthAgility] * 0.25;
    assert!(
        heist_score >= 60.0,
        "Master must possess stealth+martial readiness for Viceroy vault"
    );
    power_web[2].loyalty_or_rivalry = -100; // Viceroy humiliated!
    st.record_act(
        9,
        41,
        "High-Security Viceroy Mansion & Spice Vault Heist",
        ExtremeBiome::ViceroyVaultMansion,
        CinematicTouchstone::CookThiefLover,
        SpinozaAffect::SubversiveSatire,
        "Liberating the Viceroy's 300-Year Saffron Vault",
        0.93,
        0.06,
        -6_500,
        85,
        Some("viceroy_vault_imperial_soy_saffron"),
        Some("alembic_copper_consomme_still"),
        "Slips past tripled vault guards like a culinary maniac to liberate hoarded 300-year soy-saffron & copper still.",
    );

    // ACT 10: Secluded Mountain Monastery Anecdote Training (Age 44 — Shishen)
    train_skill(&mut skills, MeansSkill::MartialBalance, 20.0);
    train_skill(&mut skills, MeansSkill::CulinaryAlchemy, 10.0);
    divine_intuition = (divine_intuition + 0.35).min(0.98);
    st.record_act(
        10,
        44,
        "Secluded Barren-Peak Monastery Anecdote Skills",
        ExtremeBiome::SecludedMountainMonastery,
        CinematicTouchstone::Shishen,
        SpinozaAffect::AmorIntellectualis,
        "Eighteen-Brass-Monk Breath of Fire Solitude",
        0.91,
        0.06,
        -1_200,
        88,
        Some("monastery_century_snow_tea"),
        Some("bamboo_mountain_steam_pagoda"),
        "Retreats into austere mountain cliffs; fuses martial qi equilibrium with effortless single-flame cooking.",
    );

    // ACT 11: Grand Syndicate Showdown — Joy Defeats Envy (Age 46 — Zhonghua / The Menu / The Bear)
    train_skill(&mut skills, MeansSkill::MentorshipLeadership, 52.0);
    train_skill(&mut skills, MeansSkill::SocialDiplomacy, 24.0);
    disciples_count += 6;
    power_web[1].loyalty_or_rivalry = -20; // Envious rival humbled into reluctant awe!
    st.record_act(
        11,
        46,
        "Grand Culinary Tribunal — Truth Over Spectacle",
        ExtremeBiome::ViceroyVaultMansion,
        CinematicTouchstone::TheMenu,
        SpinozaAffect::GriefRedemption,
        "Serving Humble Truth to Arrogant Patrons",
        0.94,
        0.05,
        28_000,
        96,
        None,
        None,
        "Faces Grandmaster Zhao and decadent nobles; wins not through gold leaf but raw, memory-filled honesty.",
    );

    // ACT 12: Bergsonian Creative Evolution & Saint-Like Legacy (Age 48 — Taste of Things + The Bear)
    train_skill(&mut skills, MeansSkill::MentorshipLeadership, 26.0);
    divine_intuition = (divine_intuition + 0.15).min(0.99);
    let soy = find_rare_ingredient("viceroy_vault_imperial_soy_saffron").expect("soy");
    let wok = find_relic("meteoric_star_iron_wok").expect("wok");
    let magnum_opus = synthesize_transcendent_dish(
        soy,
        wok,
        &st.memory_cone,
        skills[&MeansSkill::CulinaryAlchemy],
        st.conatus,
    );
    st.record_act(
        12,
        48,
        "The Eighth Hearth — Creative Evolution & Legacy",
        ExtremeBiome::SecludedMountainMonastery,
        CinematicTouchstone::TheBear,
        SpinozaAffect::AmorIntellectualis,
        "Contracting an Entire Life Into One Bowl",
        0.99,
        magnum_opus.spinoza_joy_delta,
        15_000,
        100,
        None,
        None,
        "Contracts 32 years of poverty, love, glaciers, volcanos, and vault heists into an unprecedented bowl & passes the hearth to disciples.",
    );

    CulinaryBiopicReport {
        protagonist_name: "Lin-Dodin_EighthHearth",
        acts: st.acts,
        final_age: 48,
        final_conatus_01: st.conatus,
        hubris_fall_conatus_trough,
        divine_intuition_01: divine_intuition,
        capital_usd: st.capital_usd,
        disciples_count,
        married_partner: "Eugenie_BelovedChef",
        skills,
        acquired_ingredients: st.ingredients,
        acquired_relics: st.relics,
        memory_cone: st.memory_cone,
        power_web,
        magnum_opus_dish: magnum_opus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn twelve_act_bergson_spinoza_biopic_unifies_all_biomes_relics_means_and_conatus_arc() {
        let rep = simulate_culinary_master_biopic();
        assert_eq!(rep.acts.len(), 12);
        assert_eq!(rep.final_age, 48);

        // Spinozan arc: Hubris/Envy fall genuinely contracts Conatus, while Love/Mastery restores it >= 0.90!
        assert!(
            rep.hubris_fall_conatus_trough < 0.45,
            "Act 3 hubris fall must contract Conatus, got {:.2}",
            rep.hubris_fall_conatus_trough
        );
        assert!(
            rep.final_conatus_01 >= 0.90,
            "Final active joy Conatus must exceed 0.90, got {:.2}",
            rep.final_conatus_01
        );

        // Atomic unit richness: all 9 extreme terroir specimens & all 8 cookware relics collected!
        let uniq_ing: BTreeSet<&str> = rep.acquired_ingredients.iter().copied().collect();
        let uniq_rel: BTreeSet<&str> = rep.acquired_relics.iter().copied().collect();
        assert_eq!(uniq_ing.len(), 9);
        assert_eq!(uniq_rel.len(), 8);

        // Instrumental means skills (martial, stealth, capital, geology, mentorship) all mastered!
        assert!(rep.skills[&MeansSkill::CulinaryAlchemy] >= 90.0);
        assert!(rep.skills[&MeansSkill::MartialBalance] >= 80.0);
        assert!(rep.skills[&MeansSkill::StealthInfiltration] >= 75.0);
        assert!(rep.skills[&MeansSkill::CapitalFinance] >= 65.0);
        assert!(rep.capital_usd > 50_000);
        assert!(rep.disciples_count >= 12);

        // Bergsonian Creative Evolution magnum opus contracts all 11 prior memory slices into sublime >= 94!
        assert_eq!(rep.memory_cone.len(), 12);
        assert!(
            rep.magnum_opus_dish.sublime_score >= 94,
            "Magnum opus sublime score should reach >= 94, got {}",
            rep.magnum_opus_dish.sublime_score
        );
    }
}
