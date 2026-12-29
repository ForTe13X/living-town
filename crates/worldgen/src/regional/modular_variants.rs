//! Report 17 Phase `v9a`: plug-and-play, 4-axis modular building typology variations
//! (`BuildingTypology` × `TierSpec` × `ThemeSpec` × `ModuleSpec[]`) loaded from declarative RON
//! extension packs (`assets/worldgen/extensions/core/{pack,tiers,themes,modules}.ron` plus runtime
//! overlay strings/packs for zero-recompile / zero-enum-churn extensibility).
//!
//! Strictly inactive when `WorldFeatures::modular_variants_v1 == false` (default on generator
//! versions `<= 400`), preserving byte-exact frozen `v215` atlas determinism (`3717faedb8f96c1d`).

mod washroom;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, FixtureKind, FixtureSlot, Point,
    PropSlot, RoomKind, Terrain, Tile,
    region::SettlementKind,
    storeys::{
        BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
        StairFlight, StoreyPosition,
    },
};

use super::{EconomicBase, RegionalWorld, TransectZone, bid_rent_value};

const CORE_PACK_RON: &str = include_str!("../../../../assets/worldgen/extensions/core/pack.ron");
const CORE_TIERS_RON: &str = include_str!("../../../../assets/worldgen/extensions/core/tiers.ron");
const CORE_THEMES_RON: &str =
    include_str!("../../../../assets/worldgen/extensions/core/themes.ron");
const CORE_MODULES_RON: &str =
    include_str!("../../../../assets/worldgen/extensions/core/modules.ron");

/// Coarse immutable host behavior categories (Report 17 §2.1).
/// New cuisines, hotel styles, and nightlife formats are data packs — never new Rust variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum BuildingTypology {
    Dining,
    Lodging,
    Nightlife,
    CafeBakery,
    Retail,
    Civic,
    Residential,
    Industrial,
    Transit,
}

impl BuildingTypology {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Dining => "dining",
            Self::Lodging => "lodging",
            Self::Nightlife => "nightlife",
            Self::CafeBakery => "cafe_bakery",
            Self::Retail => "retail",
            Self::Civic => "civic",
            Self::Residential => "residential",
            Self::Industrial => "industrial",
            Self::Transit => "transit",
        }
    }

    pub const fn building_kind(self) -> BuildingKind {
        match self {
            Self::Dining | Self::CafeBakery | Self::Retail => BuildingKind::Shop,
            Self::Lodging => BuildingKind::Hotel,
            Self::Nightlife | Self::Civic | Self::Transit => BuildingKind::Civic,
            Self::Residential => BuildingKind::House,
            Self::Industrial => BuildingKind::Workshop,
        }
    }
}

/// Parametric outer structural massing grammar consumed by the single shared renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShellKind {
    MobileChassis,
    KioskPavilion,
    FlatStorefront,
    HippedCottage,
    GabledBrick,
    MotorLodgeGallery,
    MansionVilla,
    CourtyardResort,
    SetbackTower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AwningStyle {
    None,
    Striped,
    SolidValance,
    CanopyMarquee,
    LanternRow,
    NeonBlade,
    PorteCochere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum ModuleSlotKind {
    CoreService,
    PrimaryFloor,
    StageOrFocal,
    FrontageApron,
    WingOrCourt,
    VerticalCore,
    RoofCrown,
}

/// Composable procedural module painter primitives shared across all extension packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModulePainterKind {
    ServingHatchTruck,
    OpenGrillBar,
    WoodFiredOvenBar,
    ChefsPassKitchen,
    WineCellarWall,
    BanquetteBooths,
    LinenDiningRounds,
    PicnicApron,
    PatioBistroSets,
    MotelOfficeAndGallery,
    GrandReceptionAtrium,
    SkyLobbyConcierge,
    GrandStairAndLiftCore,
    DrawingRoomFireplace,
    PoolCourtyardDeck,
    DraftAndBottleBar,
    JazzStagePiano,
    CabaretProscenium,
    DjBoothDanceFloor,
    VipLoungeBooths,
}

/// Optional PBR material surface override declared directly inside RON extension packs (`v21`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VariantSurfaceHint {
    #[default]
    Auto,
    Brick,
    Limestone,
    Limewash,
    DressedStone,
    Slate,
    Oak,
    Terrazzo,
    Concrete,
    Steel,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantPalette {
    pub wall_primary: (f32, f32, f32),
    pub wall_trim: (f32, f32, f32),
    pub roof: (f32, f32, f32),
    pub awning_a: (f32, f32, f32),
    pub awning_b: (f32, f32, f32),
    pub floor: (f32, f32, f32),
    pub accent: (f32, f32, f32),
    pub seat_upholstery: (f32, f32, f32),
    pub sign_bg: (f32, f32, f32),
    pub sign_ink: (f32, f32, f32),
    pub window_glow: (f32, f32, f32),
    #[serde(default)]
    pub wall_surface: VariantSurfaceHint,
    #[serde(default)]
    pub floor_surface: VariantSurfaceHint,
    #[serde(default)]
    pub roof_surface: VariantSurfaceHint,
    #[serde(default)]
    pub trim_surface: VariantSurfaceHint,
}

