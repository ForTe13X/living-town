//! Building design traditions shared by the street frontage and occupied interior.
use crate::{CHUNK_SIZE, Point, config::ArchitecturalEra, regional::RegionalWorld, sample};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum DesignSchool {
    ArtsAndCrafts,
    ArtDeco,
    Bauhaus,
}

impl DesignSchool {
    pub const ALL: [Self; 3] = [Self::ArtsAndCrafts, Self::ArtDeco, Self::Bauhaus];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ArtsAndCrafts => "Arts and Crafts",
            Self::ArtDeco => "Art Deco",
            Self::Bauhaus => "Bauhaus",
        }
    }

    // Unplatted settlements and expedition outposts use the same six-chunk
    // neighbourhood on either side of a signed coordinate seam.
    pub fn at(seed: u64, address: Point) -> Self {
        let span = CHUNK_SIZE * 6;
        Self::in_district(
            seed,
            Point::new(address.x.div_euclid(span), address.y.div_euclid(span)),
            address,
        )
    }

    pub fn in_district(seed: u64, district: Point, address: Point) -> Self {
        let school = (sample(seed, 0x8e45_77e9, district.x, district.y) % 3) as usize;
        let variation = sample(seed, 0x8e45_77ea, address.x, address.y) % 8;
        Self::ALL[(school
            + match variation {
                0 => 1,
                1 => 2,
                _ => 0,
            })
            % 3]
    }
}

impl RegionalWorld {
    pub fn design_school_at(&self, address: Point) -> DesignSchool {
        self.urban_district_at(address)
            .map(|d| d.id)
            .or_else(|| self.settlement_tract_at(address).map(|t| t.id))
            .map_or_else(
                || DesignSchool::at(self.seed(), address),
                |anchor| DesignSchool::in_district(self.seed(), anchor, address),
            )
    }

    pub fn architectural_era_at(&self, address: Point) -> ArchitecturalEra {
        let roll = sample(
            self.seed(),
            0x51c8_2025,
            address.x.div_euclid(96),
            address.y.div_euclid(96),
        );
        let local = sample(self.seed(), 0x51c8_2026, address.x, address.y);
        let idx = ((roll + (local & 1)) % 4) as usize;
        ArchitecturalEra::ALL[idx]
    }
}

/// Curated cultural and historical architectural genres layered over `NonGridBuilding`
/// footprints and Ring-2 distant massing (Report 15 Phase 1). Legacy `v215` callers continue
/// to read the original 3-variant [`DesignSchool`] untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum ArchitecturalGenre {
    ArtsAndCrafts,
    ArtDeco,
    BauhausModern,
    PrairieChicago,
    IndustrialHeritage,
    BeauxArtsHaussmann,
    NordicTimberBrick,
    MachiyaTimber,
    JapaneseMinimalConcrete,
    MassTimberContemporary,
}

impl ArchitecturalGenre {
    pub const ALL: [Self; 10] = [
        Self::ArtsAndCrafts,
        Self::ArtDeco,
        Self::BauhausModern,
        Self::PrairieChicago,
        Self::IndustrialHeritage,
        Self::BeauxArtsHaussmann,
        Self::NordicTimberBrick,
        Self::MachiyaTimber,
        Self::JapaneseMinimalConcrete,
        Self::MassTimberContemporary,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ArtsAndCrafts => "Arts and Crafts",
            Self::ArtDeco => "Art Deco",
            Self::BauhausModern => "Bauhaus Modern",
            Self::PrairieChicago => "Prairie Chicago",
            Self::IndustrialHeritage => "Industrial Heritage",
            Self::BeauxArtsHaussmann => "Beaux-Arts Haussmann",
            Self::NordicTimberBrick => "Nordic Timber & Brick",
            Self::MachiyaTimber => "Machiya Timber",
            Self::JapaneseMinimalConcrete => "Japanese Minimal Concrete",
            Self::MassTimberContemporary => "Mass-Timber Contemporary",
        }
    }

    pub const fn roof_grammar(self) -> RoofGrammar {
        match self {
            Self::ArtsAndCrafts => RoofGrammar::Gable,
            Self::ArtDeco => RoofGrammar::SteppedDeco,
            Self::BauhausModern => RoofGrammar::FlatCantilever,
            Self::PrairieChicago => RoofGrammar::LowHip,
            Self::IndustrialHeritage => RoofGrammar::Sawtooth,
            Self::BeauxArtsHaussmann => RoofGrammar::Mansard,
            Self::NordicTimberBrick => RoofGrammar::StandingSeamGable,
            Self::MachiyaTimber => RoofGrammar::MachiyaEave,
            Self::JapaneseMinimalConcrete => RoofGrammar::MinimalMonolith,
            Self::MassTimberContemporary => RoofGrammar::GreenTerrace,
        }
    }
}

