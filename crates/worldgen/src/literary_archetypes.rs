//! Report 43 (`v29b`): Literature & Biopic-Driven Multi-Domain Cultural Content Enrichment Engine.
//!
//! Generalizes the `v27a` Bergson–Spinoza culinary biopic paradigm (`worldgen::biopic_legend`)
//! across five universal literary, cinematic, and real-world human-experience domains, decomposing
//! each into atomic, reusable simulation units (`Place × Craft Loop × Iconic Artifact/SKU ×
//! Institutional Tension × Proustian/Bergsonian Sensory Cue × Turning-Point Scene`).

use serde::Serialize;

/// Five universal literary & real-world cultural domains powering procedural world richness.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum LiteraryDomain {
    /// Balzac / Zola / Jiro / Never Too Small: watchmakers, luthiers, letterpress bookbinders.
    GuildAtelier,
    /// Melville / Conrad / Galactic Railroad: ferry captains, rail engineers, stationmasters.
    TransitOdyssey,
    /// Dickens / Kafka / Foucault / Spotlight: broadsheet pressmen, clerks, archivists.
    CivicSalonAndPress,
    /// Humboldt / Thoreau / Miyazaki / Overstory: glaciologists, desert botanists, mycologists.
    EcologicalPilgrimage,
    /// Proust / Ozu / Kore-eda / Edward Hopper: late-night diners, tea-houses, letter-writers.
    DomesticMemoryPoetry,
}

impl LiteraryDomain {
    pub const ALL: [Self; 5] = [
        Self::GuildAtelier,
        Self::TransitOdyssey,
        Self::CivicSalonAndPress,
        Self::EcologicalPilgrimage,
        Self::DomesticMemoryPoetry,
    ];

    pub const fn tag(self) -> &'static str {
        match self {
            Self::GuildAtelier => "guild_atelier",
            Self::TransitOdyssey => "transit_odyssey",
            Self::CivicSalonAndPress => "civic_salon_press",
            Self::EcologicalPilgrimage => "ecological_pilgrimage",
            Self::DomesticMemoryPoetry => "domestic_memory_poetry",
        }
    }
}

/// Reusable atomic content unit distilled from world literature & lived human trades.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LiteraryAtomicUnit {
    pub id: &'static str,
    pub domain: LiteraryDomain,
    pub literary_lineage: &'static str,
    pub vocation_role: &'static str,
    pub anchor_space: &'static str,
    pub iconic_artifact: &'static str,
    pub hs_chapter: u8,
    pub isic_code: char,
    pub sensory_memory_cue: &'static str,
    pub existential_tension: &'static str,
    pub turning_point_scene: &'static str,
}

