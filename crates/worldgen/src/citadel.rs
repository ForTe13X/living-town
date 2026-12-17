//! Phase 5 (`v20`): Flagship Alpine Peak Castle Citadel — Stormveil-Grade Vertical Fortress.
//!
//! Anchored deterministically atop the highest glaciated Cordillera granite summit produced by
//! `geology_v3` (`~1,900..2,250 m` elevation), featuring:
//! - **12 Interlocking 3D Zones** spanning `L-2` (Rock-Cut Undercroft & Cistern) through `L0`
//!   (Gorge Viaduct Bridge, Twin-Tower Barbican Gatehouse & Stepped Outer Bailey), `L+1..L+2`
//!   (Crenellated Ramparts, Double-Height Ribbed-Vault Great Hall & Mezzanine Library `AtriumVoid`),
//!   up to `L+3..L+5` (Inner Ward Keep & Glaciated Alpine Bell Spire).
//! - **16 Directed Stormveil Traversal Edges** including a main **Portcullis** (raised from the
//!   Gatehouse Winch Room reached via the West Flanking Rampart Breach), a **One-Way Barred Gate**
//!   and **Counterweight Lift** shortcut looping cleanly from the Undercroft Cistern back to the
//!   Outer Barbican, plus a **Drop-Down Ledge** from the East Curtain Rampart to the Bailey!

use crate::{
    ChunkCoord, Point,
    region::geology::{GeologyShowcaseKind, find_showcase_site, sample_geology},
    storeys::{SpatialEdge, SpatialEdgeKind, SpatialGraph, SpatialZone},
};

#[derive(Clone, Debug)]
pub struct CitadelPlan {
    pub seed: u64,
    /// World center of the Outer Bailey Courtyard / primary fortress datum.
    pub anchor: Point,
    pub owner_chunk: ChunkCoord,
    /// Elevation (m) of the mountain ridge datum at `anchor`.
    pub base_elevation_m: f32,
    /// Elevation (m) of the highest Bell Spire pinnacle above sea level.
    pub keep_crown_elevation_m: f32,
    /// World coordinate on the Viaduct Bridge / Porte-Cochère Motor Court approach.
    pub approach_bridge_start: Point,
    /// World coordinate on the Castle Hotel Porte-Cochère Motor Court & Valet Bay.
    pub motor_court_center: Point,
    /// World coordinate inside the Outer Bailey Courtyard.
    pub courtyard_center: Point,
    /// World coordinate inside the Double-Height Ribbed-Vault Great Hall (Concierge + Banquet).
    pub great_hall_center: Point,
    /// World coordinate inside the Rock-Cut Undercroft Alpine Thermal Spa.
    pub spa_undercroft_center: Point,
    /// World coordinate inside the Keep Heritage Four-Poster Tower Suite.
    pub tower_suite_center: Point,
    /// World Y elevation (m) of the Great Hall paved stone floor.
    pub great_hall_floor_y: f32,
    /// World Y elevation (m) of the Vaulted Undercroft Thermal Spa floor.
    pub spa_floor_y: f32,
    /// World Y elevation (m) of the Keep Heritage Tower Suite floor.
    pub suite_floor_y: f32,
    /// Full Stormveil 12-zone / 16-edge interlocking 3D spatial graph.
    pub graph: SpatialGraph,
    /// Compile-time physics-oracle structural BVH, SIA-261 roof truss & 6-DoF scree verdict.
    pub oracle: crate::site_oracle::CitadelOracleVerdict,
}

