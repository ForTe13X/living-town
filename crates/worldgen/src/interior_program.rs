//! Functional-Utilitarian & Constraint-Driven Procedural Interior Synthesis Engine (`Report 31` + `Report 32`).
//!
//! Implements the Deleuze & Guattari **Double-Pincer Assemblage** architecture:
//! - **Pincer 1 (Form of Content):** [`PhysicalShell`] — immutable legacy shell in Adaptive-Reuse mode
//!   (fixed columns, fixed window faces, fixed plumbing wet riser) or climate/lithology-derived shell in
//!   Greenfield mode.
//! - **Pincer 2 (Form of Expression):** [`LocalAssemblageContext`] → [`FunctionalProgram`] — occupants,
//!   per-occupant step-free accessibility, modesty norms, acoustics, supply autonomy, and ethics.
//! - **Abstract Machine:** 6 physically utility-gated [`MorphologyOperator`]s selected via Constrained
//!   Pareto Novelty (`0%` chaotic nonsense operators), materialized across 3D [`SubDeckLayer`]s using
//!   strict thin-edge [`FloorEdge`] partitions (zero wall-cell area loss) and verified by an inline
//!   compile-time proof gate (`H02..H09`, `H_StepFree`, headroom, riser tether, daylight depth).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::heuristic_engine::{
    AgeBracket, BiomeClimateKind, CrossDomainAssemblage, CultureAxis, HouseholdGroupKind,
    HouseholdProgramSeed, IdeologyAxis, LocalAssemblageContext, OccupantMember, VocationKind,
    derive_culinary_profile, derive_leisure_profile, derive_material_palette,
    derive_street_deficit_commerce,
};
use crate::region::LithologyKind;
use crate::regional::EconomicBase;
use crate::storeys::{
    FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan, MIN_LOFT_SLEEP_HEADROOM_M,
    MIN_STANDING_HEADROOM_M, MIN_UNDERPLINTH_STORAGE_M, SpatialEdge, SpatialEdgeKind, SpatialGraph,
    SpatialZone, StoreyPosition, SubDeckLayer, VerticalPortal, VerticalPortalKind,
};
use crate::{Point, PropRole, PropSlot, RoomKind};

// ---------------------------------------------------------------------------
// 1. Exact Engine SpaceTraits Bitmasks (Synced 1:1 with `sandbox_world::commonsense::SpaceTraits`)
// ---------------------------------------------------------------------------

pub mod space_traits {
    pub const NONE: u64 = 0;
    pub const OVERHEAD_SHELTER: u64 = 1 << 0;
    pub const ENCLOSED_INDOOR: u64 = 1 << 1;
    pub const SEAT_SUPPORT: u64 = 1 << 2;
    pub const TABLE_SUPPORT: u64 = 1 << 3;
    pub const SUPINE_SUPPORT: u64 = 1 << 4;
    pub const PRIVATE_ENCLOSURE: u64 = 1 << 5;
    pub const EXCLUSIVE_SLOT: u64 = 1 << 6;
    pub const GARMENT_STORAGE: u64 = 1 << 7;
    pub const PLUMBING_HYGIENE: u64 = 1 << 8;
    pub const PLUMBING_BASIN: u64 = 1 << 9;
    pub const PLUMBING_TOILET: u64 = 1 << 10;
    pub const COOKING_HEAT: u64 = 1 << 11;
    pub const COLD_STORAGE: u64 = 1 << 12;
    pub const HOME_DWELLING: u64 = 1 << 13;
    pub const WORKPLACE_ZONE: u64 = 1 << 14;
    pub const PUBLIC_ZONE: u64 = 1 << 15;
    pub const RESTRICTED_STAFF: u64 = 1 << 16;
    pub const QUIET_NORM: u64 = 1 << 17;
    pub const VEHICLE_CABIN: u64 = 1 << 18;
    pub const POWERED: u64 = 1 << 19;
    pub const WATER_ACTIVE: u64 = 1 << 20;
    pub const FORMAL_VENUE: u64 = 1 << 21;
    pub const ATHLETIC_VENUE: u64 = 1 << 22;
    pub const SANITARY_HAZARD: u64 = 1 << 23;
    pub const THIRD_PLACE: u64 = 1 << 24;
    pub const CIVIC_COMMONS: u64 = 1 << 25;
    pub const TRANSIT_WAIT: u64 = 1 << 26;
    pub const SCHOOL_ZONE: u64 = 1 << 27;
    pub const CO_DINING: u64 = 1 << 28;
    pub const QUIET_RESIDENTIAL: u64 = 1 << 29;
    pub const LIVE_MUSIC: u64 = 1 << 30;
    pub const STAGE_VIEW: u64 = 1 << 31;
    pub const DANCE_FLOOR: u64 = 1 << 32;
    pub const DRIVE_THRU: u64 = 1 << 33;
    pub const MOBILE_VENDOR: u64 = 1 << 34;
    pub const OUTDOOR_PATIO: u64 = 1 << 35;
    pub const POOL_SPA: u64 = 1 << 36;
    pub const VALET_ARRIVAL: u64 = 1 << 37;
    pub const LATE_NIGHT: u64 = 1 << 38;
    pub const DRESS_SMART: u64 = 1 << 39;

    #[inline]
    pub const fn has(mask: u64, bits: u64) -> bool {
        (mask & bits) == bits
    }
}