/// Canonical catalog of 15 reusable multi-domain literary/biopic atomic content units.
pub const LITERARY_ATOMIC_CATALOG: [LiteraryAtomicUnit; 15] = [
    // 1. GuildAtelier (3 units)
    LiteraryAtomicUnit {
        id: "atelier.letterpress_broadsheet",
        domain: LiteraryDomain::GuildAtelier,
        literary_lineage: "Balzac (Lost Illusions) / Gutenberg Craft",
        vocation_role: "Master Letterpress Printer",
        anchor_space: "Timber Loft Printing Press",
        iconic_artifact: "Cast-Iron Platen Press & Lead Type Case",
        hs_chapter: 49,
        isic_code: 'C',
        sensory_memory_cue: "linseed_ink_and_warm_rag_paper",
        existential_tension: "Independent editorial truth vs syndicate buyout",
        turning_point_scene: "Printing the midnight civic edition before dawn delivery",
    },
    LiteraryAtomicUnit {
        id: "atelier.acoustic_luthier",
        domain: LiteraryDomain::GuildAtelier,
        literary_lineage: "Jiro / Cremona Guild / Never Too Small",
        vocation_role: "Violin & Cello Luthier",
        anchor_space: "Spruce-Shaving Acoustic Workshop",
        iconic_artifact: "Seasoned Alpine Spruce Soundboard & Amber Varnish",
        hs_chapter: 92,
        isic_code: 'C',
        sensory_memory_cue: "pine_rosin_and_cedar_shavings",
        existential_tension: "Decades of silent patience vs instant mass production",
        turning_point_scene: "First bow draw testing harmonic resonance in quiet dusk",
    },
    LiteraryAtomicUnit {
        id: "atelier.horology_bench",
        domain: LiteraryDomain::GuildAtelier,
        literary_lineage: "Swiss Jura Guilds / Zola",
        vocation_role: "Mechanical Horologist",
        anchor_space: "Skylit Corner Watchmaker Bench",
        iconic_artifact: "Brass Escapement Chronometer & Loupe",
        hs_chapter: 91,
        isic_code: 'S',
        sensory_memory_cue: "brass_oil_and_rhythmic_escapement",
        existential_tension: "Preserving heirloom mechanical time in a disposable city",
        turning_point_scene: "Restoring a grandfather pocket watch for a retiring railman",
    },
    // 2. TransitOdyssey (3 units)
    LiteraryAtomicUnit {
        id: "transit.night_express_engineer",
        domain: LiteraryDomain::TransitOdyssey,
        literary_lineage: "Miyazawa (Galactic Railroad) / Zola (La Bete Humaine)",
        vocation_role: "Regional Express Locomotive Engineer",
        anchor_space: "Grand Central Union Terminal Concourse",
        iconic_artifact: "Split-Flap Timetable Ledger & Brass Whistle",
        hs_chapter: 86,
        isic_code: 'H',
        sensory_memory_cue: "rain_on_steel_rails_and_ozone",
        existential_tension: "Keeping schedule discipline through winter storm detours",
        turning_point_scene: "Guiding the last midnight express safely across the cable bridge",
    },
    LiteraryAtomicUnit {
        id: "transit.mist_ferry_captain",
        domain: LiteraryDomain::TransitOdyssey,
        literary_lineage: "Conrad / Melville / Harbor Chronicles",
        vocation_role: "River & Coastal Ferry Captain",
        anchor_space: "Timber Harbor Ferry Wheelhouse",
        iconic_artifact: "Brass Binnacle Compass & Foghorn Logbook",
        hs_chapter: 89,
        isic_code: 'H',
        sensory_memory_cue: "cold_river_spray_and_diesel_warmth",
        existential_tension: "Solitary watchfulness vs welcoming tired daily commuters",
        turning_point_scene: "Crossing dense dawn fog guided by shoreline beacon lanterns",
    },
    LiteraryAtomicUnit {
        id: "transit.station_waiting_hall",
        domain: LiteraryDomain::TransitOdyssey,
        literary_lineage: "Wes Anderson (Darjeeling) / Brief Encounter",
        vocation_role: "Union Terminal Stationmaster",
        anchor_space: "Beaux-Arts Ticket Hall & Refreshment Counter",
        iconic_artifact: "Punched Regional Rail Pass & Station Coffee Cup",
        hs_chapter: 22,
        isic_code: 'I',
        sensory_memory_cue: "espresso_steam_under_vaulted_glass",
        existential_tension: "Transient strangers crossing paths for ten luminous minutes",
        turning_point_scene: "Reuniting a lost heirloom suitcase before the 18:40 departure",
    },
    // 3. CivicSalonAndPress (3 units)
    LiteraryAtomicUnit {
        id: "civic.archive_librarian",
        domain: LiteraryDomain::CivicSalonAndPress,
        literary_lineage: "Borges / Umberto Eco / Civic Commons",
        vocation_role: "Municipal Head Archivist",
        anchor_space: "Oak-Gallery Civic Reading Room",
        iconic_artifact: "Illuminated Regional Cartography Folio",
        hs_chapter: 49,
        isic_code: 'R',
        sensory_memory_cue: "old_linen_bindings_and_beeswax",
        existential_tension: "Guarding collective memory vs municipal budget cuts",
        turning_point_scene: "Uncovering a 1913 watershed deed saving the commons plaza",
    },
    LiteraryAtomicUnit {
        id: "civic.night_dispatch_clerk",
        domain: LiteraryDomain::CivicSalonAndPress,
        literary_lineage: "Kafka / Foucault (Panopticon & Care of the Self)",
        vocation_role: "Night-Shift Municipal Dispatcher",
        anchor_space: "Fluorescent Transit Control & Civic Desk",
        iconic_artifact: "Stamped Ledger Manifesto & Thermos of Tea",
        hs_chapter: 48,
        isic_code: 'O',
        sensory_memory_cue: "fluorescent_hum_and_cedar_steam_escape",
        existential_tension: "Panoptic institutional burnout vs reclaiming Care of the Self",
        turning_point_scene: "Choosing the alpine thermal bath on Sunday to restore Conatus",
    },
    LiteraryAtomicUnit {
        id: "civic.salon_jazz_host",
        domain: LiteraryDomain::CivicSalonAndPress,
        literary_lineage: "Baldwin / Sontag (Camp & Sensory Erotics)",
        vocation_role: "Vinyl Listening Salon Curator",
        anchor_space: "Midnight Vinyl & Espresso Lounge",
        iconic_artifact: "Tube Amplifier & First-Pressing Jazz Vinyl",
        hs_chapter: 85,
        isic_code: 'R',
        sensory_memory_cue: "neon_velvet_jazz_and_cardamom_smoke",
        existential_tension: "Playful aesthetic refuge vs rigid urban utility norms",
        turning_point_scene: "Spinning a rare live quartet recording during a citywide rainstorm",
    },
    // 4. EcologicalPilgrimage (3 units)
    LiteraryAtomicUnit {
        id: "eco.alpine_glaciologist",
        domain: LiteraryDomain::EcologicalPilgrimage,
        literary_lineage: "Humboldt / Mountain Monasticism",
        vocation_role: "Alpine Ice-Core & Curing Naturalist",
        anchor_space: "Glacier Ice-Cellar & Field Station",
        iconic_artifact: "Brass Core Drill & Pink Melt-Lotus Salt Crystal",
        hs_chapter: 25,
        isic_code: 'M',
        sensory_memory_cue: "glacier_wind_and_pine_resin",
        existential_tension: "Documenting retreating ice strata while preserving mountain larder",
        turning_point_scene: "Mapping a century-old glacial melt vein feeding the valley river",
    },
    LiteraryAtomicUnit {
        id: "eco.botanical_apothecary",
        domain: LiteraryDomain::EcologicalPilgrimage,
        literary_lineage: "Thoreau / Powers (The Overstory) / Miyazaki",
        vocation_role: "Botanical Forager & Seed Archivist",
        anchor_space: "Glasshouse Herbarium & Spice Apothecary",
        iconic_artifact: "Pressed Herbarium Specimen & Heirloom Seed Jars",
        hs_chapter: 12,
        isic_code: 'A',
        sensory_memory_cue: "crushed_thyme_and_wet_loam",
        existential_tension: "Biodiversity stewardship vs monoculture commodity pricing",
        turning_point_scene: "Propagating seven heritage alpine herbs across district gardens",
    },
    LiteraryAtomicUnit {
        id: "eco.geothermal_mineralogist",
        domain: LiteraryDomain::EcologicalPilgrimage,
        literary_lineage: "Verne / Deep-Time Geology",
        vocation_role: "Caldera Hydrothermal Researcher",
        anchor_space: "Volcanic Basalt Geothermal Pavilion",
        iconic_artifact: "Basalt Core Sample & Saffron Evaporation Rake",
        hs_chapter: 25,
        isic_code: 'B',
        sensory_memory_cue: "mineral_steam_and_warm_basalt",
        existential_tension: "Harnessing raw earth heat gently without scarring the caldera",
        turning_point_scene: "Balancing geothermal brine flow across three stepped salt pans",
    },
    // 5. DomesticMemoryPoetry (3 units)
    LiteraryAtomicUnit {
        id: "domestic.proustian_tea_table",
        domain: LiteraryDomain::DomesticMemoryPoetry,
        literary_lineage: "Proust (In Search of Lost Time) / Bergson (Matter and Memory)",
        vocation_role: "Neighborhood Patissier & Host",
        anchor_space: "Corner Roastery & Sunlit Pastry Window",
        iconic_artifact: "Warm Lime-Blossom Tea & Lemon Madeleine Tin",
        hs_chapter: 19,
        isic_code: 'I',
        sensory_memory_cue: "warm_butter_madeleine_and_linden_tea",
        existential_tension: "Involuntary memory resurfacing through an ordinary afternoon bite",
        turning_point_scene: "Recognizing a childhood village scent inside a bustling city cafe",
    },
    LiteraryAtomicUnit {
        id: "domestic.midnight_diner_counter",
        domain: LiteraryDomain::DomesticMemoryPoetry,
        literary_lineage: "Edward Hopper (Nighthawks) / Ozu / Midnight Diner",
        vocation_role: "Late-Night Counter Cook",
        anchor_space: "Twelve-Seat Oak Counter Diner",
        iconic_artifact: "Cast-Iron Skillet & Hand-Written Chalkboard Menu",
        hs_chapter: 73,
        isic_code: 'I',
        sensory_memory_cue: "sizzling_butter_and_wet_asphalt_neon",
        existential_tension: "Quiet sanctuary for lonely night-shift souls across class lines",
        turning_point_scene: "Cooking an off-menu broth that reconciles estranged siblings",
    },
    LiteraryAtomicUnit {
        id: "domestic.family_heirloom_supper",
        domain: LiteraryDomain::DomesticMemoryPoetry,
        literary_lineage: "Kore-eda / The Taste of Things / Hegel Anerkennung",
        vocation_role: "Multi-Generational Household Cook",
        anchor_space: "Sunlit Dining Room & Kitchen Hearth",
        iconic_artifact: "Tinned Copper Pot & Shared Ceramic Serving Platter",
        hs_chapter: 74,
        isic_code: 'T',
        sensory_memory_cue: "shared_table_and_roast_garlic_thyme",
        existential_tension: "Passing lived craft and mutual recognition to the next generation",
        turning_point_scene: "Teaching a grandchild the exact simmer cadence of Sunday supper",
    },
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SynthesizedLiteraryArc {
    pub seed: u64,
    pub primary_domain: LiteraryDomain,
    pub acts: Vec<&'static LiteraryAtomicUnit>,
}

/// Deterministically weave a 3-act cultural biopic arc combining one anchor unit from
/// `primary_domain`, one cross-domain catalyst unit, and one domestic/memory resolution unit.
pub fn synthesize_literary_arc(
    seed: u64,
    primary_domain: LiteraryDomain,
) -> SynthesizedLiteraryArc {
    let primary_pool: Vec<&'static LiteraryAtomicUnit> = LITERARY_ATOMIC_CATALOG
        .iter()
        .filter(|u| u.domain == primary_domain)
        .collect();
    let other_pool: Vec<&'static LiteraryAtomicUnit> = LITERARY_ATOMIC_CATALOG
        .iter()
        .filter(|u| u.domain != primary_domain && u.domain != LiteraryDomain::DomesticMemoryPoetry)
        .collect();
    let domestic_pool: Vec<&'static LiteraryAtomicUnit> = LITERARY_ATOMIC_CATALOG
        .iter()
        .filter(|u| u.domain == LiteraryDomain::DomesticMemoryPoetry)
        .collect();

    let h1 = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
    let h2 = seed.wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 32;
    let h3 = seed.wrapping_mul(0x94D0_49BB_1331_11EB) >> 32;

    let act1 = primary_pool[(h1 as usize) % primary_pool.len()];
    let act2 = other_pool[(h2 as usize) % other_pool.len()];
    let act3 = domestic_pool[(h3 as usize) % domestic_pool.len()];

    SynthesizedLiteraryArc {
        seed,
        primary_domain,
        acts: vec![act1, act2, act3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn literary_catalog_covers_all_five_domains_with_valid_isic_and_hs_tags() {
        let mut domains = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for unit in &LITERARY_ATOMIC_CATALOG {
            assert!(ids.insert(unit.id), "duplicate literary unit {}", unit.id);
            assert!((1..=99).contains(&unit.hs_chapter));
            assert!(('A'..='U').contains(&unit.isic_code));
            domains.insert(unit.domain);
        }
        assert_eq!(domains.len(), 5);
        for dom in LiteraryDomain::ALL {
            let arc = synthesize_literary_arc(42, dom);
            assert_eq!(arc.acts.len(), 3);
            assert_eq!(arc.acts[0].domain, dom);
            assert_eq!(arc.acts[2].domain, LiteraryDomain::DomesticMemoryPoetry);
        }
    }
}