/// Construction cohort decoupled from weathering [`BuildingIdentity::patina`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum BuiltEpoch {
    Pre1900,
    Interwar1920,
    MidCentury1960,
    LateModern1995,
    Contemporary2020,
}

/// Contiguous cultural/historical district overlay shared across nearby town blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Default)]
pub enum CultureEnclave {
    #[default]
    None,
    EastAsianQuarter,
    ContinentalBoulevard,
    NordicHarbor,
    IndustrialArts,
}

impl CultureEnclave {
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Mixed Regional",
            Self::EastAsianQuarter => "East Asian Craft Quarter",
            Self::ContinentalBoulevard => "Continental Boulevard",
            Self::NordicHarbor => "Nordic Harbor Quarter",
            Self::IndustrialArts => "Industrial Arts District",
        }
    }
}

/// Roofline silhouette rule paired with each [`ArchitecturalGenre`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum RoofGrammar {
    Gable,
    SteppedDeco,
    FlatCantilever,
    LowHip,
    Sawtooth,
    Mansard,
    StandingSeamGable,
    MachiyaEave,
    MinimalMonolith,
    GreenTerrace,
}

/// Deterministic architectural identity attached in memory to every `NonGridBuilding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BuildingIdentity {
    pub genre: ArchitecturalGenre,
    pub epoch: BuiltEpoch,
    pub enclave: CultureEnclave,
    pub adaptive_reuse: bool,
    pub palette_idx: u8,
    pub patina: u8,
    pub block_datum_cm: u16,
}

/// Resolve coherent historical stratigraphy, contiguous cultural enclave, block datum line,
/// and controlled contemporary infill without mutating any frozen `v215` atlas data.
#[allow(clippy::too_many_arguments)]
pub fn resolve_non_grid_identity(
    seed: u64,
    town_center: Point,
    town_radius_m: i32,
    settlement_id: u32,
    block_id: usize,
    block_center: Point,
    parcel_id: usize,
    parcel_center: Point,
    is_residential: bool,
    is_civic: bool,
) -> BuildingIdentity {
    resolve_non_grid_identity_inner(
        seed,
        town_center,
        town_radius_m,
        settlement_id,
        block_id,
        block_center,
        parcel_id,
        parcel_center,
        is_residential,
        is_civic,
        false,
    )
}