// ---------------------------------------------------------------------------
// 2. Pincer 1 (PhysicalShell) & Solver Configuration
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum CardinalSide {
    North,
    South,
    East,
    West,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalShell {
    pub shell_id: String,
    pub inner_w: i32,
    pub inner_d: i32,
    pub ceiling_h_m: f32,
    pub wall_thickness_m: f32,
    pub lithology: LithologyKind,
    pub street_door: Point,
    /// Fixed exterior window placements `(side, tile_index_along_side)`.
    pub window_edges: Vec<(CardinalSide, i32)>,
    /// Immutable interior structural grid columns (`StructuralGrid`).
    pub fixed_columns: Vec<Point>,
    /// Fixed plumbing stack (`RiserCore::PlumbingWetWall`), tethered `<= 4 m` in Adaptive Reuse.
    pub wet_riser: Option<Point>,
    pub allow_cellar: bool,
    pub allow_courtyard_cutout: bool,
    pub is_adaptive_reuse: bool,
    pub legacy_archetype: String,
}

impl PhysicalShell {
    pub fn raw_walkable_area(&self) -> usize {
        (self.inner_w.max(0) as usize * self.inner_d.max(0) as usize)
            .saturating_sub(self.fixed_columns.len())
    }

    pub fn has_south_window(&self) -> bool {
        self.window_edges
            .iter()
            .any(|(side, _)| *side == CardinalSide::South)
    }

    pub fn window_tiles(&self) -> Vec<Point> {
        self.window_edges
            .iter()
            .map(|&(side, idx)| match side {
                CardinalSide::South => Point::new(idx.clamp(0, self.inner_w - 1), 0),
                CardinalSide::North => Point::new(idx.clamp(0, self.inner_w - 1), self.inner_d - 1),
                CardinalSide::West => Point::new(0, idx.clamp(0, self.inner_d - 1)),
                CardinalSide::East => Point::new(self.inner_w - 1, idx.clamp(0, self.inner_d - 1)),
            })
            .collect()
    }
}

/// All 8 Report 32 hardened solver controls (all `true` by default; toggleable for A/B ablation tests).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SolverConfig {
    pub use_thin_edges: bool,
    pub enable_subdeck_layers: bool,
    pub guard_step_free_operators: bool,
    pub split_wet_core_for_multi: bool,
    pub dual_shower_for_large_family: bool,
    pub pareto_gate_novelty: bool,
    pub local_offgrid_power_bridge: bool,
    pub enforce_riser_tether: bool,
    pub invert_single_aspect_daylight: bool,
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self {
            use_thin_edges: true,
            enable_subdeck_layers: true,
            guard_step_free_operators: true,
            split_wet_core_for_multi: true,
            dual_shower_for_large_family: true,
            pareto_gate_novelty: true,
            local_offgrid_power_bridge: true,
            enforce_riser_tether: true,
            invert_single_aspect_daylight: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum WetCoreMode {
    Combined,
    SplitWcVanity,
    DoubleWc,
    Full2Wc2Sh,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum MorphologyOperator {
    ThermalCoreWrap,
    VerticalSplitPlinth,
    IntrovertedCisternCourt,
    AcousticBoxInBox,
    ConvertibleTimeShare,
    LivingGreenhouseWall,
}

impl MorphologyOperator {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ThermalCoreWrap => "ThermalCoreWrap",
            Self::VerticalSplitPlinth => "VerticalSplitPlinth",
            Self::IntrovertedCisternCourt => "IntrovertedCisternCourt",
            Self::AcousticBoxInBox => "AcousticBoxInBox",
            Self::ConvertibleTimeShare => "ConvertibleTimeShare",
            Self::LivingGreenhouseWall => "LivingGreenhouseWall",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionalProgram {
    pub required_beds: u8,
    /// Per-occupant accessibility count (`Report 32 Fix #8`): reserves ground step-free beds for
    /// frail/retired members while letting able-bodied housemates use overhanging loft pods.
    pub step_free_beds_required: u8,
    pub required_dining_seats: u8,
    pub supply_days: u8,
    pub step_free_required: bool,
    pub wet_core_mode: WetCoreMode,
    pub needs_acoustic_isolation: bool,
    pub needs_mudroom_vestibule: bool,
    pub needs_offgrid_water: bool,
    pub needs_offgrid_thermal: bool,
    pub needs_root_cellar: bool,
    pub needs_food_greenhouse: bool,
    pub needs_vocation_space: Option<VocationKind>,
    pub modesty_min_hops: u8,
    pub min_required_area_m2: f32,
    pub social_core_share: f32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum InteriorZoneRole {
    Entry,
    BathWc,
    BathWc2,
    BathShower,
    BathShower2,
    Vanity,
    Kitchen,
    HearthCore,
    LivingDining,
    Sleep,
    VocationBooth,
    CisternCourt,
    CellarLarder,
    StoragePlinth,
    GreenhouseWall,
}

impl InteriorZoneRole {
    pub const fn to_room_kind(self) -> RoomKind {
        match self {
            Self::Entry => RoomKind::Circulation,
            Self::BathWc | Self::BathWc2 | Self::BathShower | Self::BathShower2 | Self::Vanity => {
                RoomKind::Bath
            }
            Self::Kitchen | Self::HearthCore => RoomKind::Kitchen,
            Self::LivingDining | Self::CisternCourt => RoomKind::Living,
            Self::Sleep => RoomKind::Rest,
            Self::VocationBooth | Self::GreenhouseWall => RoomKind::Workshop,
            Self::CellarLarder | Self::StoragePlinth => RoomKind::Storage,
        }
    }

    pub const fn static_name(self) -> &'static str {
        match self {
            Self::Entry => "Entry",
            Self::BathWc => "BathWC",
            Self::BathWc2 => "BathWC2",
            Self::BathShower => "BathShower",
            Self::BathShower2 => "BathShower2",
            Self::Vanity => "Vanity",
            Self::Kitchen => "Kitchen",
            Self::HearthCore => "HearthCore",
            Self::LivingDining => "LivingDining",
            Self::Sleep => "Sleep",
            Self::VocationBooth => "VocationBooth",
            Self::CisternCourt => "CisternCourt",
            Self::CellarLarder => "CellarLarder",
            Self::StoragePlinth => "StoragePlinth",
            Self::GreenhouseWall => "GreenhouseWall",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum InteriorPropKind {
    CoatRack,
    BootTray,
    StoneCisternBasin,
    CourtyardBench,
    MasonryHearthOven,
    PrepCounter,
    FirewoodRack,
    AcousticBaffleDesk,
    PracticeChair,
    Toilet,
    Shower,
    Basin,
    BasinVanity,
    DoubleBasinVanity,
    Stove,
    FridgeLarder,
    TieredHydroponicRack,
    SeedBench,
    LoftFutonBed,
    TimberLoftBed,
    MezzanineCot,
    Bed,
    StepFreeMurphyBed,
    ReadingLamp,
    WoolChest,
    Wardrobe,
    CompactWardrobe,
    RollOutStorageBay,
    CommunalDiningTable,
    ConvertibleDropLeafTable,
    VocationBench,
    OverheadGantryRack,
    RootCellarShelves,
    FermentationCrocks,
}

impl InteriorPropKind {
    pub const fn is_bed(self) -> bool {
        matches!(
            self,
            Self::LoftFutonBed
                | Self::TimberLoftBed
                | Self::MezzanineCot
                | Self::Bed
                | Self::StepFreeMurphyBed
        )
    }

    pub const fn to_prop_role(self) -> PropRole {
        match self {
            Self::LoftFutonBed
            | Self::TimberLoftBed
            | Self::MezzanineCot
            | Self::Bed
            | Self::StepFreeMurphyBed => PropRole::Cot,
            Self::CommunalDiningTable
            | Self::ConvertibleDropLeafTable
            | Self::AcousticBaffleDesk
            | Self::SeedBench => PropRole::Table,
            Self::PracticeChair | Self::CourtyardBench => PropRole::Chair,
            Self::MasonryHearthOven
            | Self::PrepCounter
            | Self::Stove
            | Self::Basin
            | Self::BasinVanity
            | Self::DoubleBasinVanity
            | Self::VocationBench => PropRole::Counter,
            _ => PropRole::Shelf,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InteriorPropSpec {
    pub kind: InteriorPropKind,
    pub tile: Point,
    pub seats: u8,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum InteriorEdgeKind {
    Open,
    Wall,
    Window,
    Door,
    AcousticWall,
    ThermalFlue,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct SynthesizedFloorEdge {
    pub layer: SubDeckLayer,
    pub a: Point,
    pub b: Point,
    pub kind: InteriorEdgeKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SynthesizedSpatialEdge {
    pub from_zone: usize,
    pub to_zone: usize,
    pub kind: SpatialEdgeKind,
    pub tile_from: Point,
    pub tile_to: Point,
    pub bidirectional: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InteriorZone {
    pub zone_id: usize,
    pub name: String,
    pub role: InteriorZoneRole,
    pub layer: SubDeckLayer,
    pub elevation_m: f32,
    pub ceiling_h_m: f32,
    pub cells: Vec<Point>,
    pub traits: u64,
    pub props: Vec<InteriorPropSpec>,
    pub initial_stock: Vec<String>,
    pub is_atrium_void: bool,
    pub is_open_sky: bool,
    pub acoustic_isolation_db: f32,
    pub thermal_bonus_c: f32,
    pub convertible_modes: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EnergyBreakdown {
    pub e_thermal: f32,
    pub e_flow: f32,
    pub e_daylight: f32,
    pub e_budget: f32,
    pub novelty_bonus: f32,
    pub total_soft_e: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofReport {
    pub passed: bool,
    pub hard_violations: Vec<String>,
    pub warnings: Vec<String>,
    pub nonsense_operators: Vec<String>,
    pub reachable_zone_count: usize,
    pub total_zone_count: usize,
    pub max_riser_dist_m: i32,
    pub daylight_max_depth_m: i32,
    pub ground_walkable_m2: usize,
    pub total_effective_m2: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SynthesizedInterior {
    pub case_id: String,
    pub seed_32b: HouseholdProgramSeed,
    pub context: LocalAssemblageContext,
    pub shell: PhysicalShell,
    pub program: FunctionalProgram,
    pub applied_operators: Vec<MorphologyOperator>,
    pub rejected_operators: Vec<(MorphologyOperator, String)>,
    pub zones: Vec<InteriorZone>,
    pub spatial_graph: SpatialGraph,
    pub spatial_edges: Vec<SynthesizedSpatialEdge>,
    pub vertical_portals: Vec<VerticalPortal>,
    pub floor_edges: Vec<SynthesizedFloorEdge>,
    pub energy: EnergyBreakdown,
    pub cross_domain: CrossDomainAssemblage,
    pub proof: ProofReport,
    pub has_local_power_bridge: bool,
    pub has_local_water_catchment: bool,
    pub solve_time_us: u64,
}

impl SynthesizedInterior {
    /// Deterministic 16-hex `blake3` structural signature across shell, operators, zones, and traits.
    pub fn canonical_signature(&self) -> String {
        let mut h = blake3::Hasher::new();
        h.update(
            format!(
                "shell={}x{}x{:.1}|ops=",
                self.shell.inner_w, self.shell.inner_d, self.shell.ceiling_h_m
            )
            .as_bytes(),
        );
        for op in &self.applied_operators {
            h.update(op.label().as_bytes());
            h.update(b",");
        }
        let mut sorted: Vec<&InteriorZone> = self.zones.iter().collect();
        sorted.sort_by(|a, b| {
            (a.layer.level(), a.role, a.cells.as_slice()).cmp(&(
                b.layer.level(),
                b.role,
                b.cells.as_slice(),
            ))
        });
        for z in sorted {
            h.update(format!("|{}@{}[", z.role.static_name(), z.layer.level()).as_bytes());
            for c in &z.cells {
                h.update(format!("{}:{};", c.x, c.y).as_bytes());
            }
            h.update(format!("]T={}", z.traits).as_bytes());
        }
        let hex = h.finalize().to_hex();
        hex.as_str()[..16].to_owned()
    }

    /// Materialize thin-edge [`FloorPlan`]s (one per populated [`SubDeckLayer`]) with zero wall cells.
    pub fn to_floor_plans(&self, origin: Point) -> Vec<FloorPlan> {
        let mut by_layer: BTreeMap<i8, (BTreeMap<Point, RoomKind>, Vec<PropSlot>)> =
            BTreeMap::new();
        for z in &self.zones {
            if z.role == InteriorZoneRole::StoragePlinth {
                continue;
            }
            let entry = by_layer.entry(z.layer.level()).or_default();
            let rk = z.role.to_room_kind();
            for &c in &z.cells {
                let wp = Point::new(origin.x + c.x, origin.y + c.y);
                entry.0.insert(wp, rk);
            }
            for p in &z.props {
                let wp = Point::new(origin.x + p.tile.x, origin.y + p.tile.y);
                entry.1.push(PropSlot {
                    point: wp,
                    role: p.kind.to_prop_role(),
                    facing: 0,
                });
            }
        }
        let mut plans = Vec::with_capacity(by_layer.len());
        for (level, (cell_map, props)) in by_layer {
            let cells: Vec<FloorCell> = cell_map
                .into_iter()
                .map(|(point, rk)| FloorCell {
                    point,
                    kind: FloorCellKind::Room(rk),
                })
                .collect();
            let mut edges = Vec::new();
            for e in &self.floor_edges {
                if e.layer.level() != level {
                    continue;
                }
                let kind = match e.kind {
                    InteriorEdgeKind::Open => continue,
                    InteriorEdgeKind::Wall
                    | InteriorEdgeKind::AcousticWall
                    | InteriorEdgeKind::ThermalFlue => FloorEdgeKind::Wall,
                    InteriorEdgeKind::Window => FloorEdgeKind::Window,
                    InteriorEdgeKind::Door => FloorEdgeKind::Door {
                        anchor: Point::new(origin.x + e.a.x, origin.y + e.a.y),
                    },
                };
                let wa = Point::new(origin.x + e.a.x, origin.y + e.a.y);
                let wb = Point::new(origin.x + e.b.x, origin.y + e.b.y);
                if wa.x.abs_diff(wb.x) + wa.y.abs_diff(wb.y) == 1 {
                    edges.push(FloorEdge::new(wa, wb, kind));
                }
            }
            edges.sort_unstable();
            edges.dedup_by(|a, b| a.a == b.a && a.b == b.b);
            plans.push(FloorPlan {
                edges,
                level,
                cells,
                props,
            });
        }
        plans
    }
}

// ---------------------------------------------------------------------------
// 3. Stage 1: Functional Demand Compiler
// ---------------------------------------------------------------------------

pub fn compile_functional_program(
    ctx: &LocalAssemblageContext,
    shell: &PhysicalShell,
    cfg: SolverConfig,
) -> FunctionalProgram {
    let n = ctx.members.len().max(1) as u8;
    let retiree_count = ctx.members.iter().filter(|m| m.needs_step_free()).count() as u8;
    let has_retiree = retiree_count > 0;

    let (required_beds, step_free_beds_required) = match (ctx.household_kind, n) {
        (HouseholdGroupKind::Couple, 2) => (1, u8::from(has_retiree)),
        (HouseholdGroupKind::Family, m) if m >= 3 => {
            let rb = (m - 1).max(2);
            (rb, rb.min(retiree_count))
        }
        _ => (n, n.min(retiree_count)),
    };

    let hosp_margin = match ctx.ideology {
        IdeologyAxis::CivicCommunitarian => 2,
        _ if ctx.wealth_01 > 0.55 => 1,
        _ => 0,
    };
    let required_dining_seats = n.saturating_add(hosp_margin);
    let supply_days = if ctx.sustainability_01 >= 0.45 {
        (3.0 + 27.0 * ctx.sustainability_01)
            .round()
            .clamp(3.0, 30.0) as u8
    } else if ctx.transect_zone <= 3 {
        7
    } else {
        3
    };

    let raw_area = shell.raw_walkable_area();
    let wet_core_mode = if cfg.split_wet_core_for_multi {
        if n >= 4 && cfg.dual_shower_for_large_family && raw_area >= 36 {
            WetCoreMode::Full2Wc2Sh
        } else if n >= 4 && raw_area >= 30 {
            WetCoreMode::DoubleWc
        } else if (n >= 3 || ctx.household_kind == HouseholdGroupKind::Roommates) && raw_area >= 24
        {
            WetCoreMode::SplitWcVanity
        } else {
            WetCoreMode::Combined
        }
    } else {
        WetCoreMode::Combined
    };

    let noisy_voc = ctx
        .members
        .iter()
        .any(|m| m.vocation.is_noisy() || m.noise_hobby);
    let needs_mudroom_vestibule = ctx.temperature_c <= 4.0
        || matches!(
            ctx.biome,
            BiomeClimateKind::Alpine | BiomeClimateKind::TemperateWet
        );
    let needs_offgrid_water = ctx.sustainability_01 >= 0.55 || ctx.aridity_01 >= 0.60;
    let needs_offgrid_thermal = ctx.temperature_c <= 4.0
        && (ctx.sustainability_01 >= 0.45 || ctx.biome == BiomeClimateKind::Alpine);
    let needs_root_cellar = shell.allow_cellar
        && (ctx.sustainability_01 >= 0.55 || ctx.temperature_c <= 2.0 || ctx.aridity_01 >= 0.65);
    let has_botanist = ctx
        .members
        .iter()
        .any(|m| m.vocation == VocationKind::Botanist);
    let needs_food_greenhouse =
        (ctx.sustainability_01 >= 0.60 || has_botanist) && shell.has_south_window();

    let needs_vocation_space = ctx
        .members
        .iter()
        .find(|m| m.vocation.is_dedicated_craft())
        .map(|m| m.vocation);

    let modesty_min_hops = if matches!(
        ctx.culture,
        CultureAxis::Mediterranean | CultureAxis::EastAsian | CultureAxis::WestAfrican
    ) || ctx.ideology == IdeologyAxis::Traditionalist
    {
        2
    } else {
        1
    };

    let bath_m2 = match wet_core_mode {
        WetCoreMode::Full2Wc2Sh => 8.0,
        WetCoreMode::DoubleWc => 6.0,
        WetCoreMode::SplitWcVanity => 5.0,
        WetCoreMode::Combined => 3.0,
    };
    let sleep_m2 = 4.0 * f32::from(required_beds);
    let kitchen_m2 = if supply_days >= 14 { 4.0 } else { 3.0 };
    let living_m2 = 4.0 + 1.5 * f32::from(required_dining_seats);
    let voc_m2 = match needs_vocation_space {
        Some(VocationKind::Tinkerer | VocationKind::Baker | VocationKind::Cellist) => 6.0,
        Some(_) => 4.0,
        None => 0.0,
    };
    let entry_m2 = if needs_mudroom_vestibule { 3.0 } else { 2.0 };
    let min_required_area_m2 = bath_m2 + sleep_m2 + kitchen_m2 + living_m2 + voc_m2 + entry_m2;

    let social_core_share = match ctx.ideology {
        IdeologyAxis::CivicCommunitarian => 0.36,
        IdeologyAxis::AvantGarde => 0.20,
        _ => 0.28,
    };

    FunctionalProgram {
        required_beds,
        step_free_beds_required,
        required_dining_seats,
        supply_days,
        step_free_required: has_retiree,
        wet_core_mode,
        needs_acoustic_isolation: noisy_voc,
        needs_mudroom_vestibule,
        needs_offgrid_water,
        needs_offgrid_thermal,
        needs_root_cellar,
        needs_food_greenhouse,
        needs_vocation_space,
        modesty_min_hops,
        min_required_area_m2,
        social_core_share,
    }
}

// ---------------------------------------------------------------------------
// 4. Stage 2 & 3: Constrained Pareto Morphology Operator Selector
// ---------------------------------------------------------------------------

pub fn select_morphology_operators(
    ctx: &LocalAssemblageContext,
    shell: &PhysicalShell,
    prog: &FunctionalProgram,
    cfg: SolverConfig,
) -> (
    Vec<MorphologyOperator>,
    Vec<(MorphologyOperator, String)>,
    EnergyBreakdown,
) {
    let raw_area = shell.raw_walkable_area();
    let eff_2d_area = if cfg.use_thin_edges {
        raw_area as f32
    } else {
        raw_area as f32 * 0.62
    };
    let area_deficit = (prog.min_required_area_m2 - eff_2d_area).max(0.0);
    let can_mezz = cfg.enable_subdeck_layers
        && shell.ceiling_h_m >= (SubDeckLayer::Mezzanine.elevation_m() + MIN_LOFT_SLEEP_HEADROOM_M);
    let can_plinth = cfg.enable_subdeck_layers
        && shell.ceiling_h_m >= (SubDeckLayer::Plinth.elevation_m() + MIN_STANDING_HEADROOM_M);
    let has_south_win = shell.has_south_window();

    let mut selected = Vec::new();
    let mut rejected = Vec::new();
    let mut e_therm = 0.0_f32;
    let mut e_flow = 0.0_f32;
    let mut e_day = 0.0_f32;
    let mut e_econ = 0.0_f32;
    let mut novelty = 0.0_f32;

    // 1. ThermalCoreWrap
    let mut therm_gain = ((8.0 - ctx.temperature_c) / 18.0).max(0.0)
        * if prog.needs_offgrid_thermal { 1.2 } else { 0.7 };
    if prog.needs_vocation_space == Some(VocationKind::Baker) && ctx.temperature_c <= 8.0 {
        therm_gain += 0.45;
    }
    if !cfg.pareto_gate_novelty && ctx.eccentricity_01 >= 0.72 {
        selected.push(MorphologyOperator::ThermalCoreWrap);
        novelty += 0.85 * ctx.eccentricity_01;
        if ctx.temperature_c > 24.0 {
            e_therm += 4.5;
        }
    } else if therm_gain >= 0.42 && shell.inner_w >= 5 && shell.inner_d >= 5 {
        selected.push(MorphologyOperator::ThermalCoreWrap);
        e_therm -= 2.4 * therm_gain;
        novelty += 0.55 * ctx.eccentricity_01;
    } else {
        rejected.push((
            MorphologyOperator::ThermalCoreWrap,
            format!("insufficient_cold_gain({therm_gain:.2})_or_small_span"),
        ));
    }

    // 2. IntrovertedCisternCourt
    let arid_gain = ctx.aridity_01
        * ((ctx.temperature_c - 18.0) / 22.0).max(0.0)
        * if prog.needs_offgrid_water { 1.25 } else { 0.8 };
    if !cfg.pareto_gate_novelty && ctx.eccentricity_01 >= 0.78 && raw_area >= 20 {
        selected.push(MorphologyOperator::IntrovertedCisternCourt);
        novelty += 0.90 * ctx.eccentricity_01;
        if ctx.temperature_c < 10.0 || raw_area < 45 {
            e_therm += 4.0;
            e_flow += 3.0;
        }
    } else if arid_gain >= 0.48
        && shell.allow_courtyard_cutout
        && shell.inner_w >= 7
        && shell.inner_d >= 7
        && raw_area >= 48
    {
        selected.push(MorphologyOperator::IntrovertedCisternCourt);
        e_therm -= 2.8 * arid_gain;
        e_day -= 1.4;
        novelty += 0.65 * ctx.eccentricity_01;
    } else {
        let reason = if !shell.allow_courtyard_cutout {
            "no_courtyard_cutout".to_owned()
        } else if raw_area < 48 {
            "footprint_lt_48m2".to_owned()
        } else {
            format!("insufficient_arid_gain({arid_gain:.2})")
        };
        rejected.push((MorphologyOperator::IntrovertedCisternCourt, reason));
    }

    // 3. AcousticBoxInBox
    if prog.needs_acoustic_isolation && raw_area <= 56 {
        if can_mezz || raw_area >= 24 {
            selected.push(MorphologyOperator::AcousticBoxInBox);
            e_flow -= 0.8;
            novelty += 0.75 * ctx.eccentricity_01;
        } else {
            rejected.push((
                MorphologyOperator::AcousticBoxInBox,
                format!("ceiling_too_low({:.1}m)_for_booth_roof", shell.ceiling_h_m),
            ));
        }
    } else if !cfg.pareto_gate_novelty && ctx.eccentricity_01 >= 0.82 {
        selected.push(MorphologyOperator::AcousticBoxInBox);
        novelty += 0.80 * ctx.eccentricity_01;
    } else {
        rejected.push((
            MorphologyOperator::AcousticBoxInBox,
            "no_noisy_vocation_or_large_house".to_owned(),
        ));
    }

    // 4. VerticalSplitPlinth (Per-occupant accessibility guard!)
    let all_beds_must_be_stepfree =
        prog.step_free_required && prog.step_free_beds_required >= prog.required_beds;
    let has_core = selected.contains(&MorphologyOperator::ThermalCoreWrap);
    let has_booth = selected.contains(&MorphologyOperator::AcousticBoxInBox);
    let thermal_loft_bonus = has_core && ctx.temperature_c <= 0.0 && can_mezz;
    let wants_vertical = area_deficit > 1.5
        || (prog.required_beds >= 3 && shell.ceiling_h_m >= 3.6)
        || (has_booth && can_mezz)
        || thermal_loft_bonus
        || (raw_area <= 30 && prog.required_beds >= 1);

    if wants_vertical {
        if !cfg.enable_subdeck_layers {
            rejected.push((
                MorphologyOperator::VerticalSplitPlinth,
                "subdeck_layers_disabled".to_owned(),
            ));
        } else if !(can_mezz || can_plinth) {
            rejected.push((
                MorphologyOperator::VerticalSplitPlinth,
                format!("headroom_insufficient({:.2}m)", shell.ceiling_h_m),
            ));
        } else if all_beds_must_be_stepfree && cfg.guard_step_free_operators {
            rejected.push((
                MorphologyOperator::VerticalSplitPlinth,
                "blocked_for_sleep_by_Retiree_H_StepFree->routed_to_ConvertibleTimeShare"
                    .to_owned(),
            ));
        } else {
            selected.push(MorphologyOperator::VerticalSplitPlinth);
            e_flow -= 1.2;
            e_econ -= 0.9;
            if thermal_loft_bonus {
                e_therm -= 1.1;
            }
            novelty += 0.65 * ctx.eccentricity_01;
        }
    } else {
        rejected.push((
            MorphologyOperator::VerticalSplitPlinth,
            "adequate_2d_footprint".to_owned(),
        ));
    }

    // 5. ConvertibleTimeShare
    let needs_timeshare = area_deficit > 1.0
        || ctx.wealth_01 < 0.35
        || (prog.step_free_required && area_deficit > 0.0)
        || raw_area <= 30;
    if needs_timeshare {
        selected.push(MorphologyOperator::ConvertibleTimeShare);
        e_econ -= 1.4;
        novelty += 0.45 * ctx.eccentricity_01;
    } else {
        rejected.push((
            MorphologyOperator::ConvertibleTimeShare,
            "sufficient_area_and_budget".to_owned(),
        ));
    }

    // 6. LivingGreenhouseWall
    if prog.needs_food_greenhouse && has_south_win && raw_area >= 20 {
        selected.push(MorphologyOperator::LivingGreenhouseWall);
        e_day -= 0.6;
        e_econ -= 1.1;
        novelty += 0.60 * ctx.eccentricity_01;
    } else if !cfg.pareto_gate_novelty && ctx.eccentricity_01 >= 0.85 {
        selected.push(MorphologyOperator::LivingGreenhouseWall);
        novelty += 0.70 * ctx.eccentricity_01;
    } else {
        rejected.push((
            MorphologyOperator::LivingGreenhouseWall,
            "no_south_glazing_or_low_sustainability".to_owned(),
        ));
    }

    let has_vert = selected.contains(&MorphologyOperator::VerticalSplitPlinth);
    let has_ts = selected.contains(&MorphologyOperator::ConvertibleTimeShare);
    if !has_vert && !has_ts {
        e_flow += 0.12 * area_deficit;
    }
    let total_soft_e = e_therm + e_flow + e_day + e_econ - 0.85 * novelty;
    let energy = EnergyBreakdown {
        e_thermal: e_therm,
        e_flow,
        e_daylight: e_day,
        e_budget: e_econ,
        novelty_bonus: novelty,
        total_soft_e,
    };
    (selected, rejected, energy)
}

// ---------------------------------------------------------------------------
// 5. Stage 4: Exact 1.0 m Tile + Sub-Deck Spatial Instantiator
// ---------------------------------------------------------------------------

#[inline]
fn manhattan(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

fn neighbors4(p: Point, w: i32, d: i32) -> impl Iterator<Item = Point> {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter_map(move |(dx, dy)| {
            let nx = p.x + dx;
            let ny = p.y + dy;
            (nx >= 0 && nx < w && ny >= 0 && ny < d).then_some(Point::new(nx, ny))
        })
}

fn claim_connected_patch(
    free: &mut BTreeSet<Point>,
    seed_pref: Point,
    target_n: usize,
    w: i32,
    d: i32,
    prefer_max_y: bool,
    prefer_min_y: bool,
) -> Vec<Point> {
    if free.is_empty() || target_n == 0 {
        return Vec::new();
    }
    let score = |p: Point| -> (i32, i32, i32) {
        let dist4 = manhattan(p, seed_pref) * 4;
        let bias = if prefer_max_y {
            -p.y
        } else if prefer_min_y {
            p.y
        } else {
            0
        };
        (dist4 + bias, p.y, p.x)
    };
    let Some(&start) = free.iter().min_by_key(|&&p| score(p)) else {
        return Vec::new();
    };
    let mut patch = vec![start];
    let mut patch_set = BTreeSet::from([start]);
    while patch.len() < target_n {
        let mut frontier = BTreeSet::new();
        for &q in &patch {
            for nb in neighbors4(q, w, d) {
                if free.contains(&nb) && !patch_set.contains(&nb) {
                    frontier.insert(nb);
                }
            }
        }
        let Some(&nxt) = frontier.iter().min_by_key(|&&p| {
            let adj = neighbors4(p, w, d)
                .filter(|nb| patch_set.contains(nb))
                .count() as i32;
            (-adj, manhattan(p, seed_pref), p.y, p.x)
        }) else {
            break;
        };
        patch.push(nxt);
        patch_set.insert(nxt);
    }
    for &p in &patch {
        free.remove(&p);
    }
    patch
}

fn derive_utility_flags(
    ctx: &LocalAssemblageContext,
    prog: &FunctionalProgram,
    cfg: SolverConfig,
) -> (u64, Vec<String>, bool, bool) {
    let mut stock = Vec::new();
    let has_water_catchment = prog.needs_offgrid_water;
    let has_power_bridge = cfg.local_offgrid_power_bridge
        && (prog.needs_offgrid_thermal || ctx.sustainability_01 >= 0.55);

    if !ctx.grid_outage_mode {
        if has_water_catchment {
            stock.push("roof_catchment_cistern_filter".to_owned());
        }
        if has_power_bridge {
            stock.push("solar_battery_inverter_bridge".to_owned());
        }
        return (
            space_traits::POWERED | space_traits::WATER_ACTIVE,
            stock,
            has_power_bridge,
            has_water_catchment,
        );
    }

    let mut flags = space_traits::NONE;
    if has_water_catchment {
        flags |= space_traits::WATER_ACTIVE;
        stock.push("roof_catchment_cistern_filter".to_owned());
    }
    if prog.needs_offgrid_thermal || ctx.sustainability_01 >= 0.55 {
        if cfg.local_offgrid_power_bridge {
            flags |= space_traits::POWERED;
            stock.push("solar_battery_inverter_bridge".to_owned());
        } else {
            stock.push("wood_fuel_cord_no_inverter".to_owned());
        }
    }
    (flags, stock, has_power_bridge, has_water_catchment)
}

#[allow(clippy::too_many_lines)]
pub fn synthesize_procedural_interior(
    case_id: impl Into<String>,
    ctx: LocalAssemblageContext,
    shell: PhysicalShell,
    cfg: SolverConfig,
) -> SynthesizedInterior {
    let t0 = Instant::now();
    let case_id = case_id.into();
    let seed_32b = HouseholdProgramSeed::from_context(
        &ctx,
        shell.street_door.x,
        shell.street_door.y,
        shell.inner_w.clamp(1, 255) as u8,
        shell.inner_d.clamp(1, 255) as u8,
        if shell.ceiling_h_m >= 5.2 { 2 } else { 1 },
        shell.is_adaptive_reuse,
    );

    let prog = compile_functional_program(&ctx, &shell, cfg);
    let (ops, rejected_ops, energy) = select_morphology_operators(&ctx, &shell, &prog, cfg);
    let (util_flags, infra_stock, has_power_bridge, has_water_catchment) =
        derive_utility_flags(&ctx, &prog, cfg);

    let w = shell.inner_w;
    let d = shell.inner_d;
    let cols: BTreeSet<Point> = shell.fixed_columns.iter().copied().collect();
    let has_court = ops.contains(&MorphologyOperator::IntrovertedCisternCourt);
    let has_core = ops.contains(&MorphologyOperator::ThermalCoreWrap);
    let has_booth = ops.contains(&MorphologyOperator::AcousticBoxInBox);
    let has_vert = ops.contains(&MorphologyOperator::VerticalSplitPlinth);
    let has_ts = ops.contains(&MorphologyOperator::ConvertibleTimeShare);
    let has_gh = ops.contains(&MorphologyOperator::LivingGreenhouseWall);

    let mut wall_cells = BTreeSet::new();
    if !cfg.use_thin_edges {
        let mx = w / 2;
        let my = d / 2;
        for y in 0..d {
            let p = Point::new(mx, y);
            if y != 1 && p != shell.street_door {
                wall_cells.insert(p);
            }
        }
        for x in 0..w {
            let p = Point::new(x, my);
            if x != mx && x != (mx - 1).max(0) && p != shell.street_door {
                wall_cells.insert(p);
            }
        }
    }

    let mut free = BTreeSet::new();
    for x in 0..w {
        for y in 0..d {
            let p = Point::new(x, y);
            if !cols.contains(&p) && !wall_cells.contains(&p) {
                free.insert(p);
            }
        }
    }

    let mut zones: Vec<InteriorZone> = Vec::new();
    let mut edges_3d: Vec<SynthesizedSpatialEdge> = Vec::new();
    let mut floor_edges: Vec<SynthesizedFloorEdge> = Vec::new();
    let mut vertical_portals: Vec<VerticalPortal> = Vec::new();

    let default_ceil_h = |layer: SubDeckLayer| -> f32 {
        match layer {
            SubDeckLayer::Mezzanine => {
                (shell.ceiling_h_m - layer.elevation_m()).max(MIN_LOFT_SLEEP_HEADROOM_M)
            }
            SubDeckLayer::Plinth => (shell.ceiling_h_m - layer.elevation_m()).max(1.90),
            SubDeckLayer::Cellar => 2.10,
            SubDeckLayer::Sunken => shell.ceiling_h_m + 0.55,
            SubDeckLayer::Ground | SubDeckLayer::Upper => shell.ceiling_h_m,
        }
    };

    #[allow(clippy::too_many_arguments)]
    let push_zone = |zones: &mut Vec<InteriorZone>,
                     name: String,
                     role: InteriorZoneRole,
                     layer: SubDeckLayer,
                     mut cells: Vec<Point>,
                     traits: u64,
                     props: Vec<InteriorPropSpec>,
                     initial_stock: Vec<String>,
                     ceil_h: Option<f32>,
                     is_atrium_void: bool,
                     is_open_sky: bool,
                     acoustic_isolation_db: f32,
                     thermal_bonus_c: f32,
                     convertible_modes: Vec<&'static str>|
     -> usize {
        cells.sort_unstable();
        cells.dedup();
        let zid = zones.len();
        zones.push(InteriorZone {
            zone_id: zid,
            name,
            role,
            layer,
            elevation_m: layer.elevation_m(),
            ceiling_h_m: ceil_h.unwrap_or_else(|| default_ceil_h(layer)),
            cells,
            traits,
            props,
            initial_stock,
            is_atrium_void,
            is_open_sky,
            acoustic_isolation_db,
            thermal_bonus_c,
            convertible_modes,
        });
        zid
    };

    let indoor_base = space_traits::OVERHEAD_SHELTER
        | space_traits::ENCLOSED_INDOOR
        | space_traits::HOME_DWELLING
        | util_flags;

    // 1. Entry Threshold / Thermal Airlock Mudroom
    let entry_n = if prog.needs_mudroom_vestibule && free.len() >= 24 {
        3
    } else if free.len() < 18 {
        1
    } else {
        2
    };
    let mut entry_cells =
        claim_connected_patch(&mut free, shell.street_door, entry_n, w, d, false, true);
    if entry_cells.is_empty() {
        entry_cells.push(shell.street_door);
    }
    let mut entry_props = vec![InteriorPropSpec {
        kind: InteriorPropKind::CoatRack,
        tile: *entry_cells.last().unwrap_or(&shell.street_door),
        seats: 0,
    }];
    if prog.needs_mudroom_vestibule {
        entry_props.push(InteriorPropSpec {
            kind: InteriorPropKind::BootTray,
            tile: entry_cells[0],
            seats: 0,
        });
    }
    let z_entry_id = push_zone(
        &mut zones,
        if prog.needs_mudroom_vestibule {
            "Airlock Vestibule".to_owned()
        } else {
            "Entry Threshold".to_owned()
        },
        InteriorZoneRole::Entry,
        SubDeckLayer::Ground,
        entry_cells.clone(),
        indoor_base | space_traits::GARMENT_STORAGE,
        entry_props,
        if prog.needs_mudroom_vestibule {
            vec!["cold_weather_coat".to_owned(), "mud_boots".to_owned()]
        } else {
            vec!["umbrella".to_owned(), "house_slippers".to_owned()]
        },
        None,
        false,
        false,
        0.0,
        if prog.needs_mudroom_vestibule {
            3.5
        } else {
            0.0
        },
        Vec::new(),
    );

    // 2. Central Morphology Anchors
    let mut z_hearth_id: Option<usize> = None;
    let mut z_booth_id: Option<usize> = None;

    if has_court {
        let cx0 = (w / 2 - 1).max(2);
        let cy0 = (d / 2 - 1).max(2);
        let mut court_cells = Vec::new();
        for x in cx0..(cx0 + 2).min(w - 2) {
            for y in cy0..(cy0 + 2).min(d - 2) {
                let p = Point::new(x, y);
                if free.remove(&p) {
                    court_cells.push(p);
                }
            }
        }
        if !court_cells.is_empty() {
            let c0 = court_cells[0];
            let clast = *court_cells.last().unwrap_or(&c0);
            let _ = push_zone(
                &mut zones,
                "Sunken Rainwater Cistern Court".to_owned(),
                InteriorZoneRole::CisternCourt,
                SubDeckLayer::Sunken,
                court_cells,
                space_traits::HOME_DWELLING
                    | space_traits::OUTDOOR_PATIO
                    | space_traits::SEAT_SUPPORT
                    | space_traits::WATER_ACTIVE
                    | space_traits::CO_DINING,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::StoneCisternBasin,
                        tile: c0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::CourtyardBench,
                        tile: clast,
                        seats: 2,
                    },
                ],
                vec![
                    "rainwater_filter_jar".to_owned(),
                    "mint_herb_pots".to_owned(),
                    "clay_pitcher".to_owned(),
                ],
                None,
                true,
                true,
                0.0,
                -6.5,
                Vec::new(),
            );
        }
    }

    if has_core {
        // In Adaptive Reuse with a fixed `wet_riser`, pull the hearth/bakehouse core within
        // `<= 3 m` of the plumbing stack while staying interior; otherwise anchor at centroid.
        let center_pt = match shell.wet_riser {
            Some(r) if cfg.enforce_riser_tether => {
                let cx = w / 2;
                let cy = d / 2;
                let tx = if (cx - r.x).abs() > 2 {
                    r.x + (cx - r.x).signum() * 2
                } else {
                    cx
                };
                let ty = if (cy - r.y).abs() > 1 {
                    r.y + (cy - r.y).signum()
                } else {
                    cy
                };
                Point::new(tx.clamp(0, w - 1), ty.clamp(0, d - 1))
            }
            _ => Point::new(w / 2, d / 2),
        };
        let hearth_n = if prog.needs_vocation_space == Some(VocationKind::Baker) {
            4
        } else {
            3
        };
        let hearth_cells =
            claim_connected_patch(&mut free, center_pt, hearth_n, w, d, false, false);
        if !hearth_cells.is_empty() {
            let mut h_traits = indoor_base
                | space_traits::COOKING_HEAT
                | space_traits::TABLE_SUPPORT
                | space_traits::COLD_STORAGE;
            if prog.needs_vocation_space == Some(VocationKind::Baker) {
                h_traits |= space_traits::WORKPLACE_ZONE;
            }
            let h0 = hearth_cells[0];
            let h1 = hearth_cells[1.min(hearth_cells.len() - 1)];
            let hlast = *hearth_cells.last().unwrap_or(&h0);
            let mut stock = vec![
                "sourdough_starter".to_owned(),
                "rye_flour_sack".to_owned(),
                "cast_iron_skillet".to_owned(),
                "kettle".to_owned(),
                "firewood_cord".to_owned(),
            ];
            stock.extend(infra_stock.iter().cloned());
            z_hearth_id = Some(push_zone(
                &mut zones,
                if prog.needs_vocation_space == Some(VocationKind::Baker) {
                    "Central Masonry Bread-Oven Hearth".to_owned()
                } else {
                    "Central Kachelofen Thermal Core".to_owned()
                },
                InteriorZoneRole::HearthCore,
                SubDeckLayer::Ground,
                hearth_cells,
                h_traits,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::MasonryHearthOven,
                        tile: h0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::PrepCounter,
                        tile: hlast,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::FirewoodRack,
                        tile: h1,
                        seats: 0,
                    },
                ],
                stock,
                None,
                false,
                false,
                0.0,
                9.5,
                Vec::new(),
            ));
        }
    }

    if has_booth {
        let booth_anchor = Point::new((w - 2).max(1), (d / 2).max(1));
        let booth_n = if free.len() >= 18 { 4 } else { 3 };
        let booth_cells =
            claim_connected_patch(&mut free, booth_anchor, booth_n, w, d, false, false);
        if !booth_cells.is_empty() {
            let is_cellist = prog.needs_vocation_space == Some(VocationKind::Cellist);
            let b0 = booth_cells[0];
            let blast = *booth_cells.last().unwrap_or(&b0);
            z_booth_id = Some(push_zone(
                &mut zones,
                if is_cellist {
                    "Oak Cello Sound-Cube".to_owned()
                } else {
                    "Acoustic Timber Workshop Cube".to_owned()
                },
                InteriorZoneRole::VocationBooth,
                SubDeckLayer::Ground,
                booth_cells,
                indoor_base
                    | space_traits::WORKPLACE_ZONE
                    | space_traits::SEAT_SUPPORT
                    | space_traits::QUIET_NORM,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::AcousticBaffleDesk,
                        tile: b0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::PracticeChair,
                        tile: blast,
                        seats: 1,
                    },
                ],
                if is_cellist {
                    vec![
                        "cello_case".to_owned(),
                        "sheet_music_stand".to_owned(),
                        "metronome".to_owned(),
                    ]
                } else {
                    vec![
                        "workbench_vise".to_owned(),
                        "hand_saw".to_owned(),
                        "lumber_stock".to_owned(),
                    ]
                },
                Some(if has_vert && cfg.enable_subdeck_layers {
                    2.10
                } else {
                    shell.ceiling_h_m
                }),
                false,
                false,
                34.0,
                0.0,
                Vec::new(),
            ));
        }
    }

    // 3. Hygiene Wet Core (3-tier scaling + adaptive reuse wet riser tether!)
    let mut wet_anchor = match shell.wet_riser {
        Some(r) if cfg.enforce_riser_tether => r,
        _ => Point::new(0, d - 1),
    };
    if shell.wet_riser.is_none() && manhattan(wet_anchor, shell.street_door) < 3 {
        wet_anchor = Point::new(w - 1, d - 1);
    }

    match prog.wet_core_mode {
        WetCoreMode::Full2Wc2Sh if free.len() >= 16 => {
            let wc1 = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let wc2 = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let sh1 = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let sh2 = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let van = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            for (name, role, cells, trait_extra, prop_k) in [
                (
                    "Enclosed WC Pod 1",
                    InteriorZoneRole::BathWc,
                    wc1,
                    space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_TOILET
                        | space_traits::SANITARY_HAZARD,
                    InteriorPropKind::Toilet,
                ),
                (
                    "Enclosed WC Pod 2",
                    InteriorZoneRole::BathWc2,
                    wc2,
                    space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_TOILET
                        | space_traits::SANITARY_HAZARD,
                    InteriorPropKind::Toilet,
                ),
                (
                    "Enclosed Shower Pod 1",
                    InteriorZoneRole::BathShower,
                    sh1,
                    space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_HYGIENE
                        | space_traits::SANITARY_HAZARD,
                    InteriorPropKind::Shower,
                ),
                (
                    "Enclosed Shower Pod 2",
                    InteriorZoneRole::BathShower2,
                    sh2,
                    space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_HYGIENE
                        | space_traits::SANITARY_HAZARD,
                    InteriorPropKind::Shower,
                ),
                (
                    "Open Shared Double Vanity",
                    InteriorZoneRole::Vanity,
                    van,
                    space_traits::PLUMBING_BASIN,
                    InteriorPropKind::DoubleBasinVanity,
                ),
            ] {
                if !cells.is_empty() {
                    let t0 = cells[0];
                    let _ = push_zone(
                        &mut zones,
                        name.to_owned(),
                        role,
                        SubDeckLayer::Ground,
                        cells,
                        indoor_base | trait_extra,
                        vec![InteriorPropSpec {
                            kind: prop_k,
                            tile: t0,
                            seats: 0,
                        }],
                        vec!["soap".to_owned(), "towel".to_owned()],
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        Vec::new(),
                    );
                }
            }
        }
        WetCoreMode::DoubleWc if free.len() >= 14 => {
            let wc1 = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let wc2 = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let van = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            if !wc1.is_empty() {
                let p0 = wc1[0];
                let plast = *wc1.last().unwrap_or(&p0);
                let _ = push_zone(
                    &mut zones,
                    "Primary Wet-Room (WC+Shower)".to_owned(),
                    InteriorZoneRole::BathWc,
                    SubDeckLayer::Ground,
                    wc1,
                    indoor_base
                        | space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_TOILET
                        | space_traits::PLUMBING_HYGIENE
                        | space_traits::PLUMBING_BASIN
                        | space_traits::SANITARY_HAZARD,
                    vec![
                        InteriorPropSpec {
                            kind: InteriorPropKind::Toilet,
                            tile: p0,
                            seats: 0,
                        },
                        InteriorPropSpec {
                            kind: InteriorPropKind::Shower,
                            tile: plast,
                            seats: 0,
                        },
                    ],
                    vec![
                        "soap".to_owned(),
                        "towel".to_owned(),
                        "toothbrush".to_owned(),
                    ],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
            if !wc2.is_empty() {
                let p0 = wc2[0];
                let _ = push_zone(
                    &mut zones,
                    "Secondary Private WC Pod".to_owned(),
                    InteriorZoneRole::BathWc2,
                    SubDeckLayer::Ground,
                    wc2,
                    indoor_base
                        | space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_TOILET
                        | space_traits::SANITARY_HAZARD,
                    vec![InteriorPropSpec {
                        kind: InteriorPropKind::Toilet,
                        tile: p0,
                        seats: 0,
                    }],
                    vec!["soap".to_owned(), "towel".to_owned()],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
            if !van.is_empty() {
                let p0 = van[0];
                let _ = push_zone(
                    &mut zones,
                    "Open Shared Double Vanity".to_owned(),
                    InteriorZoneRole::Vanity,
                    SubDeckLayer::Ground,
                    van,
                    indoor_base | space_traits::PLUMBING_BASIN,
                    vec![InteriorPropSpec {
                        kind: InteriorPropKind::DoubleBasinVanity,
                        tile: p0,
                        seats: 0,
                    }],
                    vec![
                        "soap".to_owned(),
                        "toothbrush".to_owned(),
                        "mirror".to_owned(),
                    ],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
        }
        WetCoreMode::SplitWcVanity if free.len() >= 12 => {
            let wc = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let sh = claim_connected_patch(&mut free, wet_anchor, 2, w, d, true, false);
            let vn = claim_connected_patch(&mut free, wet_anchor, 1, w, d, true, false);
            if !wc.is_empty() {
                let p0 = wc[0];
                let _ = push_zone(
                    &mut zones,
                    "Enclosed WC Pod".to_owned(),
                    InteriorZoneRole::BathWc,
                    SubDeckLayer::Ground,
                    wc,
                    indoor_base
                        | space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_TOILET
                        | space_traits::SANITARY_HAZARD,
                    vec![InteriorPropSpec {
                        kind: InteriorPropKind::Toilet,
                        tile: p0,
                        seats: 0,
                    }],
                    vec!["soap".to_owned(), "towel".to_owned()],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
            if !sh.is_empty() {
                let p0 = sh[0];
                let _ = push_zone(
                    &mut zones,
                    "Enclosed Shower Pod".to_owned(),
                    InteriorZoneRole::BathShower,
                    SubDeckLayer::Ground,
                    sh,
                    indoor_base
                        | space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_HYGIENE
                        | space_traits::SANITARY_HAZARD,
                    vec![InteriorPropSpec {
                        kind: InteriorPropKind::Shower,
                        tile: p0,
                        seats: 0,
                    }],
                    vec!["soap".to_owned(), "towel".to_owned()],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
            if !vn.is_empty() {
                let p0 = vn[0];
                let _ = push_zone(
                    &mut zones,
                    "Open Washbasin Vanity".to_owned(),
                    InteriorZoneRole::Vanity,
                    SubDeckLayer::Ground,
                    vn,
                    indoor_base | space_traits::PLUMBING_BASIN,
                    vec![InteriorPropSpec {
                        kind: InteriorPropKind::BasinVanity,
                        tile: p0,
                        seats: 0,
                    }],
                    vec!["soap".to_owned(), "toothbrush".to_owned()],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
        }
        _ => {
            let bath_n = if free.len() >= 16 { 3 } else { 2 };
            let bath = claim_connected_patch(&mut free, wet_anchor, bath_n, w, d, true, false);
            if !bath.is_empty() {
                let p0 = bath[0];
                let plast = *bath.last().unwrap_or(&p0);
                let _ = push_zone(
                    &mut zones,
                    "Wet-Room Capsule".to_owned(),
                    InteriorZoneRole::BathWc,
                    SubDeckLayer::Ground,
                    bath,
                    indoor_base
                        | space_traits::PRIVATE_ENCLOSURE
                        | space_traits::EXCLUSIVE_SLOT
                        | space_traits::PLUMBING_TOILET
                        | space_traits::PLUMBING_HYGIENE
                        | space_traits::PLUMBING_BASIN
                        | space_traits::SANITARY_HAZARD,
                    vec![
                        InteriorPropSpec {
                            kind: InteriorPropKind::Toilet,
                            tile: p0,
                            seats: 0,
                        },
                        InteriorPropSpec {
                            kind: InteriorPropKind::Shower,
                            tile: plast,
                            seats: 0,
                        },
                        InteriorPropSpec {
                            kind: InteriorPropKind::Basin,
                            tile: p0,
                            seats: 0,
                        },
                    ],
                    vec![
                        "soap".to_owned(),
                        "towel".to_owned(),
                        "toothbrush".to_owned(),
                    ],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
        }
    }

    // 4. Kitchen / Galley
    let mut z_kitchen_id = z_hearth_id;
    if z_hearth_id.is_none() {
        let k_anchor = match shell.wet_riser {
            Some(r) if cfg.enforce_riser_tether => r,
            _ => Point::new((wet_anchor.x + 2).min(w - 1), (wet_anchor.y - 1).max(1)),
        };
        let k_n = if free.len() >= 26 {
            4
        } else if free.len() >= 14 {
            3
        } else {
            2
        };
        let k_cells = claim_connected_patch(&mut free, k_anchor, k_n, w, d, false, false);
        if !k_cells.is_empty() {
            let k0 = k_cells[0];
            let klast = *k_cells.last().unwrap_or(&k0);
            let mut stock = vec![
                "moka_pot".to_owned(),
                "skillet".to_owned(),
                "prepared_breakfast".to_owned(),
                format!("pantry_rations_{}d", prog.supply_days),
            ];
            stock.extend(infra_stock.iter().cloned());
            z_kitchen_id = Some(push_zone(
                &mut zones,
                if k_n <= 3 {
                    "Compact Galley Kitchen".to_owned()
                } else {
                    "Chef's Kitchen & Pantry".to_owned()
                },
                InteriorZoneRole::Kitchen,
                SubDeckLayer::Ground,
                k_cells,
                indoor_base
                    | space_traits::COOKING_HEAT
                    | space_traits::COLD_STORAGE
                    | space_traits::TABLE_SUPPORT
                    | space_traits::PLUMBING_BASIN,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::Stove,
                        tile: k0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::FridgeLarder,
                        tile: klast,
                        seats: 0,
                    },
                ],
                stock,
                None,
                false,
                false,
                0.0,
                0.0,
                Vec::new(),
            ));
        }
    }

    // 5. LivingGreenhouseWall (SpatialBudgetGuard: keep >= 4 tiles for LivingDining!)
    if has_gh && free.len() >= 11 {
        let gh_anchor = shell
            .window_edges
            .iter()
            .filter(|(s, _)| *s == CardinalSide::South)
            .map(|&(_, idx)| Point::new(idx.clamp(0, w - 1), 0))
            .find(|p| free.contains(p))
            .unwrap_or_else(|| Point::new(w - 1, 0));
        let gh_n = (free.len() / 8).clamp(2, 3);
        let gh_cells = claim_connected_patch(&mut free, gh_anchor, gh_n, w, d, false, true);
        if !gh_cells.is_empty() {
            let g0 = gh_cells[0];
            let glast = *gh_cells.last().unwrap_or(&g0);
            let _ = push_zone(
                &mut zones,
                "South Window Hydroponic Wall".to_owned(),
                InteriorZoneRole::GreenhouseWall,
                SubDeckLayer::Ground,
                gh_cells,
                indoor_base | space_traits::WORKPLACE_ZONE | space_traits::WATER_ACTIVE,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::TieredHydroponicRack,
                        tile: g0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::SeedBench,
                        tile: glast,
                        seats: 0,
                    },
                ],
                vec![
                    "herb_seedlings".to_owned(),
                    "aquaponic_greens".to_owned(),
                    "watering_can".to_owned(),
                    "compost_bin".to_owned(),
                ],
                None,
                false,
                false,
                0.0,
                2.0,
                Vec::new(),
            );
        }
    }

    // 6. Sleeping Zones — Hybrid Per-Occupant Step-Free Ground Beds + Mezzanine Pods + ConvertibleTimeShare!
    let mut beds_allocated: u8 = 0;
    let win_sides: BTreeSet<CardinalSide> = shell.window_edges.iter().map(|&(s, _)| s).collect();
    let single_aspect_south = cfg.invert_single_aspect_daylight
        && win_sides.len() == 1
        && win_sides.contains(&CardinalSide::South)
        && d >= 8;

    let sf_beds_needed = if prog.step_free_required && cfg.guard_step_free_operators {
        prog.step_free_beds_required
    } else {
        0
    };
    let mezz_beds_target = prog.required_beds.saturating_sub(sf_beds_needed);

    let can_stack_mezz = has_vert
        && cfg.enable_subdeck_layers
        && mezz_beds_target > 0
        && shell.ceiling_h_m >= (SubDeckLayer::Mezzanine.elevation_m() + MIN_LOFT_SLEEP_HEADROOM_M);

    if can_stack_mezz {
        let mut pods_left = mezz_beds_target;
        let mut used_mezz = BTreeSet::new();

        if let Some(bid) = z_booth_id
            && pods_left > 0
        {
            let loft_cells = zones[bid].cells.clone();
            used_mezz.extend(loft_cells.iter().copied());
            let c0 = loft_cells[0];
            let clast = *loft_cells.last().unwrap_or(&c0);
            let _ = push_zone(
                &mut zones,
                "Sleeping Nest Atop Sound-Cube".to_owned(),
                InteriorZoneRole::Sleep,
                SubDeckLayer::Mezzanine,
                loft_cells,
                indoor_base
                    | space_traits::SUPINE_SUPPORT
                    | space_traits::QUIET_RESIDENTIAL
                    | space_traits::GARMENT_STORAGE
                    | space_traits::PRIVATE_ENCLOSURE,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::LoftFutonBed,
                        tile: c0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::ReadingLamp,
                        tile: clast,
                        seats: 0,
                    },
                ],
                vec![
                    "sleepwear".to_owned(),
                    "paperback".to_owned(),
                    "wool_blanket".to_owned(),
                ],
                None,
                false,
                false,
                0.0,
                1.5,
                Vec::new(),
            );
            pods_left -= 1;
            beds_allocated += 1;
        } else if let Some(hid) = z_hearth_id
            && pods_left > 0
        {
            let loft_cells = zones[hid].cells.clone();
            used_mezz.extend(loft_cells.iter().copied());
            let c0 = loft_cells[0];
            let clast = *loft_cells.last().unwrap_or(&c0);
            let _ = push_zone(
                &mut zones,
                "Warm Timber Sleeping Loft Above Oven Flue".to_owned(),
                InteriorZoneRole::Sleep,
                SubDeckLayer::Mezzanine,
                loft_cells,
                indoor_base
                    | space_traits::SUPINE_SUPPORT
                    | space_traits::QUIET_RESIDENTIAL
                    | space_traits::GARMENT_STORAGE
                    | space_traits::PRIVATE_ENCLOSURE,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::TimberLoftBed,
                        tile: c0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::WoolChest,
                        tile: clast,
                        seats: 0,
                    },
                ],
                vec![
                    "sleepwear".to_owned(),
                    "heavy_duvet".to_owned(),
                    "lantern".to_owned(),
                ],
                None,
                false,
                false,
                0.0,
                6.0,
                Vec::new(),
            );
            pods_left -= 1;
            beds_allocated += 1;
        }

        if pods_left > 0 {
            let pod_w = (w / i32::from(pods_left.max(1))).clamp(2, 3);
            for pi in 0..i32::from(pods_left) {
                let px0 = (pi * pod_w).min((w - pod_w).max(0));
                let mut p_cells = Vec::new();
                for x in px0..(px0 + pod_w).min(w) {
                    for y in (d - 2).max(0)..d {
                        let p = Point::new(x, y);
                        if !cols.contains(&p) && !used_mezz.contains(&p) {
                            p_cells.push(p);
                        }
                    }
                }
                if p_cells.is_empty() {
                    for x in px0..(px0 + pod_w).min(w) {
                        for y in 1..d.min(3) {
                            let p = Point::new(x, y);
                            if !cols.contains(&p) && !used_mezz.contains(&p) {
                                p_cells.push(p);
                            }
                        }
                    }
                }
                if p_cells.is_empty() {
                    p_cells.push(Point::new(pi % w.max(1), (d - 1 - (pi / w.max(1))).max(0)));
                }
                used_mezz.extend(p_cells.iter().copied());
                let c0 = p_cells[0];
                let clast = *p_cells.last().unwrap_or(&c0);
                beds_allocated += 1;
                let _ = push_zone(
                    &mut zones,
                    format!("Overhanging Mezzanine Sleeping Pod {beds_allocated}"),
                    InteriorZoneRole::Sleep,
                    SubDeckLayer::Mezzanine,
                    p_cells,
                    indoor_base
                        | space_traits::SUPINE_SUPPORT
                        | space_traits::QUIET_RESIDENTIAL
                        | space_traits::GARMENT_STORAGE
                        | space_traits::PRIVATE_ENCLOSURE,
                    vec![
                        InteriorPropSpec {
                            kind: InteriorPropKind::MezzanineCot,
                            tile: c0,
                            seats: 0,
                        },
                        InteriorPropSpec {
                            kind: InteriorPropKind::CompactWardrobe,
                            tile: clast,
                            seats: 0,
                        },
                    ],
                    vec![
                        "sleepwear".to_owned(),
                        "everyday".to_owned(),
                        "notebook".to_owned(),
                    ],
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
        }
    }

    let ground_beds_remaining = prog.required_beds.saturating_sub(beds_allocated);
    let sleep_layer = if has_vert
        && cfg.enable_subdeck_layers
        && sf_beds_needed == 0
        && shell.ceiling_h_m >= 3.15
    {
        SubDeckLayer::Plinth
    } else {
        SubDeckLayer::Ground
    };

    for bi in 0..ground_beds_remaining {
        if free.len() <= 5 && has_ts {
            break;
        }
        let (b_anchor, pref_max_y, pref_min_y) = if single_aspect_south {
            (
                Point::new(
                    if bi % 2 == 0 { w - 1 } else { 0 },
                    (2 + i32::from(bi)).min(4),
                ),
                false,
                true,
            )
        } else {
            (
                Point::new(if bi % 2 == 0 { w - 1 } else { 0 }, d - 1),
                true,
                false,
            )
        };
        let avail_for_beds = free.len().saturating_sub(4);
        let rem = usize::from(ground_beds_remaining - bi).max(1);
        if avail_for_beds < 2 {
            break;
        }
        let b_n = (avail_for_beds / rem).clamp(2, 6);
        let b_cells = claim_connected_patch(&mut free, b_anchor, b_n, w, d, pref_max_y, pref_min_y);
        if !b_cells.is_empty() {
            let lbl = if sf_beds_needed > 0 {
                format!("Step-Free Ground Alcove {}", bi + 1)
            } else if sleep_layer == SubDeckLayer::Plinth {
                format!("Split-Plinth Sleep Deck {}", bi + 1)
            } else {
                format!("Quiet Sleeping Alcove {}", bi + 1)
            };
            let b0 = b_cells[0];
            let blast = *b_cells.last().unwrap_or(&b0);
            let plinth_cells = b_cells.iter().copied().take(2).collect::<Vec<_>>();
            let _ = push_zone(
                &mut zones,
                lbl,
                InteriorZoneRole::Sleep,
                sleep_layer,
                b_cells,
                indoor_base
                    | space_traits::SUPINE_SUPPORT
                    | space_traits::QUIET_RESIDENTIAL
                    | space_traits::GARMENT_STORAGE
                    | space_traits::PRIVATE_ENCLOSURE,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::Bed,
                        tile: b0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::Wardrobe,
                        tile: blast,
                        seats: 0,
                    },
                ],
                vec![
                    "sleepwear".to_owned(),
                    "everyday".to_owned(),
                    "formal".to_owned(),
                ],
                None,
                false,
                false,
                0.0,
                0.0,
                Vec::new(),
            );
            beds_allocated += 1;
            if sleep_layer == SubDeckLayer::Plinth && cfg.enable_subdeck_layers {
                let _ = push_zone(
                    &mut zones,
                    format!("Under-Plinth Storage Drawer {}", bi + 1),
                    InteriorZoneRole::StoragePlinth,
                    SubDeckLayer::Ground,
                    plinth_cells,
                    indoor_base | space_traits::GARMENT_STORAGE | space_traits::COLD_STORAGE,
                    vec![InteriorPropSpec {
                        kind: InteriorPropKind::RollOutStorageBay,
                        tile: b0,
                        seats: 0,
                    }],
                    vec![
                        "spare_linens".to_owned(),
                        "dry_rations".to_owned(),
                        "tool_kit".to_owned(),
                    ],
                    Some(MIN_UNDERPLINTH_STORAGE_M + 0.10),
                    false,
                    false,
                    0.0,
                    0.0,
                    Vec::new(),
                );
            }
        }
    }

    // 7. Remaining Ground Space -> Living / Dining / Workshop Hall (+ Murphy beds when needed!)
    let hall_cells: Vec<Point> = free.iter().copied().collect();
    free.clear();

    let (hall_cells, mut hall_traits, mut hall_props, mut hall_stock, mut conv_modes) =
        if hall_cells.is_empty() {
            (
                vec![entry_cells[0]],
                indoor_base,
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
        } else {
            let mid = hall_cells[hall_cells.len() / 2];
            let props = vec![InteriorPropSpec {
                kind: if has_ts {
                    InteriorPropKind::ConvertibleDropLeafTable
                } else {
                    InteriorPropKind::CommunalDiningTable
                },
                tile: mid,
                seats: prog.required_dining_seats,
            }];
            let stock = vec![
                "brewed_coffee".to_owned(),
                "tea".to_owned(),
                "bread".to_owned(),
                "apple".to_owned(),
                "daily_newspaper".to_owned(),
            ];
            (
                hall_cells,
                indoor_base
                    | space_traits::SEAT_SUPPORT
                    | space_traits::TABLE_SUPPORT
                    | space_traits::CO_DINING
                    | space_traits::GARMENT_STORAGE,
                props,
                stock,
                Vec::new(),
            )
        };

    if !hall_props.is_empty() {
        if let Some(voc) = prog.needs_vocation_space
            && z_booth_id.is_none()
            && !matches!(voc, VocationKind::Baker | VocationKind::Botanist)
        {
            hall_traits |= space_traits::WORKPLACE_ZONE;
            hall_props.push(InteriorPropSpec {
                kind: InteriorPropKind::VocationBench,
                tile: *hall_cells.last().unwrap_or(&hall_cells[0]),
                seats: 0,
            });
            hall_stock.extend([
                "wrench".to_owned(),
                "pencil".to_owned(),
                "reference_book".to_owned(),
            ]);
            if voc == VocationKind::Tinkerer {
                hall_props.push(InteriorPropSpec {
                    kind: InteriorPropKind::OverheadGantryRack,
                    tile: hall_cells[0],
                    seats: 0,
                });
                hall_stock.extend([
                    "timber".to_owned(),
                    "steel_stock".to_owned(),
                    "spare_parts".to_owned(),
                ]);
            }
        }
        if has_ts {
            conv_modes.extend_from_slice(&[
                "daytime_work_desk",
                "evening_dining_table",
                "morning_floor_stretch",
            ]);
            while beds_allocated < prog.required_beds && hall_cells.len() >= 3 {
                hall_traits |= space_traits::SUPINE_SUPPORT | space_traits::QUIET_RESIDENTIAL;
                let idx = usize::from(beds_allocated).min(hall_cells.len() - 1);
                hall_props.push(InteriorPropSpec {
                    kind: InteriorPropKind::StepFreeMurphyBed,
                    tile: hall_cells[idx],
                    seats: 0,
                });
                hall_stock.push("sleepwear".to_owned());
                conv_modes.push("nighttime_stepfree_murphy_bed");
                beds_allocated += 1;
            }
        }
    }

    let hall_name = if prog.needs_vocation_space == Some(VocationKind::Tinkerer) {
        "Double-Height Repair Workshop & Communal Hall".to_owned()
    } else if has_ts {
        "Fold-Down Living / Dining / Studio".to_owned()
    } else {
        "Living & Communal Dining Hall".to_owned()
    };
    let z_hall_id = push_zone(
        &mut zones,
        hall_name,
        InteriorZoneRole::LivingDining,
        SubDeckLayer::Ground,
        hall_cells,
        hall_traits,
        hall_props,
        hall_stock,
        None,
        has_vert && shell.ceiling_h_m >= 3.8,
        false,
        0.0,
        0.0,
        conv_modes,
    );

    // 8. Optional Subterranean Root Cellar / Cold Larder (`L-2`)
    if prog.needs_root_cellar && cfg.enable_subdeck_layers {
        let anchor_id = z_kitchen_id.unwrap_or(z_hall_id);
        let c_cells: Vec<Point> = zones[anchor_id].cells.iter().copied().take(3).collect();
        if !c_cells.is_empty() {
            let c0 = c_cells[0];
            let clast = *c_cells.last().unwrap_or(&c0);
            let _ = push_zone(
                &mut zones,
                "Subterranean Root Cellar & Cold Larder (8 C)".to_owned(),
                InteriorZoneRole::CellarLarder,
                SubDeckLayer::Cellar,
                c_cells,
                space_traits::OVERHEAD_SHELTER
                    | space_traits::ENCLOSED_INDOOR
                    | space_traits::HOME_DWELLING
                    | space_traits::COLD_STORAGE
                    | util_flags,
                vec![
                    InteriorPropSpec {
                        kind: InteriorPropKind::RootCellarShelves,
                        tile: c0,
                        seats: 0,
                    },
                    InteriorPropSpec {
                        kind: InteriorPropKind::FermentationCrocks,
                        tile: clast,
                        seats: 0,
                    },
                ],
                vec![
                    "root_vegetables".to_owned(),
                    "preserved_jars".to_owned(),
                    "flour_barrels".to_owned(),
                    format!("emergency_stock_{}d", prog.supply_days),
                ],
                None,
                false,
                false,
                0.0,
                if ctx.temperature_c > 25.0 { -10.0 } else { 8.0 },
                Vec::new(),
            );
        }
    }

    // 9. Synthesize 3D `SpatialGraph`, `VerticalPortal`s, & Thin `FloorEdge` Partitions!
    let mut ground_owner: BTreeMap<Point, usize> = BTreeMap::new();
    for z in &zones {
        if matches!(
            z.layer,
            SubDeckLayer::Ground | SubDeckLayer::Sunken | SubDeckLayer::Plinth
        ) {
            for &c in &z.cells {
                if !ground_owner.contains_key(&c) || z.role != InteriorZoneRole::StoragePlinth {
                    ground_owner.insert(c, z.zone_id);
                }
            }
        }
    }

    let mut linked_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (&p, &za_id) in &ground_owner {
        for (dx, dy) in [(1, 0), (0, 1)] {
            let nb = Point::new(p.x + dx, p.y + dy);
            let Some(&zb_id) = ground_owner.get(&nb) else {
                continue;
            };
            if za_id == zb_id {
                continue;
            }
            let za = &zones[za_id];
            let zb = &zones[zb_id];
            let pair = (za_id.min(zb_id), za_id.max(zb_id));

            let sanitary_clash = (space_traits::has(za.traits, space_traits::SANITARY_HAZARD)
                && space_traits::has(zb.traits, space_traits::COOKING_HEAT))
                || (space_traits::has(zb.traits, space_traits::SANITARY_HAZARD)
                    && space_traits::has(za.traits, space_traits::COOKING_HEAT));

            let modesty_skip = prog.modesty_min_hops >= 2
                && zones.len() >= 5
                && ((za.role == InteriorZoneRole::Entry
                    && matches!(
                        zb.role,
                        InteriorZoneRole::BathWc
                            | InteriorZoneRole::BathShower
                            | InteriorZoneRole::Sleep
                    ))
                    || (zb.role == InteriorZoneRole::Entry
                        && matches!(
                            za.role,
                            InteriorZoneRole::BathWc
                                | InteriorZoneRole::BathShower
                                | InteriorZoneRole::Sleep
                        )));

            let is_acoustic = za.role == InteriorZoneRole::VocationBooth
                || zb.role == InteriorZoneRole::VocationBooth;
            let is_flue =
                za.role == InteriorZoneRole::HearthCore || zb.role == InteriorZoneRole::HearthCore;
            let needs_door = space_traits::has(za.traits, space_traits::PRIVATE_ENCLOSURE)
                || space_traits::has(zb.traits, space_traits::PRIVATE_ENCLOSURE)
                || is_acoustic
                || za.role == InteriorZoneRole::Entry
                || zb.role == InteriorZoneRole::Entry;

            if !linked_pairs.contains(&pair) && !sanitary_clash && !modesty_skip {
                linked_pairs.insert(pair);
                let ek = if za.layer == SubDeckLayer::Plinth || zb.layer == SubDeckLayer::Plinth {
                    vertical_portals.push(VerticalPortal {
                        from: StoreyPosition {
                            point: p,
                            level: za.layer.level(),
                        },
                        to: StoreyPosition {
                            point: nb,
                            level: zb.layer.level(),
                        },
                        kind: VerticalPortalKind::PlinthStep,
                        bidirectional: true,
                    });
                    SpatialEdgeKind::SplitPlinthStep
                } else if needs_door {
                    SpatialEdgeKind::Door
                } else {
                    SpatialEdgeKind::OpenArchway
                };
                edges_3d.push(SynthesizedSpatialEdge {
                    from_zone: za_id,
                    to_zone: zb_id,
                    kind: ek,
                    tile_from: p,
                    tile_to: nb,
                    bidirectional: true,
                });
                floor_edges.push(SynthesizedFloorEdge {
                    layer: SubDeckLayer::Ground,
                    a: p.min(nb),
                    b: p.max(nb),
                    kind: if needs_door {
                        InteriorEdgeKind::Door
                    } else {
                        InteriorEdgeKind::Open
                    },
                });
            } else {
                let fk = if is_acoustic {
                    InteriorEdgeKind::AcousticWall
                } else if is_flue && !sanitary_clash {
                    InteriorEdgeKind::ThermalFlue
                } else if needs_door || sanitary_clash || modesty_skip {
                    InteriorEdgeKind::Wall
                } else {
                    InteriorEdgeKind::Open
                };
                floor_edges.push(SynthesizedFloorEdge {
                    layer: SubDeckLayer::Ground,
                    a: p.min(nb),
                    b: p.max(nb),
                    kind: fk,
                });
            }
        }
    }

    // Connect vertical sub-decks
    for z in &zones {
        match z.layer {
            SubDeckLayer::Mezzanine => {
                let t_mezz = z.cells[0];
                let t_hall = zones[z_hall_id]
                    .cells
                    .iter()
                    .copied()
                    .min_by_key(|&p| manhattan(p, t_mezz))
                    .unwrap_or(t_mezz);
                let use_stair =
                    zones[z_hall_id].cells.len() >= 18 && !has_booth && ctx.wealth_01 > 0.65;
                edges_3d.push(SynthesizedSpatialEdge {
                    from_zone: z_hall_id,
                    to_zone: z.zone_id,
                    kind: if use_stair {
                        SpatialEdgeKind::GrandStair
                    } else {
                        SpatialEdgeKind::Ladder
                    },
                    tile_from: t_hall,
                    tile_to: t_mezz,
                    bidirectional: true,
                });
                vertical_portals.push(VerticalPortal {
                    from: StoreyPosition {
                        point: t_hall,
                        level: SubDeckLayer::Ground.level(),
                    },
                    to: StoreyPosition {
                        point: t_mezz,
                        level: SubDeckLayer::Mezzanine.level(),
                    },
                    kind: VerticalPortalKind::Ladder,
                    bidirectional: true,
                });
            }
            SubDeckLayer::Cellar => {
                let parent_id = z_kitchen_id.unwrap_or(z_hall_id);
                let tp = zones[parent_id].cells[0];
                let tc = z.cells[0];
                edges_3d.push(SynthesizedSpatialEdge {
                    from_zone: parent_id,
                    to_zone: z.zone_id,
                    kind: SpatialEdgeKind::TrapdoorHatch,
                    tile_from: tp,
                    tile_to: tc,
                    bidirectional: true,
                });
                vertical_portals.push(VerticalPortal {
                    from: StoreyPosition {
                        point: tp,
                        level: SubDeckLayer::Ground.level(),
                    },
                    to: StoreyPosition {
                        point: tc,
                        level: SubDeckLayer::Cellar.level(),
                    },
                    kind: VerticalPortalKind::TrapdoorHatch,
                    bidirectional: true,
                });
            }
            SubDeckLayer::Ground if z.role == InteriorZoneRole::StoragePlinth => {
                edges_3d.push(SynthesizedSpatialEdge {
                    from_zone: z_hall_id,
                    to_zone: z.zone_id,
                    kind: SpatialEdgeKind::OpenArchway,
                    tile_from: zones[z_hall_id].cells[0],
                    tile_to: z.cells[0],
                    bidirectional: true,
                });
            }
            _ => {}
        }
    }

    // Ensure 100% graph connectivity
    let reachable_set = |edges: &[SynthesizedSpatialEdge], start: usize| -> BTreeSet<usize> {
        let mut seen = BTreeSet::from([start]);
        let mut q = VecDeque::from([start]);
        while let Some(u) = q.pop_front() {
            for e in edges {
                if e.from_zone == u && seen.insert(e.to_zone) {
                    q.push_back(e.to_zone);
                } else if e.bidirectional && e.to_zone == u && seen.insert(e.from_zone) {
                    q.push_back(e.from_zone);
                }
            }
        }
        seen
    };

    let mut reached = reachable_set(&edges_3d, z_entry_id);
    for z_idx in 0..zones.len() {
        if reached.contains(&z_idx) {
            continue;
        }
        let mut bridge_id = if reached.contains(&z_hall_id) && z_idx != z_hall_id {
            z_hall_id
        } else {
            z_entry_id
        };
        if space_traits::has(zones[z_idx].traits, space_traits::SANITARY_HAZARD)
            && space_traits::has(zones[bridge_id].traits, space_traits::COOKING_HEAT)
        {
            bridge_id = z_entry_id;
        }
        let target_pt = zones[z_idx].cells[0];
        let t_b = zones[bridge_id]
            .cells
            .iter()
            .copied()
            .min_by_key(|&p| manhattan(p, target_pt))
            .unwrap_or(target_pt);
        let ek = if zones[z_idx].layer == SubDeckLayer::Plinth {
            SpatialEdgeKind::SplitPlinthStep
        } else {
            SpatialEdgeKind::Door
        };
        edges_3d.push(SynthesizedSpatialEdge {
            from_zone: bridge_id,
            to_zone: z_idx,
            kind: ek,
            tile_from: t_b,
            tile_to: target_pt,
            bidirectional: true,
        });
        reached = reachable_set(&edges_3d, z_entry_id);
    }

    // Build standard `worldgen::storeys::SpatialGraph`
    let spatial_zones: Vec<SpatialZone> = zones
        .iter()
        .map(|z| {
            let min_x = z.cells.iter().map(|c| c.x).min().unwrap_or(0) as f32;
            let min_y = z.cells.iter().map(|c| c.y).min().unwrap_or(0) as f32;
            let max_x = (z.cells.iter().map(|c| c.x).max().unwrap_or(0) + 1) as f32;
            let max_y = (z.cells.iter().map(|c| c.y).max().unwrap_or(0) + 1) as f32;
            SpatialZone {
                id: z.zone_id,
                name: z.role.static_name(),
                floor_level: z.layer.level(),
                elevation_m: z.elevation_m,
                ceiling_height_m: z.ceiling_h_m,
                is_atrium_void: z.is_atrium_void,
                footprint_m: [min_x, min_y, max_x, max_y],
            }
        })
        .collect();
    let spatial_graph = SpatialGraph {
        zones: spatial_zones,
        edges: edges_3d
            .iter()
            .map(|e| SpatialEdge {
                from: e.from_zone,
                to: e.to_zone,
                kind: e.kind,
                bidirectional: e.bidirectional,
            })
            .collect(),
    };

    // Unified Cross-Domain Assemblage (Report 31 §5)
    let kitchen_area: usize = zones
        .iter()
        .filter(|z| {
            matches!(
                z.role,
                InteriorZoneRole::Kitchen | InteriorZoneRole::HearthCore
            )
        })
        .map(|z| z.cells.len())
        .sum();
    let has_private_outdoor = zones.iter().any(|z| z.is_open_sky);
    let cross_domain = CrossDomainAssemblage {
        culinary: derive_culinary_profile(&ctx, shell.raw_walkable_area()),
        leisure: derive_leisure_profile(&ctx),
        materials: derive_material_palette(shell.lithology),
        street_commerce: derive_street_deficit_commerce(
            &ctx,
            kitchen_area,
            has_private_outdoor,
            has_ts,
        ),
        supply_days_stocked: prog.supply_days,
    };

    let solve_time_us = t0.elapsed().as_micros() as u64;
    let mut interior = SynthesizedInterior {
        case_id,
        seed_32b,
        context: ctx,
        shell,
        program: prog,
        applied_operators: ops,
        rejected_operators: rejected_ops,
        zones,
        spatial_graph,
        spatial_edges: edges_3d,
        vertical_portals,
        floor_edges,
        energy,
        cross_domain,
        proof: ProofReport::default(),
        has_local_power_bridge: has_power_bridge,
        has_local_water_catchment: has_water_catchment,
        solve_time_us,
    };
    interior.proof = verify_synthesized_interior(&interior);
    interior
}

// ---------------------------------------------------------------------------
// 6. Compile-Time Proof Gate (Reachability, H02-H09, H_StepFree, Headroom, Riser, Anti-Chaos)
// ---------------------------------------------------------------------------

pub fn verify_synthesized_interior(interior: &SynthesizedInterior) -> ProofReport {
    let entry_id = interior
        .zones
        .iter()
        .find(|z| z.role == InteriorZoneRole::Entry)
        .map_or(0, |z| z.zone_id);

    let bfs = |step_free_only: bool| -> BTreeSet<usize> {
        let mut seen = BTreeSet::from([entry_id]);
        let mut q = VecDeque::from([entry_id]);
        while let Some(u) = q.pop_front() {
            for e in &interior.spatial_edges {
                if step_free_only && !e.kind.is_step_free() {
                    continue;
                }
                if e.from_zone == u && seen.insert(e.to_zone) {
                    q.push_back(e.to_zone);
                } else if e.bidirectional && e.to_zone == u && seen.insert(e.from_zone) {
                    q.push_back(e.from_zone);
                }
            }
        }
        seen
    };

    let dist_all = bfs(false);
    let dist_sf = bfs(true);
    let mut hard_violations = Vec::new();
    let mut warnings = Vec::new();

    for z in &interior.zones {
        if !dist_all.contains(&z.zone_id) {
            hard_violations.push(format!("EGRESS_UNREACHABLE({})", z.name));
        }
    }

    let rz: Vec<&InteriorZone> = dist_all.iter().map(|&id| &interior.zones[id]).collect();
    if !rz.iter().any(|z| {
        space_traits::has(
            z.traits,
            space_traits::SEAT_SUPPORT | space_traits::TABLE_SUPPORT,
        )
    }) {
        hard_violations.push("H02_NO_DINING_TABLE_SEAT".to_owned());
    }
    if !rz
        .iter()
        .any(|z| space_traits::has(z.traits, space_traits::GARMENT_STORAGE))
    {
        hard_violations.push("H03_NO_GARMENT_STORAGE".to_owned());
    }
    if !rz.iter().any(|z| {
        space_traits::has(
            z.traits,
            space_traits::PRIVATE_ENCLOSURE | space_traits::PLUMBING_TOILET,
        )
    }) {
        hard_violations.push("H04_H09_NO_PRIVATE_TOILET".to_owned());
    }
    if !rz.iter().any(|z| {
        space_traits::has(
            z.traits,
            space_traits::PLUMBING_HYGIENE | space_traits::WATER_ACTIVE,
        )
    }) {
        hard_violations.push("H06_NO_WORKING_SHOWER_OR_WATER".to_owned());
    }
    if !rz
        .iter()
        .any(|z| space_traits::has(z.traits, space_traits::COOKING_HEAT | space_traits::POWERED))
    {
        hard_violations.push("H07_NO_POWERED_COOKING_HEAT".to_owned());
    }
    if !rz
        .iter()
        .any(|z| space_traits::has(z.traits, space_traits::SUPINE_SUPPORT))
    {
        hard_violations.push("H08_NO_SUPINE_SLEEP_SUPPORT".to_owned());
    }

    let bed_props: usize = rz
        .iter()
        .flat_map(|z| z.props.iter())
        .filter(|p| p.kind.is_bed())
        .count();
    if bed_props < usize::from(interior.program.required_beds) {
        hard_violations.push(format!(
            "H08_BED_CAPACITY_SHORTFALL({bed_props}<{})",
            interior.program.required_beds
        ));
    }

    for z in &rz {
        if space_traits::has(z.traits, space_traits::SANITARY_HAZARD)
            && (space_traits::has(z.traits, space_traits::COOKING_HEAT)
                || space_traits::has(z.traits, space_traits::CO_DINING))
        {
            hard_violations.push(format!("H05_SANITARY_FOOD_COHAB({})", z.name));
        }
    }
    for e in &interior.spatial_edges {
        let za = &interior.zones[e.from_zone];
        let zb = &interior.zones[e.to_zone];
        let direct_clash = (space_traits::has(za.traits, space_traits::SANITARY_HAZARD)
            && space_traits::has(zb.traits, space_traits::COOKING_HEAT))
            || (space_traits::has(zb.traits, space_traits::SANITARY_HAZARD)
                && space_traits::has(za.traits, space_traits::COOKING_HEAT));
        if direct_clash {
            hard_violations.push(format!(
                "A05_DIRECT_TOILET_KITCHEN_DOOR({}<->{})",
                za.name, zb.name
            ));
        }
    }

    // Retiree / mobility step-free check
    if interior.program.step_free_required {
        let sfz: Vec<&InteriorZone> = dist_sf.iter().map(|&id| &interior.zones[id]).collect();
        if !sfz
            .iter()
            .any(|z| space_traits::has(z.traits, space_traits::SUPINE_SUPPORT))
        {
            hard_violations.push("H_STEPFREE_SLEEP_REQUIRES_LADDER_OR_STAIR".to_owned());
        }
        if !sfz
            .iter()
            .any(|z| space_traits::has(z.traits, space_traits::PLUMBING_TOILET))
        {
            hard_violations.push("H_STEPFREE_TOILET_INACCESSIBLE".to_owned());
        }
        if !sfz
            .iter()
            .any(|z| space_traits::has(z.traits, space_traits::COOKING_HEAT))
        {
            hard_violations.push("H_STEPFREE_KITCHEN_INACCESSIBLE".to_owned());
        }
    }

    // Headroom & structural column clearance
    let col_set: BTreeSet<Point> = interior.shell.fixed_columns.iter().copied().collect();
    for z in &interior.zones {
        if z.cells.is_empty() {
            hard_violations.push(format!("EMPTY_ZONE({})", z.name));
        }
        if z.layer == SubDeckLayer::Ground && z.cells.iter().any(|c| col_set.contains(c)) {
            hard_violations.push(format!("COLUMN_COLLISION({})", z.name));
        }
        if z.layer == SubDeckLayer::Mezzanine && z.ceiling_h_m < MIN_LOFT_SLEEP_HEADROOM_M - 1e-3 {
            hard_violations.push(format!(
                "HEADROOM_LOFT_LOW({}:{:.2}m)",
                z.name, z.ceiling_h_m
            ));
        }
        if z.layer == SubDeckLayer::Ground
            && z.role != InteriorZoneRole::StoragePlinth
            && z.ceiling_h_m < MIN_STANDING_HEADROOM_M - 1e-3
        {
            hard_violations.push(format!(
                "HEADROOM_GROUND_LOW({}:{:.2}m)",
                z.name, z.ceiling_h_m
            ));
        }
    }

    // Walkable micro-lot sanity
    let ground_tiles: usize = interior
        .zones
        .iter()
        .filter(|z| {
            matches!(
                z.layer,
                SubDeckLayer::Ground | SubDeckLayer::Sunken | SubDeckLayer::Plinth
            ) && z.role != InteriorZoneRole::StoragePlinth
        })
        .map(|z| z.cells.len())
        .sum();
    let hall_tiles = interior
        .zones
        .iter()
        .find(|z| z.role == InteriorZoneRole::LivingDining)
        .map_or(0, |z| z.cells.len());
    if ground_tiles < 12 || hall_tiles < 3 {
        hard_violations.push(format!(
            "CRUSHED_WALKABLE_AREA(ground={ground_tiles}m2,hall={hall_tiles}m2)"
        ));
    }

    // Adaptive-reuse riser tether & daylight reach
    let mut max_riser_dist_m = 0;
    if let Some(riser) = interior.shell.wet_riser {
        for z in &interior.zones {
            if space_traits::has(z.traits, space_traits::PLUMBING_TOILET)
                || space_traits::has(z.traits, space_traits::PLUMBING_HYGIENE)
                || space_traits::has(z.traits, space_traits::COOKING_HEAT)
            {
                let d_min = z
                    .cells
                    .iter()
                    .map(|&c| manhattan(c, riser))
                    .min()
                    .unwrap_or(0);
                max_riser_dist_m = max_riser_dist_m.max(d_min);
            }
        }
        if max_riser_dist_m > 4 {
            warnings.push(format!("RISER_TETHER_EXCEEDED({max_riser_dist_m}m>4m)"));
        }
    }

    let win_tiles = interior.shell.window_tiles();
    let mut daylight_max_depth_m = 0;
    if !win_tiles.is_empty() {
        for z in &interior.zones {
            if z.layer == SubDeckLayer::Ground
                && matches!(
                    z.role,
                    InteriorZoneRole::LivingDining
                        | InteriorZoneRole::Sleep
                        | InteriorZoneRole::VocationBooth
                )
            {
                let best_d = z
                    .cells
                    .iter()
                    .flat_map(|&c| win_tiles.iter().map(move |&wt| manhattan(c, wt)))
                    .min()
                    .unwrap_or(0);
                daylight_max_depth_m = daylight_max_depth_m.max(best_d);
            }
        }
        if daylight_max_depth_m > 6 {
            warnings.push(format!("DEEP_DAYLIGHT_SHADOW({daylight_max_depth_m}m>6m)"));
        }
    }

    // Anti-chaos physical utility coherence check
    let mut nonsense_operators = Vec::new();
    if interior
        .applied_operators
        .contains(&MorphologyOperator::ThermalCoreWrap)
        && interior.context.temperature_c > 20.0
    {
        nonsense_operators.push("ThermalCoreWrap_in_hot_climate".to_owned());
    }
    if interior
        .applied_operators
        .contains(&MorphologyOperator::IntrovertedCisternCourt)
        && (interior.context.temperature_c < 8.0 || interior.shell.raw_walkable_area() < 42)
    {
        nonsense_operators.push("CisternCourt_in_cold_or_micro_lot".to_owned());
    }
    if interior
        .applied_operators
        .contains(&MorphologyOperator::LivingGreenhouseWall)
        && !interior.shell.has_south_window()
    {
        nonsense_operators.push("GreenhouseWall_without_south_window".to_owned());
    }
    if interior
        .applied_operators
        .contains(&MorphologyOperator::AcousticBoxInBox)
        && !interior
            .context
            .members
            .iter()
            .any(|m| m.noise_hobby || m.vocation.is_noisy())
    {
        nonsense_operators.push("AcousticBooth_without_noisy_occupant".to_owned());
    }

    let total_effective_m2: usize = interior.zones.iter().map(|z| z.cells.len()).sum();
    ProofReport {
        passed: hard_violations.is_empty(),
        hard_violations,
        warnings,
        nonsense_operators,
        reachable_zone_count: dist_all.len(),
        total_zone_count: interior.zones.len(),
        max_riser_dist_m,
        daylight_max_depth_m,
        ground_walkable_m2: ground_tiles,
        total_effective_m2,
    }
}

// ---------------------------------------------------------------------------
// 7. Flagship Emergent Presets & Legacy Adaptive-Reuse Shells (`v23a` / `v23b`)
// ---------------------------------------------------------------------------

pub fn preset_alpine_bakers_refuge() -> SynthesizedInterior {
    let mut baker = OccupantMember::new(0, 42, AgeBracket::Adult, VocationKind::Baker);
    baker.wake_min = 360;
    let ctx = LocalAssemblageContext {
        seed: 3101,
        biome: BiomeClimateKind::Alpine,
        temperature_c: -10.0,
        aridity_01: 0.22,
        lithology: LithologyKind::Granite,
        transect_zone: 1,
        economic_base: EconomicBase::AgriculturalMarket,
        wealth_01: 0.45,
        sustainability_01: 0.92,
        eccentricity_01: 0.80,
        culture: CultureAxis::AlpineFolk,
        ideology: IdeologyAxis::FrugalSteward,
        household_kind: HouseholdGroupKind::Solo,
        members: vec![baker],
        grid_outage_mode: false,
    };
    let shell = PhysicalShell {
        shell_id: "greenfield_alpine_6x6".to_owned(),
        inner_w: 6,
        inner_d: 6,
        ceiling_h_m: 3.65,
        wall_thickness_m: 0.40,
        lithology: LithologyKind::Granite,
        street_door: Point::new(2, 0),
        window_edges: vec![
            (CardinalSide::South, 4),
            (CardinalSide::South, 5),
            (CardinalSide::East, 3),
            (CardinalSide::West, 3),
        ],
        fixed_columns: Vec::new(),
        wet_riser: None,
        allow_cellar: true,
        allow_courtyard_cutout: false,
        is_adaptive_reuse: false,
        legacy_archetype: "greenfield".to_owned(),
    };
    synthesize_procedural_interior("alpine_bakers_refuge", ctx, shell, SolverConfig::default())
}

pub fn preset_desert_botanist_riad() -> SynthesizedInterior {
    let mut m0 = OccupantMember::new(0, 36, AgeBracket::Adult, VocationKind::Botanist);
    m0.wake_min = 410;
    let mut m1 = OccupantMember::new(1, 34, AgeBracket::Adult, VocationKind::Scholar);
    m1.wake_min = 425;
    let ctx = LocalAssemblageContext {
        seed: 3102,
        biome: BiomeClimateKind::Desert,
        temperature_c: 37.0,
        aridity_01: 0.88,
        lithology: LithologyKind::Sandstone,
        transect_zone: 2,
        economic_base: EconomicBase::RailLogistics,
        wealth_01: 0.62,
        sustainability_01: 0.88,
        eccentricity_01: 0.78,
        culture: CultureAxis::Mediterranean,
        ideology: IdeologyAxis::CivicCommunitarian,
        household_kind: HouseholdGroupKind::Couple,
        members: vec![m0, m1],
        grid_outage_mode: false,
    };
    let shell = PhysicalShell {
        shell_id: "greenfield_desert_8x8".to_owned(),
        inner_w: 8,
        inner_d: 8,
        ceiling_h_m: 3.60,
        wall_thickness_m: 0.45,
        lithology: LithologyKind::Sandstone,
        street_door: Point::new(3, 0),
        window_edges: vec![
            (CardinalSide::South, 6),
            (CardinalSide::North, 2),
            (CardinalSide::North, 5),
        ],
        fixed_columns: Vec::new(),
        wet_riser: None,
        allow_cellar: true,
        allow_courtyard_cutout: true,
        is_adaptive_reuse: false,
        legacy_archetype: "greenfield".to_owned(),
    };
    synthesize_procedural_interior("desert_botanist_riad", ctx, shell, SolverConfig::default())
}

pub fn preset_micro_cellist_sound_cube() -> SynthesizedInterior {
    let mut m0 = OccupantMember::new(0, 27, AgeBracket::Adult, VocationKind::Cellist);
    m0.wake_min = 450;
    m0.noise_hobby = true;
    let ctx = LocalAssemblageContext {
        seed: 3103,
        biome: BiomeClimateKind::MetroUrban,
        temperature_c: 14.0,
        aridity_01: 0.35,
        lithology: LithologyKind::Basalt,
        transect_zone: 6,
        economic_base: EconomicBase::MetropolitanHub,
        wealth_01: 0.26,
        sustainability_01: 0.40,
        eccentricity_01: 0.88,
        culture: CultureAxis::EastAsian,
        ideology: IdeologyAxis::AvantGarde,
        household_kind: HouseholdGroupKind::Solo,
        members: vec![m0],
        grid_outage_mode: false,
    };
    let shell = PhysicalShell {
        shell_id: "greenfield_micro_5x5".to_owned(),
        inner_w: 5,
        inner_d: 5,
        ceiling_h_m: 3.70,
        wall_thickness_m: 0.24,
        lithology: LithologyKind::Basalt,
        street_door: Point::new(1, 0),
        window_edges: vec![(CardinalSide::South, 3), (CardinalSide::South, 4)],
        fixed_columns: Vec::new(),
        wet_riser: None,
        allow_cellar: false,
        allow_courtyard_cutout: false,
        is_adaptive_reuse: false,
        legacy_archetype: "greenfield".to_owned(),
    };
    synthesize_procedural_interior(
        "micro_cellist_sound_cube",
        ctx,
        shell,
        SolverConfig::default(),
    )
}

pub fn preset_tinkerer_workshop_loft() -> SynthesizedInterior {
    let mut m0 = OccupantMember::new(0, 29, AgeBracket::Adult, VocationKind::Tinkerer);
    m0.noise_hobby = true;
    let m1 = OccupantMember::new(1, 31, AgeBracket::Adult, VocationKind::Weaver);
    let m2 = OccupantMember::new(2, 26, AgeBracket::Adult, VocationKind::Chef);
    let ctx = LocalAssemblageContext {
        seed: 3104,
        biome: BiomeClimateKind::TemperateWet,
        temperature_c: 11.0,
        aridity_01: 0.20,
        lithology: LithologyKind::Shale,
        transect_zone: 5,
        economic_base: EconomicBase::IndustrialManufacturing,
        wealth_01: 0.48,
        sustainability_01: 0.76,
        eccentricity_01: 0.82,
        culture: CultureAxis::PostIndustrial,
        ideology: IdeologyAxis::CivicCommunitarian,
        household_kind: HouseholdGroupKind::Roommates,
        members: vec![m0, m1, m2],
        grid_outage_mode: false,
    };
    let shell = PhysicalShell {
        shell_id: "greenfield_loft_8x6".to_owned(),
        inner_w: 8,
        inner_d: 6,
        ceiling_h_m: 4.20,
        wall_thickness_m: 0.32,
        lithology: LithologyKind::Shale,
        street_door: Point::new(3, 0),
        window_edges: vec![
            (CardinalSide::South, 1),
            (CardinalSide::South, 5),
            (CardinalSide::South, 6),
            (CardinalSide::North, 2),
            (CardinalSide::North, 6),
        ],
        fixed_columns: Vec::new(),
        wet_riser: None,
        allow_cellar: true,
        allow_courtyard_cutout: false,
        is_adaptive_reuse: false,
        legacy_archetype: "greenfield".to_owned(),
    };
    synthesize_procedural_interior(
        "tinkerer_workshop_loft",
        ctx,
        shell,
        SolverConfig::default(),
    )
}

pub fn adaptive_reuse_shells() -> [PhysicalShell; 3] {
    [
        PhysicalShell {
            shell_id: "legacy_railway_arch_4x11".to_owned(),
            inner_w: 4,
            inner_d: 11,
            ceiling_h_m: 4.20,
            wall_thickness_m: 0.45,
            lithology: LithologyKind::Shale,
            street_door: Point::new(1, 0),
            window_edges: vec![(CardinalSide::South, 2), (CardinalSide::South, 3)],
            fixed_columns: Vec::new(),
            wet_riser: Some(Point::new(3, 9)),
            allow_cellar: false,
            allow_courtyard_cutout: false,
            is_adaptive_reuse: true,
            legacy_archetype: "Victorian Railway Arch (Single-Aspect)".to_owned(),
        },
        PhysicalShell {
            shell_id: "legacy_stone_cistern_7x7".to_owned(),
            inner_w: 7,
            inner_d: 7,
            ceiling_h_m: 3.60,
            wall_thickness_m: 0.50,
            lithology: LithologyKind::Limestone,
            street_door: Point::new(3, 0),
            window_edges: vec![(CardinalSide::South, 1), (CardinalSide::South, 5)],
            fixed_columns: vec![Point::new(3, 3)],
            wet_riser: Some(Point::new(1, 5)),
            allow_cellar: true,
            allow_courtyard_cutout: false,
            is_adaptive_reuse: true,
            legacy_archetype: "Limestone Cistern (Central Pier)".to_owned(),
        },
        PhysicalShell {
            shell_id: "legacy_mill_bay_10x8".to_owned(),
            inner_w: 10,
            inner_d: 8,
            ceiling_h_m: 4.40,
            wall_thickness_m: 0.38,
            lithology: LithologyKind::Shale,
            street_door: Point::new(4, 0),
            window_edges: vec![
                (CardinalSide::South, 1),
                (CardinalSide::South, 2),
                (CardinalSide::South, 7),
                (CardinalSide::South, 8),
                (CardinalSide::North, 2),
                (CardinalSide::North, 7),
            ],
            fixed_columns: vec![
                Point::new(3, 2),
                Point::new(3, 5),
                Point::new(6, 2),
                Point::new(6, 5),
            ],
            wet_riser: Some(Point::new(0, 6)),
            allow_cellar: true,
            allow_courtyard_cutout: false,
            is_adaptive_reuse: true,
            legacy_archetype: "Industrial Mill Bay (4 Grid Columns)".to_owned(),
        },
    ]
}

/// Flagship 5th showcase: Deleuze Double-Pincer Adaptive Reuse of a `4×11 m` Victorian Railway Arch
/// by a multigenerational `Family × 4 + Retiree` (Single-Aspect Daylight Inversion + Rear Wet Riser).
pub fn preset_railway_arch_family_reuse() -> SynthesizedInterior {
    let mut elder = OccupantMember::new(0, 74, AgeBracket::Retiree, VocationKind::Scholar);
    elder.mobility_impaired = true;
    let m1 = OccupantMember::new(1, 41, AgeBracket::Adult, VocationKind::Chef);
    let m2 = OccupantMember::new(2, 39, AgeBracket::Adult, VocationKind::Weaver);
    let m3 = OccupantMember::new(3, 14, AgeBracket::Youth, VocationKind::Clerk);
    let ctx = LocalAssemblageContext {
        seed: 3105,
        biome: BiomeClimateKind::MetroUrban,
        temperature_c: 12.0,
        aridity_01: 0.25,
        lithology: LithologyKind::Shale,
        transect_zone: 5,
        economic_base: EconomicBase::RailLogistics,
        wealth_01: 0.44,
        sustainability_01: 0.64,
        eccentricity_01: 0.72,
        culture: CultureAxis::PostIndustrial,
        ideology: IdeologyAxis::CivicCommunitarian,
        household_kind: HouseholdGroupKind::Family,
        members: vec![elder, m1, m2, m3],
        grid_outage_mode: false,
    };
    let [arch_shell, _, _] = adaptive_reuse_shells();
    synthesize_procedural_interior(
        "railway_arch_family_reuse",
        ctx,
        arch_shell,
        SolverConfig::default(),
    )
}

pub fn all_flagship_presets() -> Vec<SynthesizedInterior> {
    vec![
        preset_alpine_bakers_refuge(),
        preset_desert_botanist_riad(),
        preset_micro_cellist_sound_cube(),
        preset_tinkerer_workshop_loft(),
        preset_railway_arch_family_reuse(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heuristic_engine::splitmix64;

    #[test]
    fn all_5_flagship_archetypes_pass_proof_gate_and_diverge() {
        let presets = all_flagship_presets();
        assert_eq!(presets.len(), 5);

        for sol in &presets {
            assert!(
                sol.proof.passed,
                "{} failed proof gate: {:?}",
                sol.case_id, sol.proof.hard_violations
            );
            assert!(
                sol.proof.nonsense_operators.is_empty(),
                "{} emitted nonsense operators: {:?}",
                sol.case_id,
                sol.proof.nonsense_operators
            );
            assert_eq!(sol.proof.reachable_zone_count, sol.proof.total_zone_count);
            // Verify thin-edge FloorPlan conversion emits zero Wall cells!
            let plans = sol.to_floor_plans(Point::new(0, 0));
            assert!(!plans.is_empty());
            assert!(plans.iter().all(FloorPlan::is_thin_edge_only));
        }

        // Verify signature emergent operators per archetype
        assert!(
            presets[0]
                .applied_operators
                .contains(&MorphologyOperator::ThermalCoreWrap)
        );
        assert!(
            presets[0]
                .applied_operators
                .contains(&MorphologyOperator::LivingGreenhouseWall)
        );
        assert!(
            presets[1]
                .applied_operators
                .contains(&MorphologyOperator::IntrovertedCisternCourt)
        );
        assert!(
            presets[2]
                .applied_operators
                .contains(&MorphologyOperator::AcousticBoxInBox)
        );
        assert!(
            presets[2]
                .applied_operators
                .contains(&MorphologyOperator::ConvertibleTimeShare)
        );
        assert!(
            presets[3]
                .applied_operators
                .contains(&MorphologyOperator::VerticalSplitPlinth)
        );
        // Adaptive reuse Railway Arch invariants
        assert!(presets[4].proof.max_riser_dist_m <= 4);
        assert!(presets[4].proof.daylight_max_depth_m <= 6);
    }

    #[test]
    fn seed_32byte_reconstruction_produces_bit_identical_canonical_signature() {
        for i in 0u64..100 {
            let h = splitmix64(0xDEAD_BEEF_1234_0000 ^ i);
            let w = 5 + (i % 5) as i32;
            let d = 5 + ((i * 3) % 5) as i32;
            let s = HouseholdProgramSeed {
                world_seed: h,
                building_x: 100 + i as i32,
                building_y: -200 + i as i32,
                lot_w_m: w as u8,
                lot_d_m: d as u8,
                storeys: 1,
                transect_zone: 1 + (i % 6) as u8,
                biome_id: (i % 6) as u8,
                lithology_id: (i % 6) as u8,
                temp_c_biased: (28 + (i % 55)) as u8,
                aridity_u8: ((h >> 8) & 0xFF) as u8,
                household_kind: (i % 4) as u8,
                member_count: 1 + (i % 4) as u8,
                flags_u16: ((i as u16 % 9) << 4) | if i % 7 == 0 { 1 } else { 0 },
                wealth_u8: ((h >> 16) & 0xFF) as u8,
                sustainability_u8: ((h >> 24) & 0xFF) as u8,
                eccentricity_u8: ((h >> 32) & 0xFF) as u8,
                culture_ideology: (((i % 6) as u8) << 4) | ((i % 5) as u8),
            };
            let raw = s.pack_32bytes();
            let s2 = HouseholdProgramSeed::unpack_32bytes(&raw);
            let make_shell = |seed_ref: &HouseholdProgramSeed| PhysicalShell {
                shell_id: format!("mc_{i}"),
                inner_w: i32::from(seed_ref.lot_w_m),
                inner_d: i32::from(seed_ref.lot_d_m),
                ceiling_h_m: 3.80,
                wall_thickness_m: 0.30,
                lithology: crate::heuristic_engine::lithology_from_id(seed_ref.lithology_id),
                street_door: Point::new(1, 0),
                window_edges: vec![
                    (CardinalSide::South, i32::from(seed_ref.lot_w_m) - 1),
                    (CardinalSide::North, 1),
                ],
                fixed_columns: Vec::new(),
                wet_riser: None,
                allow_cellar: true,
                allow_courtyard_cutout: seed_ref.lot_w_m >= 7 && seed_ref.lot_d_m >= 7,
                is_adaptive_reuse: false,
                legacy_archetype: "greenfield".to_owned(),
            };
            let sol1 = synthesize_procedural_interior(
                "r1",
                s.reconstruct_context(),
                make_shell(&s),
                SolverConfig::default(),
            );
            let sol2 = synthesize_procedural_interior(
                "r2",
                s2.reconstruct_context(),
                make_shell(&s2),
                SolverConfig::default(),
            );
            assert_eq!(sol1.canonical_signature(), sol2.canonical_signature());
        }
    }

    #[test]
    fn monte_carlo_1000_seeds_100_percent_pass_and_zero_nonsense() {
        let biomes = [
            (
                BiomeClimateKind::Alpine,
                -11.0_f32,
                0.20_f32,
                LithologyKind::Granite,
            ),
            (
                BiomeClimateKind::Desert,
                36.0,
                0.86,
                LithologyKind::Sandstone,
            ),
            (
                BiomeClimateKind::TemperateWet,
                12.0,
                0.18,
                LithologyKind::Limestone,
            ),
            (
                BiomeClimateKind::MetroUrban,
                16.0,
                0.38,
                LithologyKind::Basalt,
            ),
            (
                BiomeClimateKind::Suburban,
                15.0,
                0.30,
                LithologyKind::Alluvium,
            ),
            (BiomeClimateKind::Coastal, 14.0, 0.15, LithologyKind::Shale),
        ];
        let lots = [
            (5, 5, 3.7_f32),
            (6, 5, 3.6),
            (6, 6, 3.6),
            (7, 6, 3.8),
            (8, 6, 4.1),
            (8, 8, 3.6),
            (9, 7, 3.8),
            (10, 8, 4.2),
        ];

        let mut passed = 0usize;
        let mut nonsense_total = 0usize;
        let mut combo_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut total_us: u64 = 0;

        for idx in 0u64..1000 {
            let r1 = splitmix64(77777u64.wrapping_add(idx.wrapping_mul(31)));
            let r2 = splitmix64(r1 ^ 0xA5A5_5A5A_1122_3344);
            let (biome, base_t, base_a, lith) = biomes[(r1 as usize) % biomes.len()];
            let (w, d, ceil_h) = lots[((r1 >> 8) as usize) % lots.len()];
            let tz = 1 + ((r1 >> 16) % 6) as u8;
            let hk = HouseholdGroupKind::from_id(((r1 >> 20) & 0x03) as u8);
            let n = match hk {
                HouseholdGroupKind::Solo => 1,
                HouseholdGroupKind::Couple => 2,
                HouseholdGroupKind::Roommates => 2 + ((r1 >> 24) & 0x01) as u8,
                HouseholdGroupKind::Family => 3 + ((r1 >> 24) % 3) as u8,
            };
            let mut members = Vec::with_capacity(usize::from(n));
            for mi in 0..n {
                let rm = splitmix64(r2 ^ u64::from(mi));
                let bracket = if hk == HouseholdGroupKind::Family && mi >= 2 {
                    AgeBracket::Youth
                } else if (rm & 0x07) == 0 {
                    AgeBracket::Retiree
                } else {
                    AgeBracket::Adult
                };
                let voc = VocationKind::from_id(((rm >> 4) % 9) as u8);
                let mut m = OccupantMember::new(mi, 30, bracket, voc);
                m.noise_hobby = voc.is_noisy() || ((rm >> 12) & 0x07) == 0;
                members.push(m);
            }
            let temp_jitter = (((r2 & 0xFF) as f32 / 255.0) - 0.5) * 8.0;
            let ctx = LocalAssemblageContext {
                seed: 10_000 + idx,
                biome,
                temperature_c: base_t + temp_jitter,
                aridity_01: (base_a + ((((r2 >> 8) & 0xFF) as f32 / 255.0) - 0.5) * 0.15)
                    .clamp(0.0, 1.0),
                lithology: lith,
                transect_zone: tz,
                economic_base: crate::heuristic_engine::economic_base_from_transect(tz, biome),
                wealth_01: ((r2 >> 16) & 0xFF) as f32 / 255.0,
                sustainability_01: ((r2 >> 24) & 0xFF) as f32 / 255.0,
                eccentricity_01: ((r2 >> 32) & 0xFF) as f32 / 255.0,
                culture: CultureAxis::from_id(((r2 >> 40) % 6) as u8),
                ideology: IdeologyAxis::from_id(((r2 >> 44) % 5) as u8),
                household_kind: hk,
                members,
                grid_outage_mode: false,
            };
            let mut windows = vec![(CardinalSide::South, w - 1), (CardinalSide::North, 1)];
            if w >= 6 {
                windows.push((CardinalSide::South, w - 2));
            }
            let shell = PhysicalShell {
                shell_id: format!("mc_{idx}"),
                inner_w: w,
                inner_d: d,
                ceiling_h_m: ceil_h,
                wall_thickness_m: 0.30,
                lithology: lith,
                street_door: Point::new((w / 2).min(w - 2).max(1), 0),
                window_edges: windows,
                fixed_columns: Vec::new(),
                wet_riser: None,
                allow_cellar: true,
                allow_courtyard_cutout: w >= 7 && d >= 7 && biome == BiomeClimateKind::Desert,
                is_adaptive_reuse: false,
                legacy_archetype: "greenfield".to_owned(),
            };
            let sol = synthesize_procedural_interior(
                format!("mc_{idx}"),
                ctx,
                shell,
                SolverConfig::default(),
            );
            total_us += sol.solve_time_us;
            if sol.proof.passed {
                passed += 1;
            }
            nonsense_total += sol.proof.nonsense_operators.len();
            let sig: String = sol
                .applied_operators
                .iter()
                .map(|o| o.label())
                .collect::<Vec<_>>()
                .join("+");
            *combo_counts.entry(sig).or_default() += 1;
        }

        // Compute Shannon entropy (bits) of emergent operator combinations
        let entropy_bits: f64 = combo_counts
            .values()
            .map(|&c| {
                let p = c as f64 / 1000.0;
                -p * p.log2()
            })
            .sum();

        assert_eq!(passed, 1000, "Monte Carlo pass rate must be 1000/1000");
        assert_eq!(nonsense_total, 0, "Pareto gate must yield 0 nonsense ops");
        assert!(
            entropy_bits >= 3.2,
            "Expected rich morphological diversity >= 3.2 bits, got {entropy_bits:.2}"
        );
        // Debug build should easily average < 500 us; release < 50 us
        let mean_us = total_us / 1000;
        assert!(
            mean_us < 2000,
            "Mean solve latency unexpectedly high: {mean_us} us"
        );
    }

    #[test]
    fn adaptive_reuse_9_pair_stress_matrix_passes() {
        let shells = adaptive_reuse_shells();
        let regimes = [
            // 1. Multigenerational family + frail retiree
            LocalAssemblageContext {
                seed: 8001,
                biome: BiomeClimateKind::MetroUrban,
                temperature_c: 12.0,
                aridity_01: 0.25,
                lithology: LithologyKind::Shale,
                transect_zone: 5,
                economic_base: EconomicBase::RailLogistics,
                wealth_01: 0.44,
                sustainability_01: 0.64,
                eccentricity_01: 0.72,
                culture: CultureAxis::PostIndustrial,
                ideology: IdeologyAxis::CivicCommunitarian,
                household_kind: HouseholdGroupKind::Family,
                members: vec![
                    OccupantMember::new(0, 74, AgeBracket::Retiree, VocationKind::Scholar),
                    OccupantMember::new(1, 41, AgeBracket::Adult, VocationKind::Chef),
                    OccupantMember::new(2, 39, AgeBracket::Adult, VocationKind::Weaver),
                    OccupantMember::new(3, 14, AgeBracket::Youth, VocationKind::Clerk),
                ],
                grid_outage_mode: false,
            },
            // 2. Noisy Cellist solo avant-garde
            LocalAssemblageContext {
                seed: 8002,
                biome: BiomeClimateKind::MetroUrban,
                temperature_c: 15.0,
                aridity_01: 0.30,
                lithology: LithologyKind::Basalt,
                transect_zone: 6,
                economic_base: EconomicBase::MetropolitanHub,
                wealth_01: 0.35,
                sustainability_01: 0.50,
                eccentricity_01: 0.88,
                culture: CultureAxis::EastAsian,
                ideology: IdeologyAxis::AvantGarde,
                household_kind: HouseholdGroupKind::Solo,
                members: vec![OccupantMember::new(
                    0,
                    28,
                    AgeBracket::Adult,
                    VocationKind::Cellist,
                )],
                grid_outage_mode: false,
            },
            // 3. Off-grid Alpine Baker couple
            LocalAssemblageContext {
                seed: 8003,
                biome: BiomeClimateKind::Alpine,
                temperature_c: -6.0,
                aridity_01: 0.22,
                lithology: LithologyKind::Granite,
                transect_zone: 2,
                economic_base: EconomicBase::AgriculturalMarket,
                wealth_01: 0.52,
                sustainability_01: 0.90,
                eccentricity_01: 0.76,
                culture: CultureAxis::AlpineFolk,
                ideology: IdeologyAxis::FrugalSteward,
                household_kind: HouseholdGroupKind::Couple,
                members: vec![
                    OccupantMember::new(0, 44, AgeBracket::Adult, VocationKind::Baker),
                    OccupantMember::new(1, 42, AgeBracket::Adult, VocationKind::Botanist),
                ],
                grid_outage_mode: true,
            },
        ];

        for shell in &shells {
            for (ri, ctx) in regimes.iter().enumerate() {
                let sol = synthesize_procedural_interior(
                    format!("{}_r{ri}", shell.shell_id),
                    ctx.clone(),
                    shell.clone(),
                    SolverConfig::default(),
                );
                assert!(
                    sol.proof.passed,
                    "Adaptive reuse {} x regime {ri} failed: {:?}",
                    shell.shell_id, sol.proof.hard_violations
                );
                assert!(
                    sol.proof.max_riser_dist_m <= 4,
                    "Riser tether violated on {} x regime {ri}: {}m",
                    shell.shell_id,
                    sol.proof.max_riser_dist_m
                );
                if shell.shell_id.contains("railway_arch") {
                    assert!(
                        sol.proof.daylight_max_depth_m <= 6,
                        "Railway arch single-aspect daylight inversion failed: {}m",
                        sol.proof.daylight_max_depth_m
                    );
                }
            }
        }
    }

    #[test]
    fn offgrid_bridge_resolves_outage_and_3tier_wet_core_scales() {
        // 1. Off-grid Alpine baker under grid outage
        let base = preset_alpine_bakers_refuge();
        let mut outage_ctx = base.context.clone();
        outage_ctx.grid_outage_mode = true;

        let without_bridge = synthesize_procedural_interior(
            "outage_no_bridge",
            outage_ctx.clone(),
            base.shell.clone(),
            SolverConfig {
                local_offgrid_power_bridge: false,
                ..SolverConfig::default()
            },
        );
        assert!(
            !without_bridge.proof.passed
                && without_bridge
                    .proof
                    .hard_violations
                    .iter()
                    .any(|v| v.contains("H07"))
        );

        let with_bridge = synthesize_procedural_interior(
            "outage_with_bridge",
            outage_ctx,
            base.shell,
            SolverConfig::default(),
        );
        assert!(with_bridge.proof.passed);
        assert!(with_bridge.has_local_power_bridge);

        // 2. N=4 family on 48 m^2 gets Full2Wc2Sh
        let arch = preset_railway_arch_family_reuse();
        assert_eq!(arch.program.wet_core_mode, WetCoreMode::Full2Wc2Sh);
        let wc_count = arch
            .zones
            .iter()
            .filter(|z| matches!(z.role, InteriorZoneRole::BathWc | InteriorZoneRole::BathWc2))
            .count();
        let sh_count = arch
            .zones
            .iter()
            .filter(|z| {
                matches!(
                    z.role,
                    InteriorZoneRole::BathShower | InteriorZoneRole::BathShower2
                )
            })
            .count();
        let open_vanity = arch.zones.iter().any(|z| {
            z.role == InteriorZoneRole::Vanity
                && !space_traits::has(z.traits, space_traits::PRIVATE_ENCLOSURE)
        });
        assert_eq!(wc_count, 2);
        assert_eq!(sh_count, 2);
        assert!(open_vanity);
    }
}