impl CitadelPlan {
    /// Re-run or inspect the compile-time physics-oracle validation for this citadel.
    pub fn validate_site_oracle(&self) -> Result<(), String> {
        self.oracle.validate()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleHolidayState {
    HomeDriveway,
    DrivingHighway,
    RestStopBay,
    PorteCochereDropoff,
    ValetParkingBay,
    DrivingHome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LuggageState {
    InHomeWardrobe,
    PackedInHand,
    StowedInCarTrunk,
    OnBellCart,
    UnpackedInSuiteWardrobe,
    RepackedWithSouvenir,
}

/// One stage in the 14-stage end-to-end "Driving to the Alpine Castle Hotel for a Holiday Vacation"
/// adaptive-reuse lifecycle (`Report 33`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CastleHotelStageSpec {
    pub stage_num: u8,
    pub day: u8,
    pub minute_of_day: u16,
    pub title: &'static str,
    pub action: &'static str,
    pub location: &'static str,
    pub temp_c_tenths: i16,
    pub space_traits: u64,
    pub object_traits: u64,
    pub vehicle: VehicleHolidayState,
    pub luggage: LuggageState,
    pub expense_usd: u16,
    pub needs_fulfilled: &'static str,
}

/// Complete 14-stage continuous vacation itinerary (Day 1 `09:00` → Day 2 `10:30`).
pub const fn castle_hotel_holiday_stages() -> [CastleHotelStageSpec; 14] {
    use crate::interior_program::space_traits as st;
    const INDOOR: u64 = st::OVERHEAD_SHELTER | st::ENCLOSED_INDOOR | st::POWERED | st::WATER_ACTIVE;
    const OBJ_PLATED: u64 = 1 << 2;
    const OBJ_HOT_BEV: u64 = 1 << 4;
    const OBJ_CARRY_BAG: u64 = 1 << 8;
    const OBJ_HYGIENE: u64 = 1 << 14;

    [
        CastleHotelStageSpec {
            stage_num: 1,
            day: 1,
            minute_of_day: 9 * 60,
            title: "Home Prep & Suitcase Packing",
            action: "ChangeClothes",
            location: "home_bedroom",
            temp_c_tenths: 200,
            space_traits: INDOOR | st::HOME_DWELLING | st::GARMENT_STORAGE | st::PRIVATE_ENCLOSURE,
            object_traits: OBJ_CARRY_BAG,
            vehicle: VehicleHolidayState::HomeDriveway,
            luggage: LuggageState::PackedInHand,
            expense_usd: 0,
            needs_fulfilled: "autonomy,cold_readiness,garment_continuity",
        },
        CastleHotelStageSpec {
            stage_num: 2,
            day: 1,
            minute_of_day: 9 * 60 + 45,
            title: "Trunk Load & Highway Departure",
            action: "CommuteTravel",
            location: "regional_highway",
            temp_c_tenths: 140,
            space_traits: st::VEHICLE_CABIN
                | st::OVERHEAD_SHELTER
                | st::ENCLOSED_INDOOR
                | st::SEAT_SUPPORT,
            object_traits: 0,
            vehicle: VehicleHolidayState::DrivingHighway,
            luggage: LuggageState::StowedInCarTrunk,
            expense_usd: 0,
            needs_fulfilled: "mobility,transition_ritual",
        },
        CastleHotelStageSpec {
            stage_num: 3,
            day: 1,
            minute_of_day: 11 * 60 + 30,
            title: "Alpine Valley Service Stop (Fuel, WC & Coffee)",
            action: "UseToilet",
            location: "valley_rest_stop",
            temp_c_tenths: 20,
            space_traits: INDOOR
                | st::PUBLIC_ZONE
                | st::PRIVATE_ENCLOSURE
                | st::EXCLUSIVE_SLOT
                | st::PLUMBING_TOILET
                | st::PLUMBING_BASIN,
            object_traits: 0,
            vehicle: VehicleHolidayState::RestStopBay,
            luggage: LuggageState::StowedInCarTrunk,
            expense_usd: 54,
            needs_fulfilled: "bladder,thirst,vehicle_fuel,stretch",
        },
        CastleHotelStageSpec {
            stage_num: 4,
            day: 1,
            minute_of_day: 13 * 60 + 30,
            title: "Viaduct Porte-Cochere Arrival & Valet Handoff",
            action: "Idle",
            location: "castle_motor_court",
            temp_c_tenths: -60,
            space_traits: st::OVERHEAD_SHELTER
                | st::PUBLIC_ZONE
                | st::VALET_ARRIVAL
                | st::FORMAL_VENUE,
            object_traits: 0,
            vehicle: VehicleHolidayState::PorteCochereDropoff,
            luggage: LuggageState::OnBellCart,
            expense_usd: 20,
            needs_fulfilled: "aesthetic_awe,arrival_shelter,safe_parking",
        },
        CastleHotelStageSpec {
            stage_num: 5,
            day: 1,
            minute_of_day: 13 * 60 + 45,
            title: "Great Hall Concierge Check-In & Room Key",
            action: "Idle",
            location: "castle_great_hall_reception",
            temp_c_tenths: 210,
            space_traits: INDOOR | st::PUBLIC_ZONE | st::FORMAL_VENUE | st::SEAT_SUPPORT,
            object_traits: 0,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::OnBellCart,
            expense_usd: 340,
            needs_fulfilled: "hospitality_belonging,thermal_recovery,orientation",
        },
        CastleHotelStageSpec {
            stage_num: 6,
            day: 1,
            minute_of_day: 14 * 60 + 5,
            title: "Tower Suite Arrival, Unpack & Freshen-Up",
            action: "ChangeClothes",
            location: "castle_tower_suite",
            temp_c_tenths: 215,
            space_traits: INDOOR
                | st::HOME_DWELLING
                | st::PRIVATE_ENCLOSURE
                | st::GARMENT_STORAGE
                | st::SUPINE_SUPPORT
                | st::PLUMBING_BASIN,
            object_traits: 0,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 0,
            needs_fulfilled: "privacy,hygiene,territory,mountain_view",
        },
        CastleHotelStageSpec {
            stage_num: 7,
            day: 1,
            minute_of_day: 15 * 60,
            title: "Mezzanine Library Afternoon Tea & Reading",
            action: "EatMeal",
            location: "castle_mezzanine_library",
            temp_c_tenths: 210,
            space_traits: INDOOR
                | st::PUBLIC_ZONE
                | st::QUIET_NORM
                | st::SEAT_SUPPORT
                | st::TABLE_SUPPORT
                | st::THIRD_PLACE,
            object_traits: OBJ_PLATED | OBJ_HOT_BEV,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 18,
            needs_fulfilled: "thirst,light_hunger,cognitive_rest,interior_awe",
        },
        CastleHotelStageSpec {
            stage_num: 8,
            day: 1,
            minute_of_day: 16 * 60 + 30,
            title: "Undercroft Alpine Thermal Spa & Cedar Sauna",
            action: "TakeShower",
            location: "castle_undercroft_spa",
            temp_c_tenths: 280,
            space_traits: INDOOR
                | st::POOL_SPA
                | st::PLUMBING_HYGIENE
                | st::PRIVATE_ENCLOSURE
                | st::EXCLUSIVE_SLOT
                | st::GARMENT_STORAGE,
            object_traits: OBJ_HYGIENE,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 65,
            needs_fulfilled: "stress_recovery,deep_warmth,wellness_novelty",
        },
        CastleHotelStageSpec {
            stage_num: 9,
            day: 1,
            minute_of_day: 18 * 60 + 45,
            title: "Suite Evening Formal Dress Ritual",
            action: "ChangeClothes",
            location: "castle_tower_suite",
            temp_c_tenths: 215,
            space_traits: INDOOR
                | st::HOME_DWELLING
                | st::PRIVATE_ENCLOSURE
                | st::GARMENT_STORAGE
                | st::PLUMBING_BASIN,
            object_traits: 0,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 0,
            needs_fulfilled: "social_ritual,dress_smart_prep",
        },
        CastleHotelStageSpec {
            stage_num: 10,
            day: 1,
            minute_of_day: 19 * 60 + 30,
            title: "Great Hall Candlelit Heritage Banquet",
            action: "EatMeal",
            location: "castle_great_hall_banquet",
            temp_c_tenths: 215,
            space_traits: INDOOR
                | st::FORMAL_VENUE
                | st::CO_DINING
                | st::DRESS_SMART
                | st::SEAT_SUPPORT
                | st::TABLE_SUPPORT
                | st::COOKING_HEAT,
            object_traits: OBJ_PLATED | OBJ_HOT_BEV,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 85,
            needs_fulfilled: "hunger,thirst,co_dining_social,culinary_awe",
        },
        CastleHotelStageSpec {
            stage_num: 11,
            day: 1,
            minute_of_day: 21 * 60 + 15,
            title: "Hearth Live Chamber Music & Coat-Checked Rampart Walk",
            action: "LeisureActivity",
            location: "castle_hearth_and_rampart",
            temp_c_tenths: -90,
            space_traits: st::PUBLIC_ZONE
                | st::LIVE_MUSIC
                | st::STAGE_VIEW
                | st::OUTDOOR_PATIO
                | st::SEAT_SUPPORT
                | st::THIRD_PLACE,
            object_traits: 0,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 0,
            needs_fulfilled: "culture,music_awe,starlit_vista,thermal_safety",
        },
        CastleHotelStageSpec {
            stage_num: 12,
            day: 1,
            minute_of_day: 22 * 60 + 45,
            title: "Tower Suite Four-Poster Night Rest",
            action: "Sleep",
            location: "castle_tower_suite",
            temp_c_tenths: 195,
            space_traits: INDOOR
                | st::HOME_DWELLING
                | st::PRIVATE_ENCLOSURE
                | st::SUPINE_SUPPORT
                | st::QUIET_RESIDENTIAL
                | st::GARMENT_STORAGE,
            object_traits: 0,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 0,
            needs_fulfilled: "fatigue_full_recovery,quiet_safety",
        },
        CastleHotelStageSpec {
            stage_num: 13,
            day: 2,
            minute_of_day: 8 * 60 + 30,
            title: "Morning Breakfast, Bailey Stroll & Paid Souvenir Shop",
            action: "EatMeal",
            location: "castle_hall_and_bailey",
            temp_c_tenths: 205,
            space_traits: INDOOR
                | st::PUBLIC_ZONE
                | st::CO_DINING
                | st::SEAT_SUPPORT
                | st::TABLE_SUPPORT
                | st::COOKING_HEAT,
            object_traits: OBJ_PLATED | OBJ_HOT_BEV | OBJ_CARRY_BAG,
            vehicle: VehicleHolidayState::ValetParkingBay,
            luggage: LuggageState::UnpackedInSuiteWardrobe,
            expense_usd: 28,
            needs_fulfilled: "morning_hunger,souvenir_memory,legal_retail",
        },
        CastleHotelStageSpec {
            stage_num: 14,
            day: 2,
            minute_of_day: 10 * 60 + 30,
            title: "Repack, Checkout, Valet Car Retrieval & Drive Home",
            action: "CommuteTravel",
            location: "castle_motor_court_to_home",
            temp_c_tenths: -40,
            space_traits: st::VEHICLE_CABIN
                | st::OVERHEAD_SHELTER
                | st::ENCLOSED_INDOOR
                | st::SEAT_SUPPORT
                | st::VALET_ARRIVAL,
            object_traits: 0,
            vehicle: VehicleHolidayState::DrivingHome,
            luggage: LuggageState::RepackedWithSouvenir,
            expense_usd: 0,
            needs_fulfilled: "closure,vehicle_continuity,home_return",
        },
    ]
}

/// Deterministically synthesizes the flagship Alpine Peak Castle Citadel for any `seed`.
pub fn peak_castle_for_seed(seed: u64) -> CitadelPlan {
    let peak = find_showcase_site(seed, GeologyShowcaseKind::AlpinePeak);
    let g = sample_geology(seed, peak);
    // Elevate the fortress plinth cleanly above the highest granite crest within the compound
    // footprint so snow ridges never slice across the Barbican Gatehouse, bridge, or Great Hall.
    let mut summit_m = g.elevation_m;
    for dz in (-38..=54).step_by(4) {
        for dx in (-22..=22).step_by(4) {
            let h = sample_geology(seed, Point::new(peak.x + dx, peak.y + dz)).elevation_m;
            if h > summit_m {
                summit_m = h;
            }
        }
    }
    let base_y = summit_m + 2.0;
    let courtyard_y = base_y + 2.0;
    let hall_y = base_y + 5.2;
    let keep_crown_y = base_y + 40.5;

    let zones = vec![
        SpatialZone {
            id: 0,
            name: "Gorge Viaduct Approach Bridge",
            floor_level: 0,
            elevation_m: courtyard_y,
            ceiling_height_m: 0.0,
            is_atrium_void: false,
            footprint_m: [-5.0, 20.0, 5.0, 52.0],
        },
        SpatialZone {
            id: 1,
            name: "Twin-Tower Barbican Gatehouse",
            floor_level: 0,
            elevation_m: courtyard_y,
            ceiling_height_m: 6.5,
            is_atrium_void: false,
            footprint_m: [-11.0, 11.0, 11.0, 20.0],
        },
        SpatialZone {
            id: 2,
            name: "Stepped Outer Bailey Courtyard",
            floor_level: 0,
            elevation_m: courtyard_y,
            ceiling_height_m: 0.0,
            is_atrium_void: false,
            footprint_m: [-14.0, -11.0, 14.0, 11.0],
        },
        SpatialZone {
            id: 3,
            name: "West Cliff Flanking Breach & Ladder",
            floor_level: 0,
            elevation_m: courtyard_y - 1.5,
            ceiling_height_m: 0.0,
            is_atrium_void: false,
            footprint_m: [-22.0, 4.0, -14.0, 24.0],
        },
        SpatialZone {
            id: 4,
            name: "West Crenellated Rampart Wall-Walk",
            floor_level: 1,
            elevation_m: courtyard_y + 6.8,
            ceiling_height_m: 0.0,
            is_atrium_void: false,
            footprint_m: [-18.0, -14.0, -13.0, 14.0],
        },
        SpatialZone {
            id: 5,
            name: "Barbican Portcullis Winch Chamber",
            floor_level: 1,
            elevation_m: courtyard_y + 6.8,
            ceiling_height_m: 4.0,
            is_atrium_void: false,
            footprint_m: [-7.0, 12.0, 7.0, 18.0],
        },
        SpatialZone {
            id: 6,
            name: "East Crenellated Rampart & Watchtower",
            floor_level: 1,
            elevation_m: courtyard_y + 6.8,
            ceiling_height_m: 0.0,
            is_atrium_void: false,
            footprint_m: [13.0, -14.0, 18.0, 14.0],
        },
        SpatialZone {
            id: 7,
            name: "Double-Height Ribbed-Vault Great Hall",
            floor_level: 1,
            elevation_m: hall_y,
            ceiling_height_m: 11.5,
            is_atrium_void: false,
            footprint_m: [-12.0, -25.0, 12.0, -11.0],
        },
        SpatialZone {
            id: 8,
            name: "Great Hall Mezzanine Library (Atrium Void)",
            floor_level: 2,
            elevation_m: hall_y + 5.4,
            ceiling_height_m: 5.8,
            is_atrium_void: true,
            footprint_m: [-11.5, -24.5, 11.5, -18.5],
        },
        SpatialZone {
            id: 9,
            name: "Rock-Cut Subterranean Undercroft & Cistern",
            floor_level: -2,
            elevation_m: base_y - 6.5,
            ceiling_height_m: 5.2,
            is_atrium_void: false,
            footprint_m: [-16.0, -22.0, 6.0, 8.0],
        },
        SpatialZone {
            id: 10,
            name: "Inner Ward Keep Throne & Solar",
            floor_level: 3,
            elevation_m: hall_y + 11.5,
            ceiling_height_m: 7.5,
            is_atrium_void: false,
            footprint_m: [-9.0, -34.0, 9.0, -22.0],
        },
        SpatialZone {
            id: 11,
            name: "Glaciated Alpine Summit Bell Spire",
            floor_level: 5,
            elevation_m: hall_y + 21.0,
            ceiling_height_m: 14.0,
            is_atrium_void: false,
            footprint_m: [-5.5, -31.5, 5.5, -24.5],
        },
    ];

    let edges = vec![
        // 0: Bridge -> Barbican Gatehouse
        SpatialEdge {
            from: 0,
            to: 1,
            kind: SpatialEdgeKind::OpenArchway,
            bidirectional: true,
        },
        // 1: Barbican Portcullis -> Outer Bailey (initially locked until Winch Chamber 5 is reached!)
        SpatialEdge {
            from: 1,
            to: 2,
            kind: SpatialEdgeKind::Portcullis { lever_zone: 5 },
            bidirectional: true,
        },
        // 2: Stormveil flanking path: Bridge -> West Cliff Breach
        SpatialEdge {
            from: 0,
            to: 3,
            kind: SpatialEdgeKind::OpenArchway,
            bidirectional: true,
        },
        // 3: West Breach Ladder -> West Rampart Wall-Walk
        SpatialEdge {
            from: 3,
            to: 4,
            kind: SpatialEdgeKind::Ladder,
            bidirectional: true,
        },
        // 4: West Rampart -> Barbican Winch Chamber (raises the main Portcullis!)
        SpatialEdge {
            from: 4,
            to: 5,
            kind: SpatialEdgeKind::Door,
            bidirectional: true,
        },
        // 5: West Rampart -> Double-Height Great Hall side gallery
        SpatialEdge {
            from: 4,
            to: 7,
            kind: SpatialEdgeKind::Door,
            bidirectional: true,
        },
        // 6: Outer Bailey Grand Stair -> Double-Height Great Hall main portal
        SpatialEdge {
            from: 2,
            to: 7,
            kind: SpatialEdgeKind::GrandStair,
            bidirectional: true,
        },
        // 7: Great Hall -> Mezzanine Library Atrium Overlook
        SpatialEdge {
            from: 7,
            to: 8,
            kind: SpatialEdgeKind::GrandStair,
            bidirectional: true,
        },
        // 8: Mezzanine Library -> East Rampart Wall-Walk
        SpatialEdge {
            from: 8,
            to: 6,
            kind: SpatialEdgeKind::Door,
            bidirectional: true,
        },
        // 9: East Rampart Drop-Down Ledge -> Outer Bailey Courtyard (one-way vertical drop!)
        SpatialEdge {
            from: 6,
            to: 2,
            kind: SpatialEdgeKind::DropDownLedge,
            bidirectional: false,
        },
        // 10: Great Hall -> Rock-Cut Subterranean Undercroft & Cistern
        SpatialEdge {
            from: 7,
            to: 9,
            kind: SpatialEdgeKind::SpiralTowerStair,
            bidirectional: true,
        },
        // 11: Undercroft Counterweight Lift -> Outer Bailey Courtyard
        SpatialEdge {
            from: 9,
            to: 2,
            kind: SpatialEdgeKind::CounterweightLift,
            bidirectional: true,
        },
        // 12: Stormveil One-Way Barred Shortcut: Barbican (1) <-> Undercroft (9), unlocked from 9!
        SpatialEdge {
            from: 1,
            to: 9,
            kind: SpatialEdgeKind::OneWayBarredGate { unlock_side: 9 },
            bidirectional: true,
        },
        // 13: Mezzanine Library -> Inner Ward Keep Throne & Solar
        SpatialEdge {
            from: 8,
            to: 10,
            kind: SpatialEdgeKind::GrandStair,
            bidirectional: true,
        },
        // 14: Inner Ward Keep -> Alpine Summit Bell Spire
        SpatialEdge {
            from: 10,
            to: 11,
            kind: SpatialEdgeKind::SpiralTowerStair,
            bidirectional: true,
        },
        // 15: East Rampart -> Inner Ward Keep side postern
        SpatialEdge {
            from: 6,
            to: 10,
            kind: SpatialEdgeKind::Ladder,
            bidirectional: true,
        },
    ];

    let mut plan = CitadelPlan {
        seed,
        anchor: peak,
        owner_chunk: peak.chunk(),
        base_elevation_m: base_y,
        keep_crown_elevation_m: keep_crown_y,
        approach_bridge_start: Point::new(peak.x, peak.y + 38),
        motor_court_center: Point::new(peak.x, peak.y + 46),
        courtyard_center: Point::new(peak.x, peak.y + 2),
        great_hall_center: Point::new(peak.x, peak.y - 18),
        spa_undercroft_center: Point::new(peak.x - 4, peak.y - 10),
        tower_suite_center: Point::new(peak.x, peak.y - 29),
        great_hall_floor_y: hall_y,
        spa_floor_y: base_y - 4.5,
        suite_floor_y: hall_y + 11.5,
        graph: SpatialGraph { zones, edges },
        oracle: crate::site_oracle::CitadelOracleVerdict {
            anchor: peak,
            bvh_part_count: 0,
            structural_overlaps: Vec::new(),
            alpine_roof_truss: crate::physics_oracle::StructuralTrussVerdict {
                structure_name: "pending",
                passed: false,
                max_deflection_mm: 0.0,
                max_stress_ratio: 0.0,
                factor_of_safety: 0.0,
                limit_deflection_mm: 0.0,
                member_count: 0,
            },
            great_hall_vault: crate::physics_oracle::StructuralTrussVerdict {
                structure_name: "pending",
                passed: false,
                max_deflection_mm: 0.0,
                max_stress_ratio: 0.0,
                factor_of_safety: 0.0,
                limit_deflection_mm: 0.0,
                member_count: 0,
            },
            barbican_bridge_truss: crate::physics_oracle::StructuralTrussVerdict {
                structure_name: "pending",
                passed: false,
                max_deflection_mm: 0.0,
                max_stress_ratio: 0.0,
                factor_of_safety: 0.0,
                limit_deflection_mm: 0.0,
                member_count: 0,
            },
            slope_scree: crate::site_oracle::SettledSlopeSite {
                site_label: "pending",
                anchor: peak,
                chunk: peak.chunk(),
                poses: Vec::new(),
                audit: crate::physics_oracle::SettlingAudit {
                    prop_count: 0,
                    remaining_overlaps: 0,
                    max_ground_clip_mm: 0.0,
                    max_ground_gap_mm: 0.0,
                    mean_slope_tilt_deg: 0.0,
                    determinism_hash64: 0,
                },
            },
            blake3_digest: [0u8; 32],
            passed: false,
        },
    };
    plan.oracle = crate::site_oracle::compile_and_validate_citadel(&plan);
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn alpine_peak_castle_anchors_on_glaciated_peak_and_closes_stormveil_shortcut_loops() {
        let plan = peak_castle_for_seed(42);
        assert!(
            plan.base_elevation_m >= 1_800.0,
            "expected peak castle >= 1800 m, got {:.1} m",
            plan.base_elevation_m
        );
        assert!(plan.keep_crown_elevation_m > plan.base_elevation_m + 35.0);
        assert_eq!(plan.graph.zones.len(), 12);
        assert_eq!(plan.graph.edges.len(), 16);

        // Before unlocking any shortcuts, direct Barbican -> Bailey Portcullis (edge 1) and
        // Barbican -> Undercroft Barred Gate (edge 12) remain closed, yet the West Flanking
        // Breach reaches all upper ramparts, Great Hall, Winch Room, and Undercroft.
        let initial = plan.graph.reachable_from(0, &BTreeSet::new());
        assert!(
            initial.contains(&5),
            "flank breach must reach Winch Chamber"
        );
        assert!(
            initial.contains(&9),
            "Great Hall spiral stair must reach Undercroft"
        );

        // Progressive Stormveil exploration automatically unlocks BOTH the Portcullis (edge 1)
        // AND the One-Way Barred Gate shortcut (edge 12), achieving 12/12 full fortress reachability.
        let (unlocked, reached) = plan.graph.explore_and_unlock_shortcuts(0);
        assert!(
            unlocked.contains(&1),
            "Portcullis must unlock from Winch Chamber"
        );
        assert!(
            unlocked.contains(&12),
            "One-Way Barred Gate must unlock from Undercroft side"
        );
        assert_eq!(reached.len(), 12, "all 12 fortress zones must be reachable");

        assert!(
            plan.validate_site_oracle().is_ok(),
            "citadel site oracle failed: {:?}",
            plan.oracle
        );
        assert_eq!(plan.oracle.structural_overlaps.len(), 0);
        assert!(plan.oracle.alpine_roof_truss.factor_of_safety >= 2.0);
        assert!(plan.oracle.great_hall_vault.factor_of_safety >= 1.45);
        assert!(plan.oracle.slope_scree.audit.max_ground_clip_mm < 2.0);
    }
}