/// Report 16 `v8b` variant replacing axis-aligned quadrant borders with smooth domain-warped
/// Voronoi enclave patches and higher staggered infill entropy (`H >= 1.05 bits` in `T4–T6`).
#[allow(clippy::too_many_arguments)]
pub fn resolve_non_grid_identity_warped(
    seed: u64,
    town_center: Point,
    town_radius_m: i32,
    settlement_id: u32,
    block_id: usize,
    block_center: Point,
    parcel_id: usize,
    parcel_center: Point,
    is_residential: bool,
    is_civic: bool,
) -> BuildingIdentity {
    resolve_non_grid_identity_inner(
        seed,
        town_center,
        town_radius_m,
        settlement_id,
        block_id,
        block_center,
        parcel_id,
        parcel_center,
        is_residential,
        is_civic,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_non_grid_identity_inner(
    seed: u64,
    town_center: Point,
    town_radius_m: i32,
    settlement_id: u32,
    block_id: usize,
    block_center: Point,
    parcel_id: usize,
    parcel_center: Point,
    is_residential: bool,
    is_civic: bool,
    warped_voronoi: bool,
) -> BuildingIdentity {
    let radius = f64::from(town_radius_m.max(48));
    let dx = f64::from(block_center.x - town_center.x);
    let dz = f64::from(block_center.y - town_center.y);
    let warp_h = sample(
        seed,
        0x4a71_c901,
        block_center.x.div_euclid(64),
        block_center.y.div_euclid(64),
    );
    let warp = ((warp_h & 0xff) as f64 / 255.0 - 0.5) * 0.24;
    let r_norm = (dx.hypot(dz) / radius + warp).clamp(0.0, 1.4);

    let sid = settlement_id as i32;
    let bid = block_id as i32;
    let pid = parcel_id as i32;
    let region_roll = sample(seed, 0x4a71_c902, sid, 0) % 4;
    let block_roll = sample(seed, 0x4a71_c903, sid, bid);
    let lot_roll = sample(
        seed,
        0x4a71_c904,
        parcel_center.x ^ (pid * 31),
        parcel_center.y,
    );
    let infill_pct = (lot_roll >> 12) % 100;

    let enclave = if warped_voronoi {
        // 5 domain-warped organic Voronoi seeds — eliminates artificial straight quadrant borders.
        let wx = dx
            + (dz * 0.011 + (sid as f64) * 0.7).sin() * radius.min(480.0) * 0.16
            + ((dx - dz) * 0.007).cos() * 42.0;
        let wz = dz
            + (dx * 0.011 + (sid as f64) * 1.3).cos() * radius.min(480.0) * 0.16
            + ((dx + dz) * 0.007).sin() * 42.0;
        let orbit = radius.clamp(96.0, 420.0) * 0.44;
        let base_ang = ((sample(seed, 0x4a71_c905, sid, 31) % 360) as f64).to_radians();
        let kinds = [
            CultureEnclave::EastAsianQuarter,
            CultureEnclave::ContinentalBoulevard,
            CultureEnclave::NordicHarbor,
            CultureEnclave::IndustrialArts,
            CultureEnclave::None,
        ];
        let mut best_k = CultureEnclave::None;
        let mut best_d2 = f64::INFINITY;
        for (ki, &kind) in kinds.iter().enumerate() {
            let h_seed = sample(seed, 0x4a71_c909, sid, ki as i32);
            let ang = base_ang
                + (ki as f64) * (std::f64::consts::TAU / 5.0)
                + (((h_seed & 0xff) as f64 / 255.0) - 0.5) * 0.45;
            let rad = if ki == 4 {
                orbit * 0.18
            } else {
                orbit * (0.76 + (((h_seed >> 8) & 0xff) as f64 / 255.0) * 0.48)
            };
            let sx = rad * ang.cos();
            let sz = rad * ang.sin();
            let d2 = (wx - sx) * (wx - sx) + (wz - sz) * (wz - sz);
            if d2 < best_d2 {
                best_d2 = d2;
                best_k = kind;
            }
        }
        if r_norm <= 1.25 {
            best_k
        } else {
            CultureEnclave::None
        }
    } else {
        // Legacy contiguous quadrant-anchored enclave quarters (`v7k` determinism).
        let sector = ((dz >= 0.0) as u64) * 2 + ((dx >= 0.0) as u64);
        let enclave_seed = (sample(seed, 0x4a71_c905, sid, 17) + sector) % 5;
        if r_norm <= 1.05 {
            match enclave_seed {
                0 => CultureEnclave::EastAsianQuarter,
                1 => CultureEnclave::ContinentalBoulevard,
                2 => CultureEnclave::NordicHarbor,
                3 => CultureEnclave::IndustrialArts,
                _ => CultureEnclave::None,
            }
        } else {
            CultureEnclave::None
        }
    };

    let base_epoch = if warped_voronoi {
        // Stratified urban mix guaranteeing healthy Jane Jacobs aged-building entropy (`H >= 1.05`).
        match (block_roll.wrapping_add(pid as u64 % 5)) % 5 {
            0 if r_norm < 0.85 => BuiltEpoch::Pre1900,
            1 => BuiltEpoch::Interwar1920,
            2 => BuiltEpoch::MidCentury1960,
            3 => BuiltEpoch::LateModern1995,
            _ => BuiltEpoch::Contemporary2020,
        }
    } else if r_norm < 0.36 {
        if (block_roll & 1) == 0 {
            BuiltEpoch::Pre1900
        } else {
            BuiltEpoch::Interwar1920
        }
    } else if r_norm < 0.72 {
        if (block_roll & 1) == 0 {
            BuiltEpoch::Interwar1920
        } else {
            BuiltEpoch::MidCentury1960
        }
    } else if (block_roll & 1) == 0 {
        BuiltEpoch::LateModern1995
    } else {
        BuiltEpoch::Contemporary2020
    };
    let is_infill = if warped_voronoi {
        r_norm < 0.90 && infill_pct < 18
    } else {
        r_norm < 0.78 && infill_pct < 11
    };
    let epoch = if is_infill {
        BuiltEpoch::Contemporary2020
    } else {
        base_epoch
    };

    // Modal district genre (55-65%) + cohort sibling + controlled contemporary infill so each
    // block reads architecturally intentional rather than clone-uniform or chaotic soup.
    let cohort: [ArchitecturalGenre; 3] = match enclave {
        CultureEnclave::EastAsianQuarter if is_residential => [
            ArchitecturalGenre::MachiyaTimber,
            ArchitecturalGenre::NordicTimberBrick,
            ArchitecturalGenre::JapaneseMinimalConcrete,
        ],
        CultureEnclave::EastAsianQuarter => [
            ArchitecturalGenre::MachiyaTimber,
            ArchitecturalGenre::JapaneseMinimalConcrete,
            ArchitecturalGenre::MassTimberContemporary,
        ],
        CultureEnclave::ContinentalBoulevard if is_civic => [
            ArchitecturalGenre::BeauxArtsHaussmann,
            ArchitecturalGenre::ArtDeco,
            ArchitecturalGenre::MassTimberContemporary,
        ],
        CultureEnclave::ContinentalBoulevard if is_residential => [
            ArchitecturalGenre::BeauxArtsHaussmann,
            ArchitecturalGenre::ArtsAndCrafts,
            ArchitecturalGenre::PrairieChicago,
        ],
        CultureEnclave::ContinentalBoulevard => [
            ArchitecturalGenre::BeauxArtsHaussmann,
            ArchitecturalGenre::ArtDeco,
            ArchitecturalGenre::PrairieChicago,
        ],
        CultureEnclave::NordicHarbor if is_residential => [
            ArchitecturalGenre::NordicTimberBrick,
            ArchitecturalGenre::ArtsAndCrafts,
            ArchitecturalGenre::PrairieChicago,
        ],
        CultureEnclave::NordicHarbor => [
            ArchitecturalGenre::BeauxArtsHaussmann,
            ArchitecturalGenre::NordicTimberBrick,
            ArchitecturalGenre::ArtDeco,
        ],
        CultureEnclave::IndustrialArts if is_residential => [
            ArchitecturalGenre::PrairieChicago,
            ArchitecturalGenre::NordicTimberBrick,
            ArchitecturalGenre::IndustrialHeritage,
        ],
        CultureEnclave::IndustrialArts => [
            ArchitecturalGenre::IndustrialHeritage,
            ArchitecturalGenre::ArtDeco,
            ArchitecturalGenre::BauhausModern,
        ],
        CultureEnclave::None => match (region_roll, is_residential, is_civic) {
            (_, _, true) => [
                ArchitecturalGenre::ArtDeco,
                ArchitecturalGenre::BeauxArtsHaussmann,
                ArchitecturalGenre::PrairieChicago,
            ],
            (0, true, false) => [
                ArchitecturalGenre::PrairieChicago,
                ArchitecturalGenre::ArtsAndCrafts,
                ArchitecturalGenre::NordicTimberBrick,
            ],
            (1, true, false) => [
                ArchitecturalGenre::NordicTimberBrick,
                ArchitecturalGenre::MachiyaTimber,
                ArchitecturalGenre::ArtsAndCrafts,
            ],
            (2, true, false) => [
                ArchitecturalGenre::ArtsAndCrafts,
                ArchitecturalGenre::PrairieChicago,
                ArchitecturalGenre::BeauxArtsHaussmann,
            ],
            (_, true, false) => [
                ArchitecturalGenre::MachiyaTimber,
                ArchitecturalGenre::NordicTimberBrick,
                ArchitecturalGenre::JapaneseMinimalConcrete,
            ],
            (0 | 2, false, false) => [
                ArchitecturalGenre::ArtDeco,
                ArchitecturalGenre::PrairieChicago,
                ArchitecturalGenre::IndustrialHeritage,
            ],
            _ => [
                ArchitecturalGenre::BauhausModern,
                ArchitecturalGenre::MassTimberContemporary,
                ArchitecturalGenre::BeauxArtsHaussmann,
            ],
        },
    };

    let genre = if is_infill {
        match (lot_roll >> 20) % 3 {
            0 => ArchitecturalGenre::MassTimberContemporary,
            1 => ArchitecturalGenre::JapaneseMinimalConcrete,
            _ => ArchitecturalGenre::NordicTimberBrick,
        }
    } else {
        match lot_roll % 10 {
            0..=3 => cohort[0],
            4..=6 => cohort[1],
            7..=8 => cohort[2],
            _ => {
                ArchitecturalGenre::ALL[((lot_roll >> 16) as usize) % ArchitecturalGenre::ALL.len()]
            }
        }
    };

    let adaptive_reuse = !is_residential
        && matches!(
            genre,
            ArchitecturalGenre::IndustrialHeritage | ArchitecturalGenre::BeauxArtsHaussmann
        )
        && (lot_roll >> 24).is_multiple_of(4);
    let palette_idx = ((lot_roll >> 4) % 3) as u8;
    let base_patina: u8 = match epoch {
        BuiltEpoch::Pre1900 => 48,
        BuiltEpoch::Interwar1920 => 36,
        BuiltEpoch::MidCentury1960 => 28,
        BuiltEpoch::LateModern1995 => 18,
        BuiltEpoch::Contemporary2020 => 8,
    };
    let patina_jitter = ((lot_roll >> 8) % 21) as i16 - 10;
    let patina = if adaptive_reuse {
        16
    } else {
        (i16::from(base_patina) + patina_jitter).clamp(4, 78) as u8
    };
    // Shared per-block storey datum (2.78 m .. 3.04 m) keeps party-wall neighbors harmonious.
    let block_datum_cm = 278 + ((block_roll >> 16) % 27) as u16;

    BuildingIdentity {
        genre,
        epoch,
        enclave,
        adaptive_reuse,
        palette_idx,
        patina,
        block_datum_cm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn non_grid_stratigraphy_preserves_block_coherence_and_diversity() {
        let center = Point::new(1000, 1000);
        let mut counts = std::collections::BTreeMap::new();
        let mut datum_ref = None;
        for pid in 0..48 {
            let p = Point::new(1010 + (pid % 8) * 10, 1010 + (pid / 8) * 10);
            let id = resolve_non_grid_identity(
                42,
                center,
                240,
                1,
                0,
                Point::new(1040, 1030),
                pid as usize,
                p,
                pid % 2 == 0,
                pid % 12 == 0,
            );
            assert_eq!(
                id,
                resolve_non_grid_identity(
                    42,
                    center,
                    240,
                    1,
                    0,
                    Point::new(1040, 1030),
                    pid as usize,
                    p,
                    pid % 2 == 0,
                    pid % 12 == 0
                )
            );
            if let Some(d) = datum_ref {
                assert_eq!(d, id.block_datum_cm, "block must share datum rhythm");
            } else {
                datum_ref = Some(id.block_datum_cm);
            }
            *counts.entry(id.genre).or_insert(0usize) += 1;
        }
        assert!(
            counts.len() >= 3 && counts.len() <= 8,
            "expected cohesive diversity, got {counts:?}"
        );
    }

    #[test]
    fn districts_unify_neighbouring_addresses_while_preserving_local_variation() {
        let mut dominant = [0; 3];
        for seed in 0..64 {
            let anchor = Point::new(-312, 65);
            let mut counts = [0; 3];
            for i in 0..180 {
                let p = Point::new(-1_000 + i, 95);
                let design = DesignSchool::in_district(seed, anchor, p);
                counts[design as usize] += 1;
                assert_eq!(design, DesignSchool::in_district(seed, anchor, p));
            }
            let winner = (0..3).max_by_key(|i| counts[*i]).unwrap();
            dominant[winner] += 1;
            assert!(counts[winner] > 95 && counts.iter().all(|n| *n > 4));
        }
        assert!(dominant.iter().all(|n| *n > 7));
    }
}