impl VariantPalette {
    fn all_rgb(self) -> [(f32, f32, f32); 11] {
        [
            self.wall_primary,
            self.wall_trim,
            self.roof,
            self.awning_a,
            self.awning_b,
            self.floor,
            self.accent,
            self.seat_upholstery,
            self.sign_bg,
            self.sign_ink,
            self.window_glow,
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleFixtureBinding {
    pub model: String,
    pub local_xz: (f32, f32),
    pub support_y: f32,
    pub yaw_deg: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionPackManifest {
    pub schema_version: u32,
    pub pack_id: String,
    pub display_name: String,
    pub version: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub tiers_files: Vec<String>,
    #[serde(default)]
    pub themes_files: Vec<String>,
    #[serde(default)]
    pub modules_files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TierSpec {
    pub id: String,
    pub label: String,
    pub typology: BuildingTypology,
    pub shell: ShellKind,
    pub footprint_m: (i32, i32),
    pub storeys: (u8, u8),
    pub price_tier: u8,
    pub capacity: u16,
    pub transects: Vec<String>,
    pub requires_road_edge: bool,
    pub requires_waterfront: bool,
    pub is_mobile: bool,
    pub open_window_min: (u16, u16),
    pub required_slots: Vec<ModuleSlotKind>,
    #[serde(default)]
    pub optional_slots: Vec<ModuleSlotKind>,
    #[serde(default)]
    pub required_module_tags: Vec<String>,
    #[serde(default)]
    pub granted_traits: Vec<String>,
    pub base_weight: f32,
}

impl TierSpec {
    pub fn allows_transect(&self, t: TransectZone) -> bool {
        let code = match t {
            TransectZone::T1Natural => "T1",
            TransectZone::T2Rural => "T2",
            TransectZone::T3SubUrban => "T3",
            TransectZone::T4GeneralUrban => "T4",
            TransectZone::T5UrbanCenter => "T5",
            TransectZone::T6UrbanCore => "T6",
        };
        self.transects.is_empty() || self.transects.iter().any(|x| x == code)
    }

    pub fn is_open_at(&self, minute_of_day: u16) -> bool {
        let (open, close) = self.open_window_min;
        if open == 0 && close >= 1_440 {
            return true;
        }
        let m = minute_of_day % 1_440;
        if open <= close {
            m >= open && m < close
        } else {
            m >= open || m < close
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeSpec {
    pub id: String,
    pub display_name: String,
    pub typologies: Vec<BuildingTypology>,
    #[serde(default)]
    pub tier_whitelist: Vec<String>,
    #[serde(default)]
    pub enclave_tags: Vec<u8>,
    #[serde(default)]
    pub economic_bias: Vec<(EconomicBase, f32)>,
    pub palette: VariantPalette,
    pub awning: AwningStyle,
    #[serde(default)]
    pub preferred_modules: Vec<String>,
    #[serde(default)]
    pub menu_tags: Vec<String>,
    pub ambience_cue: String,
    pub light_warmth: f32,
    #[serde(default)]
    pub granted_traits: Vec<String>,
}

impl ThemeSpec {
    pub fn matches_tier(&self, tier: &TierSpec) -> bool {
        self.typologies.contains(&tier.typology)
            && (self.tier_whitelist.is_empty() || self.tier_whitelist.iter().any(|t| t == &tier.id))
    }

    pub fn economic_multiplier(&self, base: EconomicBase) -> f32 {
        self.economic_bias
            .iter()
            .find_map(|&(b, mult)| (b == base).then_some(mult))
            .unwrap_or(1.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleSpec {
    pub id: String,
    pub slot: ModuleSlotKind,
    pub min_footprint_m: (f32, f32),
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub incompatible_tags: Vec<String>,
    pub painter: ModulePainterKind,
    #[serde(default)]
    pub fixture_bindings: Vec<ModuleFixtureBinding>,
    #[serde(default)]
    pub granted_traits: Vec<String>,
    pub capacity_bonus: u16,
    pub lumens_bonus: f32,
}

impl ModuleSpec {
    pub fn fits_tier(&self, tier: &TierSpec) -> bool {
        f32::from(tier.footprint_m.0 as i16) >= self.min_footprint_m.0
            && f32::from(tier.footprint_m.1 as i16) >= self.min_footprint_m.1
    }
}

/// Raw pack text slice bundle accepted by [`VariantRegistry::apply_overlay_strs`].
#[derive(Clone, Copy, Debug)]
pub struct RawExtensionPack<'a> {
    pub manifest_ron: &'a str,
    pub tiers_ron: &'a str,
    pub themes_ron: &'a str,
    pub modules_ron: &'a str,
}

/// Known Report 12 `SpaceTraits` names accepted inside RON packs (bits `0..=39`).
const KNOWN_SPACE_TRAITS: &[&str] = &[
    "OVERHEAD_SHELTER",
    "ENCLOSED_INDOOR",
    "SEAT_SUPPORT",
    "TABLE_SUPPORT",
    "SUPINE_SUPPORT",
    "PRIVATE_ENCLOSURE",
    "EXCLUSIVE_SLOT",
    "GARMENT_STORAGE",
    "PLUMBING_HYGIENE",
    "PLUMBING_BASIN",
    "PLUMBING_TOILET",
    "COOKING_HEAT",
    "COLD_STORAGE",
    "HOME_DWELLING",
    "WORKPLACE_ZONE",
    "PUBLIC_ZONE",
    "RESTRICTED_STAFF",
    "QUIET_NORM",
    "VEHICLE_CABIN",
    "POWERED",
    "WATER_ACTIVE",
    "FORMAL_VENUE",
    "ATHLETIC_VENUE",
    "SANITARY_HAZARD",
    "THIRD_PLACE",
    "CIVIC_COMMONS",
    "TRANSIT_WAIT",
    "SCHOOL_ZONE",
    "CO_DINING",
    "QUIET_RESIDENTIAL",
    "LIVE_MUSIC",
    "STAGE_VIEW",
    "DANCE_FLOOR",
    "DRIVE_THRU",
    "MOBILE_VENDOR",
    "OUTDOOR_PATIO",
    "POOL_SPA",
    "VALET_ARRIVAL",
    "LATE_NIGHT",
    "DRESS_SMART",
];

/// Merged, strictly sorted and validated plug-and-play variation registry.
#[derive(Clone, Debug, Default)]
pub struct VariantRegistry {
    pub packs: Vec<ExtensionPackManifest>,
    pub tiers: BTreeMap<String, TierSpec>,
    pub themes: BTreeMap<String, ThemeSpec>,
    pub modules: BTreeMap<String, ModuleSpec>,
}

/// Named deterministic `--visit var-<slug>` showcase definitions resolved through the shared engine.
pub const SHOWCASE_RECIPES: &[(&str, &str, &str)] = &[
    (
        "shawarma-truck",
        "dining.food_truck",
        "theme.middle_eastern",
    ),
    ("italian-bistro", "dining.bistro", "theme.italian_trattoria"),
    (
        "mexican-tacos",
        "dining.fast_food",
        "theme.mexican_taqueria",
    ),
    (
        "fine-dining",
        "dining.fine_dining",
        "theme.french_brasserie",
    ),
    (
        "budget-motel",
        "lodging.budget_motel",
        "theme.motor_lodge_retro",
    ),
    (
        "boutique-mansion",
        "lodging.boutique_mansion",
        "theme.heritage_manor",
    ),
    (
        "resort-campus",
        "lodging.resort_campus",
        "theme.coastal_resort",
    ),
    (
        "skyscraper-hotel",
        "lodging.skyscraper",
        "theme.glass_tower_lux",
    ),
    ("jazz-bar", "nightlife.jazz_bar", "theme.jazz_noir"),
    ("cabaret", "nightlife.cabaret", "theme.art_deco_cabaret"),
    ("nightclub", "nightlife.nightclub", "theme.neon_vault"),
    // Phase 6 (v21) expanded pure-data typologies (Residential, Civic/Office, Industrial, CafeBakery).
    (
        "heritage-mansion",
        "residential.mansion",
        "theme.georgian_manor",
    ),
    (
        "modern-office",
        "civic.modern_office",
        "theme.sf_glass_office",
    ),
    (
        "craft-brewery",
        "industrial.craft_brewery",
        "theme.copper_brewery",
    ),
    (
        "damascus-teahouse",
        "cafe.patisserie_roastery",
        "theme.damascus_teahouse",
    ),
];

static ACTIVE_REG: OnceLock<VariantRegistry> = OnceLock::new();

/// Install an external extension-augmented registry before regional world construction.
/// Returns `true` on first install; subsequent calls leave the process-wide registry immutable.
pub fn install_active_variant_registry(registry: VariantRegistry) -> bool {
    ACTIVE_REG.set(registry).is_ok()
}

pub fn core_variant_registry() -> &'static VariantRegistry {
    if let Some(custom) = ACTIVE_REG.get() {
        return custom;
    }
    static REG: OnceLock<VariantRegistry> = OnceLock::new();
    REG.get_or_init(|| {
        VariantRegistry::from_pack_strs(&[RawExtensionPack {
            manifest_ron: CORE_PACK_RON,
            tiers_ron: CORE_TIERS_RON,
            themes_ron: CORE_THEMES_RON,
            modules_ron: CORE_MODULES_RON,
        }])
        .expect("embedded core.v9 modular variant extension pack")
    })
}

fn stable_hash_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(0x1000_0000_01b3);
    }
    acc ^= acc >> 30;
    acc = acc.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    acc ^= acc >> 27;
    acc = acc.wrapping_mul(0x94d0_49bb_1331_11eb);
    acc ^ (acc >> 31)
}

fn scoped_hash(seed: u64, site_id: Point, typology: BuildingTypology, salt: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
    h = stable_hash_bytes(h, &site_id.x.to_le_bytes());
    h = stable_hash_bytes(h, &site_id.y.to_le_bytes());
    h = stable_hash_bytes(h, typology.tag().as_bytes());
    stable_hash_bytes(h, salt.as_bytes())
}

fn pick_weighted_by_id<'a, T, F>(
    seed_hash: u64,
    items: &[(&'a str, &'a T, f32)],
    _tag: F,
) -> Option<&'a T>
where
    F: Fn(&T) -> &str,
{
    if items.is_empty() {
        return None;
    }
    let total: f64 = items.iter().map(|x| f64::from(x.2.max(0.0))).sum();
    if total <= 1e-9 {
        return Some(items[0].1);
    }
    let u = ((seed_hash & 0xffff_ffff) as f64 / f64::from(u32::MAX)) * total;
    let mut acc = 0.0;
    for &(_, item, w) in items {
        acc += f64::from(w.max(0.0));
        if u <= acc {
            return Some(item);
        }
    }
    items.last().map(|x| x.1)
}

/// Concrete resolved building mutation attached to a [`PlacedVariantSite`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResolvedVariant {
    pub typology: BuildingTypology,
    pub tier_id: String,
    pub theme_id: String,
    pub module_ids: Vec<String>,
    pub storeys: u8,
    pub title: String,
    pub showcase_slug: Option<String>,
}

impl VariantRegistry {
    pub fn packs(&self) -> &[ExtensionPackManifest] {
        &self.packs
    }

    pub fn tiers(&self) -> &BTreeMap<String, TierSpec> {
        &self.tiers
    }

    pub fn themes(&self) -> &BTreeMap<String, ThemeSpec> {
        &self.themes
    }

    pub fn modules(&self) -> &BTreeMap<String, ModuleSpec> {
        &self.modules
    }

    /// Start from the embedded `core.v9` pack and discover external drop-in extension pack folders
    /// inside each directory in `dirs` (sorted lexicographically, then topologically by
    /// `depends_on` with explicit missing-dependency and cycle errors).
    pub fn load_with_extension_dirs(dirs: &[&Path]) -> Result<Self, String> {
        let mut reg = Self::from_pack_strs(&[RawExtensionPack {
            manifest_ron: CORE_PACK_RON,
            tiers_ron: CORE_TIERS_RON,
            themes_ron: CORE_THEMES_RON,
            modules_ron: CORE_MODULES_RON,
        }])?;
        let mut pack_dirs: Vec<PathBuf> = Vec::new();
        for &root in dirs {
            if root.join("pack.ron").is_file() {
                pack_dirs.push(root.to_path_buf());
                continue;
            }
            let entries = fs::read_dir(root)
                .map_err(|e| format!("cannot read extension dir '{}': {e}", root.display()))?;
            let mut sub: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.join("pack.ron").is_file())
                .collect();
            sub.sort();
            pack_dirs.extend(sub);
        }
        struct DiskPack {
            manifest: ExtensionPackManifest,
            manifest_ron: String,
            tiers_ron: String,
            themes_ron: String,
            modules_ron: String,
        }
        // v21: honor manifest.{tiers_files, themes_files, modules_files} arrays (falling back to
        // canonical single files when empty) so large extension packs can shard RON specs cleanly.
        let read_ron_list =
            |dir: &Path, files: &[String], fallback: &str| -> Result<String, String> {
                let targets: Vec<&str> = if files.is_empty() {
                    vec![fallback]
                } else {
                    files.iter().map(String::as_str).collect()
                };
                let mut chunks: Vec<String> = Vec::new();
                for rel in targets {
                    let p = dir.join(rel);
                    if !p.is_file() {
                        if files.is_empty() {
                            continue;
                        }
                        return Err(format!("missing declared pack file '{}'", p.display()));
                    }
                    let raw = fs::read_to_string(&p)
                        .map_err(|e| format!("read '{}': {e}", p.display()))?;
                    let trimmed = raw.trim();
                    let inner = trimmed
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                        .unwrap_or(trimmed)
                        .trim();
                    if !inner.is_empty() {
                        chunks.push(inner.trim_end_matches(',').to_owned());
                    }
                }
                if chunks.is_empty() {
                    Ok("[]".into())
                } else {
                    Ok(format!("[\n{}\n]", chunks.join(",\n")))
                }
            };
        let mut loaded: BTreeMap<String, DiskPack> = BTreeMap::new();
        for dir in pack_dirs {
            let mp = dir.join("pack.ron");
            let manifest_ron =
                fs::read_to_string(&mp).map_err(|e| format!("read '{}': {e}", mp.display()))?;
            let manifest: ExtensionPackManifest = ron::from_str(&manifest_ron)
                .map_err(|e| format!("parse '{}': {e}", mp.display()))?;
            if manifest.pack_id == "core.v9" {
                continue;
            }
            if loaded.contains_key(&manifest.pack_id) {
                return Err(format!("duplicate external pack_id '{}'", manifest.pack_id));
            }
            let tiers_ron = read_ron_list(&dir, &manifest.tiers_files, "tiers.ron")?;
            let themes_ron = read_ron_list(&dir, &manifest.themes_files, "themes.ron")?;
            let modules_ron = read_ron_list(&dir, &manifest.modules_files, "modules.ron")?;
            loaded.insert(
                manifest.pack_id.clone(),
                DiskPack {
                    manifest,
                    manifest_ron,
                    tiers_ron,
                    themes_ron,
                    modules_ron,
                },
            );
        }
        let base_ids: BTreeSet<String> = reg.packs.iter().map(|p| p.pack_id.clone()).collect();
        let mut in_deg: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, dp) in &loaded {
            let mut deg = 0usize;
            for dep in &dp.manifest.depends_on {
                if base_ids.contains(dep) {
                    continue;
                }
                if !loaded.contains_key(dep) {
                    return Err(format!("pack '{id}' missing required dependency '{dep}'"));
                }
                deg += 1;
                dependents.entry(dep.clone()).or_default().push(id.clone());
            }
            in_deg.insert(id.clone(), deg);
        }
        let mut ready: BTreeSet<String> = in_deg
            .iter()
            .filter_map(|(k, &d)| (d == 0).then_some(k.clone()))
            .collect();
        let mut order = Vec::with_capacity(loaded.len());
        while let Some(id) = ready.pop_first() {
            order.push(id.clone());
            if let Some(children) = dependents.get(&id) {
                for ch in children {
                    if let Some(d) = in_deg.get_mut(ch) {
                        *d -= 1;
                        if *d == 0 {
                            ready.insert(ch.clone());
                        }
                    }
                }
            }
        }
        if order.len() != loaded.len() {
            let stuck: Vec<String> = in_deg
                .into_iter()
                .filter_map(|(k, d)| (d > 0).then_some(k))
                .collect();
            return Err(format!(
                "extension pack dependency cycle involving: {}",
                stuck.join(", ")
            ));
        }
        for id in order {
            let dp = &loaded[&id];
            reg.apply_overlay_strs(RawExtensionPack {
                manifest_ron: &dp.manifest_ron,
                tiers_ron: &dp.tiers_ron,
                themes_ron: &dp.themes_ron,
                modules_ron: &dp.modules_ron,
            })?;
        }
        reg.validate()?;
        Ok(reg)
    }

    pub fn from_pack_strs(packs: &[RawExtensionPack<'_>]) -> Result<Self, String> {
        let mut reg = Self::default();
        for &raw in packs {
            reg.apply_overlay_strs(raw)?;
        }
        reg.validate()?;
        Ok(reg)
    }

    /// Merge one additional drop-in RON extension pack (matching IDs cleanly override earlier entries).
    pub fn apply_overlay_strs(&mut self, raw: RawExtensionPack<'_>) -> Result<(), String> {
        let manifest: ExtensionPackManifest = ron::from_str(raw.manifest_ron)
            .map_err(|e| format!("pack manifest parse error: {e}"))?;
        if manifest.schema_version != 1 {
            return Err(format!(
                "unsupported pack '{}' schema_version {}",
                manifest.pack_id, manifest.schema_version
            ));
        }
        for dep in &manifest.depends_on {
            if self.packs.iter().all(|p| &p.pack_id != dep) {
                return Err(format!(
                    "pack '{}' missing required dependency '{dep}'",
                    manifest.pack_id
                ));
            }
        }
        let tiers: Vec<TierSpec> = ron::from_str(raw.tiers_ron)
            .map_err(|e| format!("pack '{}' tiers parse error: {e}", manifest.pack_id))?;
        let themes: Vec<ThemeSpec> = ron::from_str(raw.themes_ron)
            .map_err(|e| format!("pack '{}' themes parse error: {e}", manifest.pack_id))?;
        let modules: Vec<ModuleSpec> = ron::from_str(raw.modules_ron)
            .map_err(|e| format!("pack '{}' modules parse error: {e}", manifest.pack_id))?;

        let mut seen = BTreeSet::new();
        for t in tiers {
            if !seen.insert(t.id.clone()) {
                return Err(format!(
                    "duplicate tier '{}' in '{}'",
                    t.id, manifest.pack_id
                ));
            }
            self.tiers.insert(t.id.clone(), t);
        }
        seen.clear();
        for th in themes {
            if !seen.insert(th.id.clone()) {
                return Err(format!(
                    "duplicate theme '{}' in '{}'",
                    th.id, manifest.pack_id
                ));
            }
            self.themes.insert(th.id.clone(), th);
        }
        seen.clear();
        for m in modules {
            if !seen.insert(m.id.clone()) {
                return Err(format!(
                    "duplicate module '{}' in '{}'",
                    m.id, manifest.pack_id
                ));
            }
            self.modules.insert(m.id.clone(), m);
        }
        self.packs.push(manifest);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        let check_traits = |owner: &str, list: &[String]| -> Result<(), String> {
            for tr in list {
                if !KNOWN_SPACE_TRAITS.contains(&tr.as_str()) {
                    return Err(format!("{owner}: unknown SpaceTraits flag '{tr}'"));
                }
            }
            Ok(())
        };
        for m in self.modules.values() {
            check_traits(&m.id, &m.granted_traits)?;
            if m.min_footprint_m.0 <= 0.0 || m.min_footprint_m.1 <= 0.0 {
                return Err(format!("{}: min_footprint_m must be positive", m.id));
            }
        }
        for th in self.themes.values() {
            check_traits(&th.id, &th.granted_traits)?;
            if th.typologies.is_empty() {
                return Err(format!("{}: typologies must not be empty", th.id));
            }
            for (r, g, b) in th.palette.all_rgb() {
                if !(0.0..=1.0).contains(&r)
                    || !(0.0..=1.0).contains(&g)
                    || !(0.0..=1.0).contains(&b)
                {
                    return Err(format!("{}: palette RGB out of [0.0, 1.0]", th.id));
                }
            }
        }
        for tier in self.tiers.values() {
            check_traits(&tier.id, &tier.granted_traits)?;
            if !(1..=5).contains(&tier.price_tier) {
                return Err(format!(
                    "{}: price_tier {} not in 1..=5",
                    tier.id, tier.price_tier
                ));
            }
            if tier.footprint_m.0 < 4 || tier.footprint_m.1 < 4 {
                return Err(format!("{}: footprint_m too small", tier.id));
            }
            if tier.storeys.0 == 0 || tier.storeys.0 > tier.storeys.1 {
                return Err(format!("{}: invalid storeys {:?}", tier.id, tier.storeys));
            }
            let Some(theme) = self.themes.values().find(|th| th.matches_tier(tier)) else {
                return Err(format!("{}: no compatible theme registered", tier.id));
            };
            self.assemble_modules(0, Point::new(0, 0), tier, theme)?;
        }
        Ok(())
    }

    pub fn tier(&self, id: &str) -> Option<&TierSpec> {
        self.tiers.get(id)
    }

    pub fn theme(&self, id: &str) -> Option<&ThemeSpec> {
        self.themes.get(id)
    }

    pub fn module(&self, id: &str) -> Option<&ModuleSpec> {
        self.modules.get(id)
    }

    /// Scoped deterministic digest for a single `BuildingTypology` (adding packs to another
    /// typology leaves this digest completely unchanged).
    pub fn typology_digest(&self, typology: BuildingTypology) -> u64 {
        let mut h = stable_hash_bytes(0x9e37_79b9_7f4a_7c15, typology.tag().as_bytes());
        for id in self
            .tiers
            .values()
            .filter(|t| t.typology == typology)
            .map(|t| t.id.as_str())
        {
            h = stable_hash_bytes(h, id.as_bytes());
        }
        for id in self
            .themes
            .values()
            .filter(|th| th.typologies.contains(&typology))
            .map(|th| th.id.as_str())
        {
            h = stable_hash_bytes(h, id.as_bytes());
        }
        h
    }

    /// Deterministically compose `(TierSpec, ThemeSpec, ModuleSpec[])` scoped strictly by
    /// `(seed, site_id, typology)` so unrelated typology packs never perturb selection.
    pub fn resolve_for_site(
        &self,
        seed: u64,
        site_id: Point,
        typology: BuildingTypology,
        transect: TransectZone,
        econ_base: EconomicBase,
        enclave_tag: u8,
    ) -> Option<ResolvedVariant> {
        self.resolve_for_site_with_context(
            seed,
            site_id,
            typology,
            transect,
            econ_base,
            enclave_tag,
            None,
        )
    }

    /// Context-aware variant resolution (`v23c`, Report 31 §5): when a regional
    /// [`crate::heuristic_engine::LocalAssemblageContext`] is supplied, biases theme weights by
    /// local climate, lithology, culinary profile, and household street-deficit commerce while
    /// keeping `ctx = None` 100% bit-identical with legacy `v215` settlements.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_for_site_with_context(
        &self,
        seed: u64,
        site_id: Point,
        typology: BuildingTypology,
        transect: TransectZone,
        econ_base: EconomicBase,
        enclave_tag: u8,
        context: Option<&crate::heuristic_engine::LocalAssemblageContext>,
    ) -> Option<ResolvedVariant> {
        let mut tier_cands: Vec<(&str, &TierSpec, f32)> = self
            .tiers
            .values()
            .filter(|t| t.typology == typology && t.allows_transect(transect))
            .map(|t| (t.id.as_str(), t, t.base_weight.max(0.01)))
            .collect();
        if tier_cands.is_empty() {
            tier_cands = self
                .tiers
                .values()
                .filter(|t| t.typology == typology)
                .map(|t| (t.id.as_str(), t, t.base_weight.max(0.01)))
                .collect();
        }
        let h_tier = scoped_hash(seed, site_id, typology, "tier");
        let tier = pick_weighted_by_id(h_tier, &tier_cands, |t| t.id.as_str())?;

        let typology_tag = format!("{typology:?}");
        let theme_cands: Vec<(&str, &ThemeSpec, f32)> = self
            .themes
            .values()
            .filter(|th| th.matches_tier(tier))
            .map(|th| {
                let enclave_mult =
                    if th.enclave_tags.is_empty() || th.enclave_tags.contains(&enclave_tag) {
                        1.0
                    } else {
                        0.30
                    };
                let ctx_mult = context.map_or(1.0, |c| {
                    crate::heuristic_engine::regional_venue_affinity(c, &th.id, &typology_tag)
                });
                let w = (enclave_mult * th.economic_multiplier(econ_base) * ctx_mult).max(0.05);
                (th.id.as_str(), th, w)
            })
            .collect();
        let h_theme = scoped_hash(seed, site_id, typology, "theme");
        let theme = pick_weighted_by_id(h_theme, &theme_cands, |th| th.id.as_str())?;

        self.resolve_explicit(seed, site_id, &tier.id, &theme.id, None)
            .ok()
    }

    pub fn resolve_explicit(
        &self,
        seed: u64,
        site_id: Point,
        tier_id: &str,
        theme_id: &str,
        showcase_slug: Option<&str>,
    ) -> Result<ResolvedVariant, String> {
        let tier = self
            .tiers
            .get(tier_id)
            .ok_or_else(|| format!("unknown tier '{tier_id}'"))?;
        let theme = self
            .themes
            .get(theme_id)
            .ok_or_else(|| format!("unknown theme '{theme_id}'"))?;
        if !theme.matches_tier(tier) {
            return Err(format!(
                "theme '{theme_id}' incompatible with tier '{tier_id}'"
            ));
        }
        let module_ids = self.assemble_modules(seed, site_id, tier, theme)?;
        let span = u64::from(tier.storeys.1.saturating_sub(tier.storeys.0)) + 1;
        let h_st = scoped_hash(seed, site_id, tier.typology, "storeys");
        let storeys = tier.storeys.0 + (h_st % span) as u8;
        let title = format!("{} ({})", theme.display_name, tier.label);
        Ok(ResolvedVariant {
            typology: tier.typology,
            tier_id: tier.id.clone(),
            theme_id: theme.id.clone(),
            module_ids,
            storeys,
            title,
            showcase_slug: showcase_slug.map(str::to_string),
        })
    }

    /// Collect the union of all `SpaceTraits` names contributed by tier, theme, and attached modules.
    pub fn resolved_trait_names<'a>(&'a self, v: &'a ResolvedVariant) -> BTreeSet<&'a str> {
        let mut out = BTreeSet::new();
        if let Some(t) = self.tiers.get(&v.tier_id) {
            out.extend(t.granted_traits.iter().map(String::as_str));
        }
        if let Some(th) = self.themes.get(&v.theme_id) {
            out.extend(th.granted_traits.iter().map(String::as_str));
        }
        for mid in &v.module_ids {
            if let Some(m) = self.modules.get(mid) {
                out.extend(m.granted_traits.iter().map(String::as_str));
            }
        }
        out
    }

    fn assemble_modules(
        &self,
        seed: u64,
        site_id: Point,
        tier: &TierSpec,
        theme: &ThemeSpec,
    ) -> Result<Vec<String>, String> {
        let mut chosen: Vec<&ModuleSpec> = Vec::new();
        let mut used_tags: BTreeSet<&str> = BTreeSet::new();
        for (idx, &slot) in tier.required_slots.iter().enumerate() {
            let req_tag = tier.required_module_tags.get(idx).map(String::as_str);
            let compatible = |m: &&ModuleSpec| -> bool {
                m.slot == slot
                    && m.fits_tier(tier)
                    && req_tag.is_none_or(|rt| m.tags.iter().any(|t| t == rt))
                    && m.incompatible_tags
                        .iter()
                        .all(|bad| !used_tags.contains(bad.as_str()))
                    && chosen.iter().all(|prev| {
                        prev.incompatible_tags
                            .iter()
                            .all(|bad| !m.tags.iter().any(|t| t == bad))
                    })
            };
            let preferred = theme
                .preferred_modules
                .iter()
                .find_map(|pid| self.modules.get(pid).filter(|m| compatible(m)));
            let pick = if let Some(m) = preferred {
                m
            } else {
                let cands: Vec<&ModuleSpec> = self.modules.values().filter(compatible).collect();
                if cands.is_empty() {
                    return Err(format!(
                        "tier '{}' slot {:?} (tag {:?}) has no compatible module",
                        tier.id, slot, req_tag
                    ));
                }
                let h = scoped_hash(seed, site_id, tier.typology, &format!("slot_{idx}"));
                cands[(h as usize) % cands.len()]
            };
            used_tags.extend(pick.tags.iter().map(String::as_str));
            chosen.push(pick);
        }
        Ok(chosen.into_iter().map(|m| m.id.clone()).collect())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PlacedVariantSite {
    pub id: Point,
    pub settlement_id: u32,
    pub min: Point,
    pub max: Point,
    pub spawn_point: Point,
    pub is_open_air: bool,
    /// Cardinal entrance frontation (`0 = South/+Z`, `1 = West/-X`, `2 = North/-Z`, `3 = East/+X`)
    /// aligned automatically toward the nearest abutting road so porticos face streets head-on.
    pub facing: u8,
    pub variant: ResolvedVariant,
    pub plan: BuildingPlan,
    #[serde(default)]
    pub fixtures: Vec<FixtureSlot>,
}

impl PlacedVariantSite {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x < self.max.x && p.y >= self.min.y && p.y < self.max.y
    }
    pub(super) fn building_tile(&self, point: Point, elevation: u8) -> Tile {
        let perimeter = point.x == self.min.x
            || point.x + 1 == self.max.x
            || point.y == self.min.y
            || point.y + 1 == self.max.y;
        let feature = if point == self.plan.door {
            Some(Feature::Door)
        } else if perimeter {
            Some(Feature::Wall)
        } else {
            None
        };
        Tile {
            terrain: Terrain::Floor,
            feature,
            elevation,
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct VariantAtlas {
    sites: Vec<PlacedVariantSite>,
    by_id: BTreeMap<Point, usize>,
    by_chunk: BTreeMap<ChunkCoord, Vec<usize>>,
    by_slug: BTreeMap<String, usize>,
}

impl VariantAtlas {
    pub(crate) fn populate(seed: u64, world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        let reg = core_variant_registry();
        let origin = world.spawn();

        // 1. Place all signature `--visit var-<slug>` showcases on wide, unobstructed clear lots.
        for (idx, &(slug, tier_id, theme_id)) in SHOWCASE_RECIPES.iter().enumerate() {
            let Some(tier) = reg.tier(tier_id) else {
                continue;
            };
            let (w, d) = tier.footprint_m;
            let used: Vec<(Point, Point)> = atlas
                .sites
                .iter()
                .map(|s| (s.min, s.max))
                .chain(
                    world
                        .urban_plan
                        .third_places()
                        .iter()
                        .map(super::ThirdPlaceSite::parcel_bounds),
                )
                .collect();
            let Some(min) = world
                .claim_non_grid_venue_lot(origin, w, d, &used, false)
                .or_else(|| {
                    find_clear_variant_lot(world, &atlas.sites, origin, w, d, (idx as i32) + 2)
                })
            else {
                continue;
            };
            let facing = detect_best_street_facing(world, min, w, d);
            let door = Point::new(min.x + w / 2, min.y + d - 1);
            let Ok(variant) = reg.resolve_explicit(seed, door, tier_id, theme_id, Some(slug))
            else {
                continue;
            };
            atlas.insert(build_variant_site(0, min, tier, facing, variant));
        }

        // 2. Populate contextual transect/enclave-weighted mutations across ALL 9 typologies.
        let typologies = [
            BuildingTypology::Dining,
            BuildingTypology::Lodging,
            BuildingTypology::Nightlife,
            BuildingTypology::CafeBakery,
            BuildingTypology::Retail,
            BuildingTypology::Civic,
            BuildingTypology::Residential,
            BuildingTypology::Industrial,
            BuildingTypology::Transit,
        ];
        for s in world
            .atlas
            .settlements()
            .iter()
            .filter(|s| s.kind >= SettlementKind::Town)
            .take(16)
        {
            let econ = world
                .settlement_profile(s.id)
                .map_or(EconomicBase::AgriculturalMarket, |p| p.economic_base);
            for (slot, &typology) in typologies.iter().enumerate() {
                let probe = Point::new(s.center.x + (slot as i32) * 48, s.center.y + 48);
                let dist = f64::from(probe.x - s.center.x).hypot(f64::from(probe.y - s.center.y));
                let val =
                    bid_rent_value(dist, f64::from(s.radius.max(180)), dist, dist, 0.55, 800.0);
                let transect = match s.kind {
                    SettlementKind::Metro if slot == 1 => TransectZone::T6UrbanCore,
                    _ => TransectZone::from_bid_rent(val),
                };
                let enclave = ((s.id as usize + slot) % 5) as u8;
                let Some(variant) =
                    reg.resolve_for_site(seed, probe, typology, transect, econ, enclave)
                else {
                    continue;
                };
                let Some(tier) = reg.tier(&variant.tier_id) else {
                    continue;
                };
                let (w, d) = tier.footprint_m;
                let used: Vec<(Point, Point)> = atlas
                    .sites
                    .iter()
                    .map(|s| (s.min, s.max))
                    .chain(
                        world
                            .urban_plan
                            .third_places()
                            .iter()
                            .map(super::ThirdPlaceSite::parcel_bounds),
                    )
                    .collect();
                if let Some(min) = world
                    .claim_non_grid_venue_lot(s.center, w, d, &used, false)
                    .or_else(|| {
                        find_clear_variant_lot(world, &atlas.sites, s.center, w, d, slot as i32 + 2)
                    })
                {
                    let facing = detect_best_street_facing(world, min, w, d);
                    atlas.insert(build_variant_site(s.id, min, tier, facing, variant));
                }
            }
        }
        atlas
    }

    fn insert(&mut self, site: PlacedVariantSite) {
        let idx = self.sites.len();
        self.by_id.insert(site.id, idx);
        if let Some(slug) = &site.variant.showcase_slug {
            self.by_slug.insert(slug.clone(), idx);
        }
        let c0 = site.min.chunk();
        let c1 = Point::new(site.max.x - 1, site.max.y - 1).chunk();
        for cy in c0.y..=c1.y {
            for cx in c0.x..=c1.x {
                self.by_chunk
                    .entry(ChunkCoord::new(cx, cy))
                    .or_default()
                    .push(idx);
            }
        }
        self.sites.push(site);
    }

    pub fn sites(&self) -> &[PlacedVariantSite] {
        &self.sites
    }

    pub(super) fn iter_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &PlacedVariantSite> {
        self.by_chunk
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&i| &self.sites[i])
    }

    pub fn by_building_id(&self, id: Point) -> Option<&PlacedVariantSite> {
        self.by_id.get(&id).map(|&i| &self.sites[i])
    }

    pub fn by_showcase_slug(&self, slug: &str) -> Option<&PlacedVariantSite> {
        self.by_slug.get(slug).map(|&i| &self.sites[i])
    }

    pub(super) fn ground_at(&self, point: Point) -> Option<super::layer::VenueGround<'_>> {
        use super::layer::VenueGround;
        self.iter_in_chunk(point.chunk())
            .find(|site| site.contains(point))
            .map(|site| {
                if site.is_open_air {
                    VenueGround::Open(Terrain::Floor)
                } else {
                    VenueGround::Modular(site)
                }
            })
    }

    pub(crate) fn append_buildings_in_chunk(&self, coord: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        if let Some(list) = self.by_chunk.get(&coord) {
            for &idx in list {
                let site = &self.sites[idx];
                if !site.is_open_air {
                    out.push(site.plan.clone());
                }
            }
        }
    }
}

fn find_clear_variant_lot(
    world: &RegionalWorld,
    existing: &[PlacedVariantSite],
    origin: Point,
    w: i32,
    d: i32,
    start_ring: i32,
) -> Option<Point> {
    let step = CHUNK_SIZE;
    // `v10a` two-pass two-stage reject: pass 0 prioritizes street-fronting lots directly north of
    // an existing paved road (`3..=20 m` south of the facade) while preserving the clear SW/S
    // foreground setback (`x - 24..+18`, `y - 12..+30`); pass 1 falls back to any clear dry lot.
    let has_south_road = |min: Point| -> bool {
        let mid_x = min.x + w / 2;
        // Require a true parallel east-west street running directly across the south entrance
        // frontage (`dx = -5, 0, +5` on the same row) so buildings never sit sideways to a
        // perpendicular north-south road with their portico facing empty grass.
        for dy in (3..=18).step_by(2) {
            let row_y = min.y + d + dy;
            let row_hits = [-5, 0, 5]
                .into_iter()
                .filter(|&dx| {
                    let p = Point::new(mid_x + dx, row_y);
                    world.atlas.has_road_at(p) || world.atlas.county_road(p)
                })
                .count();
            if row_hits == 3 {
                return true;
            }
        }
        false
    };
    for (require_road, max_ring) in [(true, 76), (false, 120)] {
        for ring in (start_ring + 2)..=max_ring {
            let span = ring * step;
            for dy in (-span..=span).step_by(step as usize) {
                for dx in (-span..=span).step_by(step as usize) {
                    if dx.abs() != span && dy.abs() != span {
                        continue;
                    }
                    let min = Point::new(origin.x + dx, origin.y + dy);
                    if require_road && !has_south_road(min) {
                        continue;
                    }
                    if existing.iter().any(|u| {
                        min.x < u.max.x + 28
                            && min.x + w + 28 > u.min.x
                            && min.y < u.max.y + 28
                            && min.y + d + 28 > u.min.y
                    }) {
                        continue;
                    }
                    let mut ok = true;
                    'coarse: for py in ((min.y - 12)..(min.y + d + 30)).step_by(4) {
                        for px in ((min.x - 24)..(min.x + w + 18)).step_by(4) {
                            let p = Point::new(px, py);
                            if !crate::region::RegionAtlas::contains(p)
                                || world.building_id_at(p).is_some()
                            {
                                ok = false;
                                break 'coarse;
                            }
                        }
                    }
                    if !ok {
                        continue;
                    }
                    'inner: for py in (min.y - 4)..(min.y + d + 3) {
                        for px in (min.x - 4)..(min.x + w + 4) {
                            let p = Point::new(px, py);
                            if !crate::region::RegionAtlas::contains(p)
                                || world.atlas.has_road_at(p)
                                || world.atlas.county_road(p)
                                || world.building_id_at(p).is_some()
                                || !world.atlas.is_dry_ground(p)
                            {
                                ok = false;
                                break 'inner;
                            }
                            let elev_m = (world.atlas.base_height_cm(p) / 100).max(0) as u16;
                            if world.projected_site_tile(p, elev_m).is_some() {
                                ok = false;
                                break 'inner;
                            }
                            let t = world.unfitted_corner_tile(p);
                            if t.feature.is_some()
                                || !matches!(
                                    t.terrain,
                                    Terrain::Grass | Terrain::Field | Terrain::Forest
                                )
                            {
                                ok = false;
                                break 'inner;
                            }
                        }
                    }
                    if ok {
                        return Some(min);
                    }
                }
            }
        }
    }
    None
}

/// Scan all 4 cardinal directions (`0=South/+Z`, `1=West/-X`, `2=North/-Z`, `3=East/+X`) from
/// `(min, w, d)` to find the abutting street direction so buildings face their street head-on.
fn detect_best_street_facing(world: &RegionalWorld, min: Point, w: i32, d: i32) -> u8 {
    let ng_enabled = world.features().non_grid_towns;
    let sc = Point::new(min.x + w / 2, min.y + d / 2).chunk();
    let mut ng_segs: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    let mut ng_active = std::collections::HashSet::new();
    if ng_enabled {
        let mut seen = std::collections::HashSet::new();
        for cy in (sc.y - 2)..=(sc.y + 2) {
            for cx in (sc.x - 2)..=(sc.x + 2) {
                let cc = ChunkCoord::new(cx, cy);
                let edges = world.non_grid_road_edges_in_chunk(cc);
                let parcels = world.non_grid_parcels_in_chunk(cc);
                if world.chunk_inside_non_grid_town_core(cc)
                    && (!edges.is_empty() || !parcels.is_empty())
                {
                    ng_active.insert(cc);
                }
                for e in edges {
                    if !seen.insert(e.id) {
                        continue;
                    }
                    let lim = f64::from(e.tier.half_width_m()) + 1.2;
                    let lim2 = lim * lim;
                    for seg in e.points.windows(2) {
                        ng_segs.push((seg[0], seg[1], lim2));
                    }
                }
            }
        }
    }
    let has_road = |p: Point| -> bool {
        if !ng_segs.is_empty() {
            let wx = f64::from(p.x);
            let wz = f64::from(p.y);
            if ng_segs.iter().any(|&(a, b, lim2)| {
                let vx = b[0] - a[0];
                let vz = b[1] - a[1];
                let l2 = vx * vx + vz * vz;
                let t = if l2 > 1e-6 {
                    (((wx - a[0]) * vx + (wz - a[1]) * vz) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let px = a[0] + vx * t;
                let pz = a[1] + vz * t;
                (wx - px) * (wx - px) + (wz - pz) * (wz - pz) <= lim2
            }) {
                return true;
            }
        }
        !ng_active.contains(&p.chunk())
            && (world.atlas.has_road_at(p)
                || world.atlas.county_road(p)
                || world.unfitted_corner_tile(p).terrain == Terrain::Road)
    };

    // Check if rotating 90 deg (swapping w & d) stays clear of roads and existing buildings.
    let can_swap = {
        let mut ok = true;
        'chk: for py in min.y..(min.y + w) {
            for px in min.x..(min.x + d) {
                let p = Point::new(px, py);
                if has_road(p) || world.building_id_at(p).is_some() {
                    ok = false;
                    break 'chk;
                }
            }
        }
        ok
    };

    let mut best_facing = 0u8;
    let mut best_score = i32::MAX;
    // Directions: 0=South (+Y), 1=West (-X), 2=North (-Y), 3=East (+X).
    for facing in 0u8..4 {
        if (facing == 1 || facing == 3) && !can_swap {
            continue;
        }
        let (eff_w, eff_d) = if facing == 1 || facing == 3 {
            (d, w)
        } else {
            (w, d)
        };
        let cx = min.x + eff_w / 2;
        let cy = min.y + eff_d / 2;
        let mut dir_best = i32::MAX;
        for dist in 2..=42 {
            let mut hits = 0i32;
            for &lat in &[-4, 0, 4] {
                let probe = match facing {
                    0 => Point::new(cx + lat, min.y + eff_d + dist),
                    1 => Point::new(min.x - dist, cy + lat),
                    2 => Point::new(cx + lat, min.y - dist),
                    _ => Point::new(min.x + eff_w + dist, cy + lat),
                };
                if has_road(probe) {
                    hits += 1;
                }
            }
            if hits > 0 {
                // Strongly prefer parallel street edges (all 3 lateral probes hit the road).
                let score = dist * 10 - hits * 12;
                if score < dir_best {
                    dir_best = score;
                }
                if hits == 3 {
                    break;
                }
            }
        }
        // Gentle tie-break favoring South (+Z) when equidistant.
        if facing == 0 && dir_best < i32::MAX {
            dir_best -= 4;
        }
        if dir_best < best_score {
            best_score = dir_best;
            best_facing = facing;
        }
    }
    best_facing
}

fn build_variant_site(
    settlement_id: u32,
    min: Point,
    tier: &TierSpec,
    facing: u8,
    variant: ResolvedVariant,
) -> PlacedVariantSite {
    let (raw_w, raw_d) = tier.footprint_m;
    let facing = facing % 4;
    let (w, d) = if facing == 1 || facing == 3 {
        (raw_d, raw_w)
    } else {
        (raw_w, raw_d)
    };
    let max = Point::new(min.x + w, min.y + d);
    let door = match facing {
        0 => Point::new(min.x + w / 2, max.y - 1),
        1 => Point::new(min.x, min.y + d / 2),
        2 => Point::new(min.x + w / 2, min.y),
        _ => Point::new(max.x - 1, min.y + d / 2),
    };
    let is_open_air = tier.is_mobile;
    // Keep arrival centered inside the unobstructed entrance aisle (2-3 m inward from true door).
    let inset = if is_open_air { 2 } else { 3 };
    let spawn_point = match facing {
        0 => Point::new(
            door.x.clamp(min.x + 1, max.x - 2),
            (max.y - inset).max(min.y + 1),
        ),
        1 => Point::new(
            (min.x + inset).min(max.x - 2),
            door.y.clamp(min.y + 1, max.y - 2),
        ),
        2 => Point::new(
            door.x.clamp(min.x + 1, max.x - 2),
            (min.y + inset).min(max.y - 2),
        ),
        _ => Point::new(
            (max.x - inset).max(min.x + 1),
            door.y.clamp(min.y + 1, max.y - 2),
        ),
    };
    let sleeping = matches!(
        tier.typology,
        BuildingTypology::Residential | BuildingTypology::Lodging
    );
    let shower = sleeping || tier.typology == BuildingTypology::Industrial;
    let bathroom = if is_open_air {
        None
    } else {
        washroom::Washroom::fit(min, max, facing, shower)
    };
    let in_bath = |x, y| bathroom.is_some_and(|b| b.contains(Point::new(x, y)));
    let threshold = |p| bathroom.is_some_and(|b| b.threshold(p));
    let mut tiles = Vec::with_capacity((w * d) as usize);
    let mut room_tiles = Vec::with_capacity((w * d) as usize);
    let mut cells = Vec::with_capacity((w * d) as usize);
    let mut edges = Vec::new();
    for y in min.y..max.y {
        for x in min.x..max.x {
            let p = Point::new(x, y);
            let back_zone = match facing {
                0 => y <= min.y + 2,
                1 => x >= max.x - 3,
                2 => y >= max.y - 3,
                _ => x <= min.x + 2,
            };
            let room = if in_bath(x, y) {
                RoomKind::Bath
            } else if back_zone {
                match tier.typology {
                    BuildingTypology::Retail | BuildingTypology::Civic => RoomKind::Storage,
                    BuildingTypology::Industrial => RoomKind::Workshop,
                    BuildingTypology::Transit => RoomKind::Service,
                    _ => RoomKind::Kitchen,
                }
            } else {
                match tier.typology {
                    BuildingTypology::Retail => RoomKind::Retail,
                    BuildingTypology::Civic => RoomKind::Reading,
                    BuildingTypology::Industrial => RoomKind::Workshop,
                    BuildingTypology::Transit => RoomKind::Circulation,
                    BuildingTypology::Nightlife => RoomKind::Meeting,
                    _ => RoomKind::Living,
                }
            };
            tiles.push(p);
            room_tiles.push((p, room));
            cells.push(FloorCell {
                point: p,
                kind: if p == door {
                    FloorCellKind::Door
                } else {
                    FloorCellKind::Room(room)
                },
            });
            if !is_open_air {
                if y == min.y {
                    let ek = if p == door && facing == 2 {
                        FloorEdgeKind::Door { anchor: p }
                    } else {
                        FloorEdgeKind::Wall
                    };
                    edges.push(FloorEdge::new(p, Point::new(x, min.y - 1), ek));
                }
                if y + 1 == max.y {
                    let ek = if p == door && facing == 0 {
                        FloorEdgeKind::Door { anchor: p }
                    } else {
                        FloorEdgeKind::Wall
                    };
                    edges.push(FloorEdge::new(p, Point::new(x, max.y), ek));
                }
                if x == min.x {
                    let ek = if p == door && facing == 1 {
                        FloorEdgeKind::Door { anchor: p }
                    } else {
                        FloorEdgeKind::Wall
                    };
                    edges.push(FloorEdge::new(p, Point::new(min.x - 1, y), ek));
                }
                if x + 1 == max.x {
                    let ek = if p == door && facing == 3 {
                        FloorEdgeKind::Door { anchor: p }
                    } else {
                        FloorEdgeKind::Wall
                    };
                    edges.push(FloorEdge::new(p, Point::new(max.x, y), ek));
                }
            }
        }
    }
    if let Some(bath) = bathroom {
        bath.partition(&mut edges);
    }
    cells.sort_unstable_by_key(|c| c.point);
    edges.sort_unstable();
    edges.dedup();

    // Populate real simulation fixtures & matching PropSlots on ground floor (and upper floors
    // for multi-storey residential/lodging variants).
    let total_storeys = variant.storeys.max(1);
    let has_stairs = !is_open_air && total_storeys > 1 && w >= 6 && d >= 6;
    let stair_x = min.x + 2;
    let stair_y = min.y + 2;
    let on_stair =
        |pt: Point| has_stairs && pt.y == stair_y && pt.x >= stair_x && pt.x <= stair_x + 3;

    let mut fixtures: Vec<FixtureSlot> = Vec::new();
    let mut ground_props: Vec<PropSlot> = Vec::new();
    let mut push_ground_fx = |pt: Point, fk: FixtureKind, fdir: u8| {
        let is_bath_fx = matches!(
            fk,
            FixtureKind::Toilet | FixtureKind::Vanity | FixtureKind::Shower
        );
        if pt.x < min.x
            || pt.x >= max.x
            || pt.y < min.y
            || pt.y >= max.y
            || pt == door
            || pt == spawn_point
            || on_stair(pt)
            || threshold(pt)
            || (!is_bath_fx && in_bath(pt.x, pt.y))
            || ground_props.iter().any(|p| p.point == pt)
        {
            return false;
        }
        let room = room_tiles
            .iter()
            .find(|&&(p, _)| p == pt)
            .map_or(RoomKind::Living, |&(_, r)| r);
        fixtures.push(FixtureSlot {
            point: pt,
            kind: fk,
            facing: fdir,
            room,
        });
        ground_props.push(PropSlot {
            point: pt,
            role: super::venues_v2::prop_role_for_fixture(fk),
            facing: fdir,
        });
        true
    };

    if let Some(bath) = bathroom {
        for (at, kind, direction) in bath.fittings(shower) {
            push_ground_fx(at, kind, direction);
        }
    }

    // Place typology-specific primary floor fixtures across clear interior tiles.
    let mut desired_ground: Vec<FixtureKind> = match tier.typology {
        BuildingTypology::Dining => vec![
            FixtureKind::Stove,
            FixtureKind::Fridge,
            FixtureKind::CoffeeMachine,
            FixtureKind::BarCounter,
            FixtureKind::DiningTable,
            FixtureKind::DiningTable,
            FixtureKind::DiningTable,
            FixtureKind::DiningTable,
            FixtureKind::Radio,
        ],
        BuildingTypology::CafeBakery => vec![
            FixtureKind::CoffeeMachine,
            FixtureKind::Stove,
            FixtureKind::Toaster,
            FixtureKind::Fridge,
            FixtureKind::BarCounter,
            FixtureKind::DiningTable,
            FixtureKind::DiningTable,
            FixtureKind::DiningTable,
            FixtureKind::BookshopShelf,
            FixtureKind::Radio,
        ],
        BuildingTypology::Nightlife => vec![
            FixtureKind::BarCounter,
            FixtureKind::BarCounter,
            FixtureKind::KaraokeStage,
            FixtureKind::StageSeat,
            FixtureKind::StageSeat,
            FixtureKind::StageSeat,
            FixtureKind::StageSeat,
            FixtureKind::ArcadeCabinet,
            FixtureKind::ArcadeCabinet,
            FixtureKind::DiningTable,
            FixtureKind::DiningTable,
            FixtureKind::Fridge,
            FixtureKind::Radio,
        ],
        BuildingTypology::Lodging => {
            let mut v = vec![
                FixtureKind::BarCounter,
                FixtureKind::CoffeeMachine,
                FixtureKind::DiningTable,
                FixtureKind::DiningTable,
                FixtureKind::Radio,
            ];
            if total_storeys == 1 {
                v.push(FixtureKind::Bed);
                v.push(FixtureKind::Bed);
            }
            v
        }
        BuildingTypology::Residential => {
            let mut v = vec![
                FixtureKind::Stove,
                FixtureKind::Fridge,
                FixtureKind::CoffeeMachine,
                FixtureKind::Toaster,
                FixtureKind::DiningTable,
                FixtureKind::DiningTable,
                FixtureKind::BookshopShelf,
                FixtureKind::Radio,
            ];
            if total_storeys == 1 {
                v.push(FixtureKind::Bed);
                v.push(FixtureKind::Bed);
            } else {
                v.push(FixtureKind::Bed);
            }
            v
        }
        BuildingTypology::Retail => vec![
            FixtureKind::BarCounter,
            FixtureKind::BookshopShelf,
            FixtureKind::BookshopShelf,
            FixtureKind::BookshopShelf,
            FixtureKind::Fridge,
            FixtureKind::Radio,
        ],
        BuildingTypology::Civic => vec![
            FixtureKind::BookshopShelf,
            FixtureKind::BookshopShelf,
            FixtureKind::BookshopShelf,
            FixtureKind::SchoolDesk,
            FixtureKind::SchoolDesk,
            FixtureKind::StageSeat,
            FixtureKind::StageSeat,
            FixtureKind::DiningTable,
        ],
        BuildingTypology::Industrial => vec![
            FixtureKind::BarCounter,
            FixtureKind::BarCounter,
            FixtureKind::DiningTable,
            FixtureKind::CoffeeMachine,
            FixtureKind::Fridge,
        ],
        BuildingTypology::Transit => vec![
            FixtureKind::BarCounter,
            FixtureKind::StageSeat,
            FixtureKind::StageSeat,
            FixtureKind::StageSeat,
            FixtureKind::CoffeeMachine,
        ],
    };
    // Open-air dining kiosks/food trucks still need dining & counter fixtures on their apron.
    let mut scan_candidates: Vec<Point> = Vec::new();
    for y in (min.y + 1..max.y - 1).step_by(2) {
        for x in (min.x + 1..max.x - 1).step_by(2) {
            scan_candidates.push(Point::new(x, y));
        }
    }
    for y in min.y + 1..max.y - 1 {
        for x in min.x + 1..max.x - 1 {
            let pt = Point::new(x, y);
            if !scan_candidates.contains(&pt) {
                scan_candidates.push(pt);
            }
        }
    }
    let mut cand_iter = scan_candidates.into_iter();
    for fk in desired_ground.drain(..) {
        for pt in cand_iter.by_ref() {
            if push_ground_fx(pt, fk, facing) {
                break;
            }
        }
    }
    ground_props.sort_unstable_by_key(|p| p.point);

    // v21: generate true multi-storey BuildingStoreys (0..variant.storeys) linked by StairFlights
    // so multi-floor Mansions, Modern Offices, Breweries & Skyscrapers have navigable upper levels.
    let mut floors = Vec::with_capacity(usize::from(total_storeys));
    let mut stairs = Vec::new();
    floors.push(FloorPlan {
        edges: edges.clone(),
        level: 0,
        cells: cells.clone(),
        props: ground_props.clone(),
    });
    if has_stairs {
        let sx = stair_x;
        let sy = stair_y;
        for lvl in 1..total_storeys {
            let level = lvl as i8;
            let mut upper_cells = Vec::with_capacity((w * d) as usize);
            let mut upper_edges = Vec::new();
            for y in min.y..max.y {
                for x in min.x..max.x {
                    let p = Point::new(x, y);
                    let room = if in_bath(x, y) {
                        RoomKind::Bath
                    } else if y <= min.y + (d / 2) {
                        RoomKind::Rest
                    } else {
                        RoomKind::Living
                    };
                    upper_cells.push(FloorCell {
                        point: p,
                        kind: FloorCellKind::Room(room),
                    });
                    if y == min.y {
                        upper_edges.push(FloorEdge::new(
                            p,
                            Point::new(x, min.y - 1),
                            FloorEdgeKind::Wall,
                        ));
                    }
                    if y + 1 == max.y {
                        upper_edges.push(FloorEdge::new(
                            p,
                            Point::new(x, max.y),
                            FloorEdgeKind::Wall,
                        ));
                    }
                    if x == min.x {
                        upper_edges.push(FloorEdge::new(
                            p,
                            Point::new(min.x - 1, y),
                            FloorEdgeKind::Wall,
                        ));
                    }
                    if x + 1 == max.x {
                        upper_edges.push(FloorEdge::new(
                            p,
                            Point::new(max.x, y),
                            FloorEdgeKind::Wall,
                        ));
                    }
                }
            }
            upper_cells.sort_unstable_by_key(|c| c.point);
            let mut upper_props = Vec::new();
            if let Some(bath) = bathroom {
                bath.partition(&mut upper_edges);
                // Upper floors use the generic prop conventions. There is
                // no separate programme of typed ground-floor fixtures.
                for (point, kind, facing) in bath.fittings(sleeping) {
                    let role = if kind == FixtureKind::Shower {
                        crate::PropRole::Chair
                    } else {
                        super::venues_v2::prop_role_for_fixture(kind)
                    };
                    upper_props.push(PropSlot {
                        point,
                        role,
                        facing,
                    });
                }
            }
            upper_edges.sort_unstable();
            if matches!(
                tier.typology,
                BuildingTypology::Residential | BuildingTypology::Lodging
            ) {
                for bx in [min.x + 1, min.x + 4, max.x - 2] {
                    let pt = Point::new(bx, (min.y + 4).min(max.y - 2));
                    if pt.x > min.x
                        && pt.x < max.x
                        && pt.y > min.y
                        && pt.y < max.y
                        && !on_stair(pt)
                        && !in_bath(pt.x, pt.y)
                        && !threshold(pt)
                        && upper_props.iter().all(|p| p.point != pt)
                    {
                        upper_props.push(PropSlot {
                            point: pt,
                            role: super::venues_v2::prop_role_for_fixture(FixtureKind::Bed),
                            facing: 0,
                        });
                    }
                }
            }
            upper_props.sort_unstable_by_key(|p| p.point);
            floors.push(FloorPlan {
                edges: upper_edges,
                level,
                cells: upper_cells,
                props: upper_props,
            });
            stairs.push(StairFlight {
                lower: StoreyPosition {
                    point: Point::new(sx, sy),
                    level: level - 1,
                },
                upper: StoreyPosition {
                    point: Point::new(sx + 3, sy),
                    level,
                },
                treads: [
                    Point::new(sx + 1, sy),
                    Point::new(sx + 2, sy),
                    Point::new(sx + 3, sy),
                ],
            });
        }
    }
    let mut plan = BuildingPlan {
        id: door,
        kind: tier.typology.building_kind(),
        storeys: variant.storeys,
        door,
        supply: Point::new(min.x + w / 2, min.y + 2),
        tiles,
        room_tiles,
        props: ground_props,
        resolved_storeys: Some(Box::new(BuildingStoreys {
            id: door,
            floors,
            stairs,
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            upper_home: Default::default(),
        })),
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
    };
    if tier.typology == BuildingTypology::Residential {
        plan.declare_detached_dwelling();
    }
    PlacedVariantSite {
        id: door,
        settlement_id,
        min,
        max,
        spawn_point,
        is_open_air,
        facing,
        variant,
        plan,
        fixtures,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modular_variants_v9a_registry_overlay_and_isolation() {
        let base = core_variant_registry();
        assert!(base.tiers.len() >= 14);
        assert!(base.themes.len() >= 13);
        assert!(base.modules.len() >= 20);
        for &(slug, tier_id, theme_id) in SHOWCASE_RECIPES {
            let v = base
                .resolve_explicit(42, Point::new(100, 200), tier_id, theme_id, Some(slug))
                .expect(slug);
            assert!(!v.module_ids.is_empty(), "{slug} missing modules");
        }
        let lodging_before = base.typology_digest(BuildingTypology::Lodging);
        let nightlife_before = base.typology_digest(BuildingTypology::Nightlife);
        let hotel_pick_before = base.resolve_for_site(
            42,
            Point::new(512, -1024),
            BuildingTypology::Lodging,
            TransectZone::T4GeneralUrban,
            EconomicBase::UniversityCivic,
            1,
        );

        // Hot-drop a brand-new culinary extension pack purely as RON without modifying Rust enums.
        let mut extended = base.clone();
        extended
            .apply_overlay_strs(RawExtensionPack {
                manifest_ron: r#"ExtensionPackManifest(schema_version: 1, pack_id: "community.korean_bbq", display_name: "Korean BBQ Pack", version: "1.0.0", depends_on: ["core.v9"])"#,
                tiers_ron: "[]",
                themes_ron: r#"[ThemeSpec(
                    id: "theme.korean_bbq",
                    display_name: "Seoul Ember Charcoal Grill",
                    typologies: [Dining],
                    enclave_tags: [3],
                    economic_bias: [(MetropolitanHub, 1.5)],
                    palette: VariantPalette(
                        wall_primary: (0.28, 0.27, 0.29),
                        wall_trim: (0.82, 0.30, 0.22),
                        roof: (0.18, 0.19, 0.22),
                        awning_a: (0.80, 0.25, 0.20),
                        awning_b: (0.94, 0.90, 0.84),
                        floor: (0.42, 0.38, 0.34),
                        accent: (0.92, 0.50, 0.18),
                        seat_upholstery: (0.30, 0.22, 0.20),
                        sign_bg: (0.16, 0.14, 0.18),
                        sign_ink: (0.98, 0.78, 0.34),
                        window_glow: (0.98, 0.76, 0.42),
                    ),
                    awning: NeonBlade,
                    preferred_modules: ["mod.shawarma_grill", "mod.banquette_booths"],
                    menu_tags: ["bulgogi", "galbi", "kimchi_stew"],
                    ambience_cue: "sizzle_grill_pop",
                    light_warmth: 1.18,
                )]"#,
                modules_ron: "[]",
            })
            .expect("apply overlay pack");
        extended.validate().expect("extended registry valid");
        let kbbq = extended
            .resolve_explicit(
                42,
                Point::new(10, 20),
                "dining.bistro",
                "theme.korean_bbq",
                None,
            )
            .expect("resolve korean bbq bistro");
        assert_eq!(
            kbbq.title,
            "Seoul Ember Charcoal Grill (Neighborhood Bistro)"
        );

        // Adding a Dining theme must NOT perturb Lodging or Nightlife digests or resolved picks.
        assert_eq!(
            extended.typology_digest(BuildingTypology::Lodging),
            lodging_before
        );
        assert_eq!(
            extended.typology_digest(BuildingTypology::Nightlife),
            nightlife_before
        );
        assert_eq!(
            extended.resolve_for_site(
                42,
                Point::new(512, -1024),
                BuildingTypology::Lodging,
                TransectZone::T4GeneralUrban,
                EconomicBase::UniversityCivic,
                1,
            ),
            hotel_pick_before
        );

        // Verify midnight-wrapping nightlife hours & union SpaceTraits names.
        let jazz = base
            .resolve_explicit(
                42,
                Point::new(0, 0),
                "nightlife.jazz_bar",
                "theme.jazz_noir",
                None,
            )
            .expect("jazz");
        let traits = base.resolved_trait_names(&jazz);
        assert!(
            traits.contains("LIVE_MUSIC")
                && traits.contains("STAGE_VIEW")
                && traits.contains("LATE_NIGHT")
        );
        let jazz_tier = base.tier("nightlife.jazz_bar").unwrap();
        assert!(jazz_tier.is_open_at(22 * 60));
        assert!(jazz_tier.is_open_at(60));
        assert!(!jazz_tier.is_open_at(14 * 60));
    }

    #[test]
    fn modular_variants_v9a_world_places_all_showcases() {
        let mut f =
            super::super::WorldFeatures::for_version(super::super::REGION_GENERATOR_VERSION);
        f.modular_variants_v1 = true;
        let world = RegionalWorld::with_features(42, super::super::REGION_GENERATOR_VERSION, f)
            .expect("region seed 42 with modular_variants_v1");
        for &(slug, _, _) in SHOWCASE_RECIPES {
            assert!(
                world.modular_variant_by_slug(slug).is_some(),
                "missing placed showcase '{slug}'"
            );
        }
        println!(
            "V9A_SHOWCASES={} TOTAL_PLACED={}",
            SHOWCASE_RECIPES.len(),
            world.modular_variants().len()
        );
    }

    #[test]
    fn modular_variants_v9b_external_dirs_and_cycle_detection() {
        let root =
            std::env::temp_dir().join(format!("survival_lab_ext_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir_ok = root.join("ok");
        fs::create_dir_all(dir_ok.join("z_pack_b")).unwrap();
        fs::create_dir_all(dir_ok.join("a_pack_a")).unwrap();
        fs::write(
            dir_ok.join("a_pack_a/pack.ron"),
            r#"ExtensionPackManifest(schema_version: 1, pack_id: "community.alpha", display_name: "Alpha Pack", version: "1.0.0", depends_on: ["core.v9"])"#,
        )
        .unwrap();
        fs::write(
            dir_ok.join("z_pack_b/pack.ron"),
            r#"ExtensionPackManifest(schema_version: 1, pack_id: "community.beta", display_name: "Beta Pack", version: "1.0.0", depends_on: ["community.alpha"])"#,
        )
        .unwrap();
        let theme_override = r#"[
            ThemeSpec(
                id: "theme.ramen_yokocho",
                display_name: "Ramen Yokocho",
                typologies: [Dining],
                tier_whitelist: ["dining.casual_bistro", "dining.fast_food"],
                enclave_tags: [2],
                economic_bias: [],
                palette: VariantPalette(
                    wall_primary: (0.18, 0.22, 0.30),
                    wall_trim: (0.76, 0.62, 0.42),
                    roof: (0.16, 0.17, 0.20),
                    awning_a: (0.16, 0.24, 0.42),
                    awning_b: (0.94, 0.90, 0.82),
                    floor: (0.46, 0.36, 0.26),
                    accent: (0.86, 0.24, 0.18),
                    seat_upholstery: (0.70, 0.22, 0.18),
                    sign_bg: (0.12, 0.15, 0.22),
                    sign_ink: (0.98, 0.86, 0.44),
                    window_glow: (1.0, 0.82, 0.46),
                ),
                awning: Striped,
                preferred_modules: ["mod.open_grill_bar"],
                menu_tags: ["ramen", "gyoza"],
                ambience_cue: "steam_chatter",
                light_warmth: 0.78,
            ),
        ]"#;
        fs::write(dir_ok.join("z_pack_b/themes.ron"), theme_override).unwrap();
        let reg = VariantRegistry::load_with_extension_dirs(&[dir_ok.as_path()])
            .expect("ordered external drop-in packs load cleanly");
        let ids: Vec<&str> = reg.packs().iter().map(|p| p.pack_id.as_str()).collect();
        assert_eq!(ids, vec!["core.v9", "community.alpha", "community.beta"]);
        assert!(reg.theme("theme.ramen_yokocho").is_some());

        // Cyclic pack graph must fail crisply.
        let dir_cyc = root.join("cyc");
        fs::create_dir_all(dir_cyc.join("p1")).unwrap();
        fs::create_dir_all(dir_cyc.join("p2")).unwrap();
        fs::write(
            dir_cyc.join("p1/pack.ron"),
            r#"ExtensionPackManifest(schema_version: 1, pack_id: "cyc.one", display_name: "Cycle One", version: "1.0.0", depends_on: ["cyc.two"])"#,
        )
        .unwrap();
        fs::write(
            dir_cyc.join("p2/pack.ron"),
            r#"ExtensionPackManifest(schema_version: 1, pack_id: "cyc.two", display_name: "Cycle Two", version: "1.0.0", depends_on: ["cyc.one"])"#,
        )
        .unwrap();
        let err = VariantRegistry::load_with_extension_dirs(&[dir_cyc.as_path()])
            .expect_err("dependency cycle must be rejected");
        assert!(err.contains("cycle"), "unexpected error: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn context_aware_resolution_preserves_none_baseline_and_shifts_by_climate() {
        let reg = core_variant_registry();
        let pt = Point::new(140, -88);
        let base = reg
            .resolve_for_site(
                42,
                pt,
                BuildingTypology::Dining,
                TransectZone::T4GeneralUrban,
                EconomicBase::MetropolitanHub,
                0,
            )
            .expect("base dining variant");
        let base_none = reg
            .resolve_for_site_with_context(
                42,
                pt,
                BuildingTypology::Dining,
                TransectZone::T4GeneralUrban,
                EconomicBase::MetropolitanHub,
                0,
                None,
            )
            .expect("none-context dining variant");
        assert_eq!(base, base_none, "None context must stay 100% bit-identical");

        let arid_ctx = crate::interior_program::preset_desert_botanist_riad().context;
        let cold_ctx = crate::interior_program::preset_alpine_bakers_refuge().context;
        let arid_boost = crate::heuristic_engine::regional_venue_affinity(
            &arid_ctx,
            "theme.middle_eastern",
            "Dining",
        );
        let cold_boost = crate::heuristic_engine::regional_venue_affinity(
            &cold_ctx,
            "theme.middle_eastern",
            "Dining",
        );
        assert!(
            arid_boost > cold_boost,
            "Arid desert context ({arid_boost}) should boost Middle Eastern dining over Alpine ({cold_boost})"
        );
        let resolved_arid = reg.resolve_for_site_with_context(
            42,
            pt,
            BuildingTypology::Dining,
            TransectZone::T4GeneralUrban,
            EconomicBase::MetropolitanHub,
            0,
            Some(&arid_ctx),
        );
        assert!(resolved_arid.is_some());
    }

    #[test]
    fn world_gastronomy_v28_extension_pack_loads_and_resolves_all_new_tiers_and_themes() {
        let pack_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/worldgen/extension_packs_v28");
        let reg = VariantRegistry::load_with_extension_dirs(&[pack_root.as_path()])
            .expect("world_gastronomy_v28 pack must deserialize and validate cleanly");
        assert!(
            reg.packs()
                .iter()
                .any(|p| p.pack_id == "world.gastronomy_culture_v28")
        );
        for tid in [
            "cafe.micro_roastery",
            "nightlife.vinyl_listening_lounge",
            "dining.culinary_atelier",
        ] {
            assert!(reg.tier(tid).is_some(), "missing tier {tid}");
        }
        for thid in [
            "theme.oaxaca_mole_cantina",
            "theme.kyoto_kaiseki_pavilion",
            "theme.levantine_wood_oven",
            "theme.peruvian_cevicheria",
            "theme.alpine_heritage_inn",
            "theme.nordic_fermentation_lab",
            "theme.midnight_vinyl_salon",
        ] {
            assert!(reg.theme(thid).is_some(), "missing theme {thid}");
        }
        let cafe_site = reg.resolve_for_site(
            42,
            Point::new(88, 64),
            BuildingTypology::CafeBakery,
            TransectZone::T5UrbanCenter,
            EconomicBase::MetropolitanHub,
            1,
        );
        assert!(cafe_site.is_some());
    }

    #[test]
    fn modular_washrooms_keep_both_thresholds_and_fit_the_program_on_every_storey() {
        use crate::furnishing::service::ServiceFloor;
        let reg = core_variant_registry();
        let mut seen = BTreeSet::new();
        let mut raised = 0;
        for (id, tier) in reg.tiers().iter().filter(|(_, t)| !t.is_mobile) {
            let Some(theme) = reg.themes().values().find(|t| t.matches_tier(tier)) else {
                continue;
            };
            for (seed, origin) in [(42, Point::new(-113, 234)), (573114, Point::new(98, -121))] {
                let variant = reg
                    .resolve_explicit(seed, origin, id, &theme.id, None)
                    .expect("compatible theme");
                for face in 0..4 {
                    let site = build_variant_site(1, origin, tier, face, variant.clone());
                    let plan = &site.plan;
                    let storeys = plan.resolved_storeys.as_ref().unwrap();
                    for floor in &storeys.floors {
                        let context =
                            || format!("{id} face {face} floor {} seed {seed}", floor.level);
                        let survey = ServiceFloor::new(plan, storeys, floor);
                        let eq = if floor.level == 0 {
                            plan.declared_services(&site.fixtures)
                        } else {
                            raised += 1;
                            plan.fitted_services(floor.level, seed, 400)
                        };
                        let mut approaches = BTreeSet::new();
                        let mut services = Vec::new();
                        for slot in &eq.slots {
                            if !matches!(
                                slot.kind,
                                FixtureKind::Toilet | FixtureKind::Vanity | FixtureKind::Shower
                            ) {
                                continue;
                            }
                            let (side, _) =
                                eq.installation_for(slot).expect("mounted wash service");
                            assert_eq!(side.at.level, floor.level);
                            assert!(
                                floor.props.iter().any(|p| p.point == slot.point),
                                "{}",
                                context()
                            );
                            assert_eq!(
                                floor.cell(side.approach),
                                Some(FloorCellKind::Room(RoomKind::Bath)),
                                "{}",
                                context()
                            );
                            assert!(
                                survey.can_stand(side.approach) && !survey.landing(side.approach),
                                "{}",
                                context()
                            );
                            assert!(
                                approaches.insert(side.approach),
                                "{} shared {:?}",
                                context(),
                                side
                            );
                            services.push(slot.kind);
                        }
                        for required in [FixtureKind::Toilet, FixtureKind::Vanity] {
                            assert!(
                                services.contains(&required),
                                "{} missing {required:?}",
                                context()
                            );
                        }
                        if matches!(
                            tier.typology,
                            BuildingTypology::Lodging | BuildingTypology::Residential
                        ) || floor.level == 0 && tier.typology == BuildingTypology::Industrial
                        {
                            assert!(
                                services.contains(&FixtureKind::Shower),
                                "{} missing shower",
                                context()
                            );
                        }
                        seen.insert(id);
                    }
                }
            }
        }
        assert!(seen.len() >= 15 && raised > 0);
    }

    #[test]
    fn placed_variant_sites_populate_restrooms_beds_and_entertainment_fixtures() {
        let reg = core_variant_registry();
        for &(slug, tier_id, theme_id) in SHOWCASE_RECIPES {
            let tier = reg.tier(tier_id).expect("showcase tier");
            let variant = reg
                .resolve_explicit(42, Point::new(200, 300), tier_id, theme_id, Some(slug))
                .expect("resolve showcase");
            let site = build_variant_site(1, Point::new(200, 300), tier, 0, variant);
            assert!(
                !site.plan.props.is_empty(),
                "variant {slug} must populate plan.props"
            );
            assert!(
                !site.fixtures.is_empty(),
                "variant {slug} must populate site.fixtures"
            );
            if !site.is_open_air && tier.footprint_m.0 >= 6 && tier.footprint_m.1 >= 6 {
                assert!(
                    site.plan
                        .room_tiles
                        .iter()
                        .any(|&(_, r)| r == RoomKind::Bath),
                    "enclosed variant {slug} missing RoomKind::Bath"
                );
                assert!(
                    site.fixtures.iter().any(|f| f.kind == FixtureKind::Toilet),
                    "enclosed variant {slug} missing Toilet"
                );
                assert!(
                    site.fixtures.iter().any(|f| f.kind == FixtureKind::Vanity),
                    "enclosed variant {slug} missing Vanity"
                );
            }
            if tier.typology == BuildingTypology::Nightlife {
                assert!(
                    site.fixtures
                        .iter()
                        .any(|f| f.kind == FixtureKind::StageSeat),
                    "nightlife variant {slug} missing StageSeat"
                );
                assert!(
                    site.fixtures
                        .iter()
                        .any(|f| f.kind == FixtureKind::ArcadeCabinet),
                    "nightlife variant {slug} missing ArcadeCabinet"
                );
            }
            if tier.typology == BuildingTypology::Residential {
                assert!(
                    !site.plan.dwellings.is_empty(),
                    "residential variant {slug} missing dwelling"
                );
                assert!(site.fixtures.iter().any(|f| f.kind == FixtureKind::Shower));
                assert!(site.fixtures.iter().any(|f| f.kind == FixtureKind::Bed));
            }
        }
    }
}
