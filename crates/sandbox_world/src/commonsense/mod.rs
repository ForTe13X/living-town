//! Report 12 Phases P0–P2 — Commonsense "Abstract Machine" Observer, Gate, Scorer & Micro-Cliques.
//!
//! Derives Layer 0 compact trait masks from live `Sandbox` state (zero-allocation O(1) `ItemKind`
//! LUT), compiles `assets/rules/commonsense_v1.json` into flat postfix `PredOp` bytecode plus
//! branchless `FastMaskPred` masks (`blake3` hash-stamped), evaluates Layer 1 hard invariants
//! (`H01`–`H15`) with cycle-guarded depth-2 repair search (`request_assemblage`), selects among
//! feasible candidates via fixed-point Q0.16 `EXP_NEG_LUT` Boltzmann scoring (`score_candidates`)
//! and permutation-invariant `|C| <= 6` micro-cliques (`solve_micro_clique`), without mutating
//! frozen `v215` worldgen determinism.
#![warn(clippy::unwrap_used)]

pub mod clique;
pub mod pack;
pub mod repair;
pub mod scorer;
pub mod traits;
pub mod vm;

pub use clique::{
    AffinityInvite, AffinityOuting, CliqueAssignment, CliqueMember, MAX_CLIQUE_SIZE,
    solve_affinity_clique,
};
pub use pack::{CompiledDiagram, DEFAULT_PACK_JSON, DecisionTrace, default_diagram};
pub use repair::{GateOutcome, MAX_REPAIR_DEPTH, RepairAction, parse_repair};
pub use scorer::{
    CandidateInput, EXP_LUT_LEN, EXP_LUT_STEP_ML, EXP_NEG_LUT, FastMaskPred, ScoredChoice,
    exp_neg_q16,
};
pub use traits::{
    ALL_ITEMS, ActionClass, GarmentTraits, ITEM_KIND_COUNT, MLogit, ObjectTraits, SpaceTraits,
    atomic_tag, garment_key, is_stationary_atomic, item_index, media_base_traits,
};
pub use vm::{AxiomTier, EvalInput, GateMode, RuleExpr, flag_bits};

use crate::agents::AgentId;
use crate::inhabitants::{Activity as InhabitantActivity, Resident};
use crate::needs::{ConditionFlags, NeedsPacked};
use crate::ownership::OwnershipZone;
use crate::routines::atomic::{AtomicKind, ClothingState, MediaChannel};
use crate::weather::{PrecipitationState, WeatherKind};
use crate::{Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::config::R2VenueKind;
use worldgen::furnishing::activity::ActivityKind;
use worldgen::furnishing::domestic::DomesticRole;
use worldgen::regional::CivicVenue;
use worldgen::storeys::{FloorCellKind, StoreyPosition};
use worldgen::{BuildingKind, Point, PropRole, RoomKind};

/// Anonymized structural trace tuple emitted to JSONL for offline deduplication & SLM auditing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceTuple {
    /// First 12 lowercase hex chars of the deterministic `blake3` structural signature hash.
    pub sig: String,
    /// First 16 lowercase hex chars of the compiled rule pack's `blake3` digest.
    pub pack_hash: String,
    pub mode: GateMode,
    pub actor_kind: &'static str,
    pub hour: u8,
    pub weather: &'static str,
    pub temp_bucket: &'static str,
    pub room: String,
    pub action: String,
    pub media: &'static str,
    pub garment: &'static str,
    pub posture: &'static str,
    pub space_traits: Vec<&'static str>,
    pub object_traits: Vec<&'static str>,
    pub garment_traits: Vec<&'static str>,
    pub occupied_by_other: bool,
    pub on_shift: bool,
    pub conditions: Vec<&'static str>,
    pub needs_bucket: [(&'static str, &'static str); 3],
    pub violated_axioms: Vec<String>,
    pub soft_energy_ml: MLogit,
    pub top_clauses: Vec<(String, MLogit)>,
    /// `[seed, actor_id, minute_of_day]` kept strictly out of `sig` for reproducibility jumps.
    pub sample_ref: [u64; 3],
}

fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

const fn weather_tag(kind: WeatherKind, precip: PrecipitationState) -> &'static str {
    match precip {
        PrecipitationState::HeavyStorm => "heavy_storm",
        PrecipitationState::Rain => "rain",
        PrecipitationState::LightRain => "light_rain",
        PrecipitationState::Snow => "snow",
        PrecipitationState::None => match kind {
            WeatherKind::Clear => "clear",
            WeatherKind::Overcast => "overcast",
            WeatherKind::Rain => "rain",
            WeatherKind::Storm => "heavy_storm",
            WeatherKind::Fog => "fog",
            WeatherKind::ColdSnap => "cold_snap",
        },
    }
}

const fn temp_bucket(temp_c_tenths: i16) -> &'static str {
    if temp_c_tenths < 0 {
        "freezing"
    } else if temp_c_tenths < 60 {
        "cold"
    } else if temp_c_tenths < 140 {
        "cool"
    } else if temp_c_tenths < 240 {
        "mild"
    } else {
        "warm"
    }
}

const fn need_bucket(val: u8) -> &'static str {
    if val >= 75 {
        "high"
    } else if val >= 40 {
        "med"
    } else {
        "low"
    }
}

const fn media_tag(media: MediaChannel) -> &'static str {
    match media {
        MediaChannel::None => "none",
        MediaChannel::Television(_) => "television",
        MediaChannel::Radio(_) => "radio",
        MediaChannel::Reading(_) => "reading",
        MediaChannel::Headphones(_) => "headphones",
        MediaChannel::HandheldGame(_) => "handheld_game",
    }
}

fn condition_names(cond: ConditionFlags) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (flag, name) in [
        (ConditionFlags::COLD, "COLD"),
        (ConditionFlags::SPRAIN, "SPRAIN"),
        (ConditionFlags::CUT, "CUT"),
        (ConditionFlags::FEVER, "FEVER"),
        (ConditionFlags::WET, "WET"),
    ] {
        if cond.has(flag) {
            out.push(name);
        }
    }
    out
}

fn structural_sig(tuple: &TraceTuple) -> String {
    let mut h = blake3::Hasher::new();
    h.update(tuple.actor_kind.as_bytes());
    h.update(&[0, tuple.hour, 0]);
    h.update(tuple.weather.as_bytes());
    h.update(&[0]);
    h.update(tuple.temp_bucket.as_bytes());
    h.update(&[0]);
    h.update(tuple.room.as_bytes());
    h.update(&[0]);
    h.update(tuple.action.as_bytes());
    h.update(&[0]);
    h.update(tuple.media.as_bytes());
    h.update(&[0]);
    h.update(tuple.garment.as_bytes());
    h.update(&[0]);
    h.update(tuple.posture.as_bytes());
    h.update(&[
        0,
        u8::from(tuple.occupied_by_other),
        u8::from(tuple.on_shift),
        0,
    ]);
    for s in &tuple.space_traits {
        h.update(s.as_bytes());
        h.update(b",");
    }
    h.update(&[0]);
    for s in &tuple.object_traits {
        h.update(s.as_bytes());
        h.update(b",");
    }
    h.update(&[0]);
    for ax in &tuple.violated_axioms {
        h.update(ax.as_bytes());
        h.update(b",");
    }
    let hex = h.finalize().to_hex();
    hex.as_str()[..12].to_owned()
}

#[allow(clippy::too_many_arguments)]
fn build_tuple(
    diagram: &CompiledDiagram,
    mode: GateMode,
    actor_kind: &'static str,
    actor_id: u64,
    seed: u64,
    room: String,
    media: &'static str,
    garment_name: &'static str,
    weather_name: &'static str,
    needs: NeedsPacked,
    cond: ConditionFlags,
    input: &EvalInput<'_>,
    trace: DecisionTrace,
) -> TraceTuple {
    let posture = if input.actor_riding {
        "riding"
    } else if input.actor_lying {
        "lying"
    } else if input.actor_seated {
        "seated"
    } else if input.actor_moving {
        "moving"
    } else {
        "standing"
    };
    let violated_axioms: Vec<String> = (0..usize::from(trace.violated_count).min(4))
        .map(|i| diagram.axiom_id(trace.violated_axioms[i]).to_owned())
        .collect();
    let top_clauses: Vec<(String, MLogit)> = (0..usize::from(trace.clause_hit_count).min(4))
        .map(|i| {
            let hit = trace.top_clauses[i];
            (diagram.clause_id(hit.clause_idx).to_owned(), hit.delta_ml)
        })
        .collect();
    let mut tuple = TraceTuple {
        sig: String::new(),
        pack_hash: format!("{:016x}", trace.pack_hash_prefix),
        mode,
        actor_kind,
        hour: ((input.minute_of_day % 1440) / 60) as u8,
        weather: weather_name,
        temp_bucket: temp_bucket(input.temp_c_tenths),
        room,
        action: input.action.to_owned(),
        media,
        garment: garment_name,
        posture,
        space_traits: input.space.names(),
        object_traits: input.object_or_media.names(),
        garment_traits: input.garment.names(),
        occupied_by_other: input.space_occupied_by_other,
        on_shift: input.actor_on_shift,
        conditions: condition_names(cond),
        needs_bucket: [
            ("hunger", need_bucket(needs.hunger)),
            ("fatigue", need_bucket(needs.fatigue)),
            ("hygiene", need_bucket(100u8.saturating_sub(needs.hygiene))),
        ],
        violated_axioms,
        soft_energy_ml: trace.soft_energy_ml,
        top_clauses,
        sample_ref: [seed, actor_id, u64::from(input.minute_of_day % 1440)],
    };
    tuple.sig = structural_sig(&tuple);
    tuple
}

fn derive_space_at(
    world: &Sandbox,
    pos: StoreyPosition,
    riding: bool,
    other_positions: &[StoreyPosition],
) -> (SpaceTraits, String, bool) {
    let mut bits = 0u64;
    let mut room_label = "exterior".to_owned();
    let mut occupied_by_other = false;

    if riding {
        bits |= SpaceTraits::VEHICLE_CABIN
            | SpaceTraits::OVERHEAD_SHELTER
            | SpaceTraits::ENCLOSED_INDOOR
            | SpaceTraits::SEAT_SUPPORT
            | SpaceTraits::PUBLIC_ZONE;
        return (SpaceTraits(bits), "vehicle_cabin".to_owned(), false);
    }

    match world.ownership_at(pos) {
        OwnershipZone::Public => bits |= SpaceTraits::PUBLIC_ZONE,
        OwnershipZone::Private => bits |= SpaceTraits::HOME_DWELLING,
        OwnershipZone::StaffOnly | OwnershipZone::Restricted => {
            bits |= SpaceTraits::RESTRICTED_STAFF;
        }
    }

    if world.utility_power_available() {
        bits |= SpaceTraits::POWERED;
    }
    if world.utility_water_available() {
        bits |= SpaceTraits::WATER_ACTIVE;
    }

    let mut room_kind = None;
    if let Some(plan) = world.active_building_plan() {
        bits |= SpaceTraits::OVERHEAD_SHELTER | SpaceTraits::ENCLOSED_INDOOR;
        if matches!(plan.kind, BuildingKind::House | BuildingKind::Apartment) {
            bits |= SpaceTraits::HOME_DWELLING;
        }
        if plan.kind == BuildingKind::Hospital || plan.civic_venue() == Some(CivicVenue::Cinema) {
            bits |= SpaceTraits::QUIET_NORM;
        }
        if let WorldSource::Region(region) = world.worldgen()
            && let Some(venue) = region.building_r2_venue(plan.id)
        {
            match venue {
                R2VenueKind::Gym | R2VenueKind::SportsCourt => {
                    bits |= SpaceTraits::ATHLETIC_VENUE;
                }
                R2VenueKind::Restaurant => {
                    bits |= SpaceTraits::FORMAL_VENUE
                        | SpaceTraits::SEAT_SUPPORT
                        | SpaceTraits::TABLE_SUPPORT;
                }
                R2VenueKind::PartyHall | R2VenueKind::KaraokeLounge => {
                    bits |= SpaceTraits::SEAT_SUPPORT;
                }
            }
        }
        if let Some(interior) = world.active_interior() {
            if let Some(floor) = interior.floor(pos.level) {
                if let Some(FloorCellKind::Room(rk)) = floor.cell(pos.point) {
                    room_kind = Some(rk);
                    room_label = format!("indoor_{rk:?}").to_ascii_lowercase();
                    if rk == RoomKind::Bath {
                        bits |= SpaceTraits::PRIVATE_ENCLOSURE | SpaceTraits::SANITARY_HAZARD;
                        occupied_by_other = other_positions.iter().any(|&op| {
                            op.level == pos.level
                                && op.point != pos.point
                                && floor.cell(op.point) == Some(FloorCellKind::Room(RoomKind::Bath))
                                && manhattan(op.point, pos.point) <= 4
                        });
                    } else if rk == RoomKind::Reading || rk == RoomKind::Ward {
                        bits |= SpaceTraits::QUIET_NORM;
                    }
                }
                for prop in &floor.props {
                    if manhattan(prop.point, pos.point) > 2 {
                        continue;
                    }
                    match prop.role {
                        PropRole::Chair => bits |= SpaceTraits::SEAT_SUPPORT,
                        PropRole::Table => bits |= SpaceTraits::TABLE_SUPPORT,
                        PropRole::Cot | PropRole::BedFoot => bits |= SpaceTraits::SUPINE_SUPPORT,
                        PropRole::Counter if room_kind == Some(RoomKind::Kitchen) => {
                            bits |= SpaceTraits::COOKING_HEAT | SpaceTraits::TABLE_SUPPORT;
                        }
                        PropRole::Counter => bits |= SpaceTraits::TABLE_SUPPORT,
                        PropRole::Shelf if room_kind == Some(RoomKind::Rest) => {
                            bits |= SpaceTraits::GARMENT_STORAGE;
                        }
                        _ => {}
                    }
                }
            }
            for dom in interior.domestic_rooms(pos.level) {
                for f in &dom.fixtures {
                    let near = manhattan(f.point, pos.point) <= 2
                        || f.working.iter().any(|&w| manhattan(w, pos.point) <= 1);
                    if !near {
                        continue;
                    }
                    match f.role {
                        DomesticRole::Bed => bits |= SpaceTraits::SUPINE_SUPPORT,
                        DomesticRole::Toilet => {
                            bits |= SpaceTraits::PLUMBING_TOILET | SpaceTraits::SANITARY_HAZARD;
                        }
                        DomesticRole::Shower | DomesticRole::Tub => {
                            bits |= SpaceTraits::PLUMBING_HYGIENE | SpaceTraits::PRIVATE_ENCLOSURE;
                        }
                        DomesticRole::Vanity => bits |= SpaceTraits::PLUMBING_BASIN,
                        DomesticRole::Nightstand => bits |= SpaceTraits::GARMENT_STORAGE,
                        _ => {}
                    }
                }
                if let Some(bedroom) = dom.bedroom.as_ref()
                    && bedroom
                        .storage
                        .iter()
                        .any(|b| manhattan(b.slot.point, pos.point) <= 2 || b.stand == pos.point)
                {
                    bits |= SpaceTraits::GARMENT_STORAGE;
                }
            }
        }
    } else if let WorldSource::Region(region) = world.worldgen() {
        // Check proximity to an overhead bus stop shelter awning while outdoors.
        let near_stop = region.bus_loops().flat_map(|l| l.stops.iter()).find(|s| {
            manhattan(s.boarding, pos.point) <= 3
                || s.shelter
                    .as_ref()
                    .is_some_and(|sh| sh.pad.iter().any(|&c| manhattan(c, pos.point) <= 1))
        });
        if let Some(stop) = near_stop {
            room_label = "exterior_bus_stop".to_owned();
            if stop
                .shelter
                .as_ref()
                .is_some_and(|sh| sh.pad.contains(&pos.point))
            {
                bits |= SpaceTraits::OVERHEAD_SHELTER | SpaceTraits::SEAT_SUPPORT;
            }
        }
    }

    (SpaceTraits(bits), room_label, occupied_by_other)
}

/// Report 32 Contract #7 (`v23a`): grant local `POWERED` and/or `WATER_ACTIVE` traits when an
/// off-grid interior synthesizes a local battery/inverter/hearth fuel bridge or rainwater cistern,
/// preserving frozen `commonsense_v1.json` (`G3 = ebd7013af9c61d36`) bit-identically.
pub const fn apply_offgrid_utility_bridge(
    base: SpaceTraits,
    has_local_power_bridge: bool,
    has_local_water_catchment: bool,
) -> SpaceTraits {
    let mut bits = base.0;
    if has_local_power_bridge {
        bits |= SpaceTraits::POWERED;
    }
    if has_local_water_catchment {
        bits |= SpaceTraits::WATER_ACTIVE;
    }
    SpaceTraits(bits)
}

/// Evaluate a procedural [`worldgen::interior_program::InteriorZone`] directly against the frozen
/// `commonsense_v1.json` rule diagram (including municipal grid-outage off-grid utility bridges).
pub fn eval_synthesized_zone(
    zone: &worldgen::interior_program::InteriorZone,
    action: &str,
    action_class: ActionClass,
    has_local_power_bridge: bool,
    has_local_water_catchment: bool,
    grid_outage: bool,
) -> DecisionTrace {
    let mut base = SpaceTraits(zone.traits);
    if grid_outage {
        base = SpaceTraits(base.0 & !(SpaceTraits::POWERED | SpaceTraits::WATER_ACTIVE));
        base =
            apply_offgrid_utility_bridge(base, has_local_power_bridge, has_local_water_catchment);
    }
    let input = EvalInput {
        action,
        action_class,
        space: base,
        garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
        temp_c_tenths: 180,
        ..EvalInput::default()
    };
    default_diagram().evaluate(&input)
}

impl Sandbox {
    /// Single P0 read-only entry point evaluating an arbitrary snapshot without repair search.
    pub fn evaluate_commonsense_audit(input: &EvalInput<'_>) -> DecisionTrace {
        default_diagram().evaluate(input)
    }

    /// Single Layer 1 assemblage entry gate (Report 12 §8) with bounded depth-2 repair search.
    pub fn request_assemblage(&self, input: &EvalInput<'_>, mode: GateMode) -> GateOutcome {
        let _ = self;
        default_diagram().evaluate_with_repairs(input, mode)
    }

    /// Gate and rank candidate assemblages using fixed-point Q0.16 ego-MLN Boltzmann weights.
    pub fn choose_assemblage(
        &self,
        candidates: &[CandidateInput<'_>],
        mode: GateMode,
        seed_salt: u64,
        temperature_ml: Option<MLogit>,
    ) -> ScoredChoice {
        let d = default_diagram();
        let temp = temperature_ml.unwrap_or(d.default_temperature_ml);
        d.score_candidates(candidates, mode, self.seed() ^ seed_salt, temp)
    }

    /// Coordinate exclusive-slot fixture choices deterministically for co-located actors (`|C| <= 6`).
    pub fn solve_commonsense_clique(
        &self,
        members: &[CliqueMember<'_>],
        mode: GateMode,
        temperature_ml: Option<MLogit>,
    ) -> Vec<CliqueAssignment> {
        let d = default_diagram();
        let temp = temperature_ml.unwrap_or(d.default_temperature_ml);
        let salt = self
            .seed()
            .wrapping_add(u64::from(self.world_clock().minute_of_day));
        d.solve_micro_clique(members, mode, salt, temp)
    }

    /// Compact single-line P2 `DecisionTrace` summary for the player inspect HUD card.
    pub fn player_commonsense_summary(&self, moving: bool, riding: bool) -> (String, bool) {
        let (_, trace) = self.sample_player_commonsense(false, moving, riding);
        (
            default_diagram().format_trace_compact(trace),
            trace.is_valid(),
        )
    }

    /// Compact single-line P2 `DecisionTrace` summary for an active nearby resident by stable ID.
    pub fn resident_commonsense_summary(&self, resident_id: u64) -> Option<(String, bool)> {
        let d = default_diagram();
        self.sample_inhabitants_commonsense()
            .into_iter()
            .find(|(tuple, _)| tuple.sample_ref[1] == resident_id)
            .map(|(_, trace)| (d.format_trace_compact(trace), trace.is_valid()))
    }

    /// Gate autonomous Tier-0 entry into a single-occupancy `PRIVATE_ENCLOSURE` (e.g., bathroom)
    /// through the Phase P2 deterministic micro-clique solver enforcing `H04`.
    pub fn allows_private_enclosure_entry(
        &self,
        resident_id: u64,
        slot_key: u64,
        occupied_by_other: bool,
    ) -> bool {
        let d = default_diagram();
        let enter = EvalInput {
            action: "UseToilet",
            action_class: ActionClass::Hygiene,
            space: SpaceTraits(
                SpaceTraits::ENCLOSED_INDOOR
                    | SpaceTraits::PRIVATE_ENCLOSURE
                    | SpaceTraits::PLUMBING_TOILET,
            ),
            space_occupied_by_other: occupied_by_other,
            temp_c_tenths: 200,
            ..EvalInput::default()
        };
        let wait = EvalInput {
            action: "Idle",
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR),
            temp_c_tenths: 200,
            ..EvalInput::default()
        };
        let cands = [
            CandidateInput {
                id: 1,
                slot_key: Some(slot_key),
                is_current: true,
                input: enter,
            },
            CandidateInput {
                id: 2,
                slot_key: None,
                is_current: false,
                input: wait,
            },
        ];
        let member = [CliqueMember {
            agent_id: resident_id,
            candidates: &cands,
        }];
        let out = d.solve_micro_clique(&member, GateMode::StrictTest, self.seed(), 0);
        out.first().is_some_and(|a| a.choice.chosen_id == Some(1))
    }

    /// Recommend insulated `ColdWeather` outerwear for outdoor commutes below `6.0 °C` (`S03`).
    pub fn recommended_commute_clothing(
        &self,
        point: Point,
        fallback: ClothingState,
    ) -> ClothingState {
        if self.weather_at(point).ambient_temp_c_tenths < 60 {
            ClothingState::ColdWeather
        } else {
            fallback
        }
    }

    /// Build one live scene for a menu. Reuse the hard rules for the space,
    /// weather, media and clothing. The player remains on their own square.
    pub(crate) fn conversation_scene(
        &self,
        partner: StoreyPosition,
        age: u8,
        household: bool,
        friend: bool,
    ) -> EvalInput<'static> {
        let here = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let (space, _, occupied) = derive_space_at(self, here, false, &[partner]);
        let routine = self.agent_routine(AgentId(0));
        let media = routine.map_or(MediaChannel::None, |r| r.media.channel);
        let outfit = routine.map_or(ClothingState::Everyday, |r| r.clothing);
        let diagram = default_diagram();
        let mut carried = media_base_traits(media).0;
        for stack in self.inventory() {
            if stack.quantity > 0 {
                carried |= diagram.item_traits(stack.item).0;
            }
        }
        let weather = self.weather_at(here.point);
        let conditions = self.player_conditions();
        EvalInput {
            action_is_stationary: true,
            space,
            space_occupied_by_other: occupied,
            garment: diagram.garment_traits(outfit),
            object_or_media: ObjectTraits(carried),
            actor_carrying_visible_bag: carried & ObjectTraits::CARRY_BAG != 0,
            actor_has_media: media != MediaChannel::None,
            temp_c_tenths: weather.ambient_temp_c_tenths,
            minute_of_day: self.world_clock().minute_of_day % 1440,
            weather_precipitating: weather.precipitation_state != PrecipitationState::None
                || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm),
            actor_wet: conditions.has(ConditionFlags::WET),
            emergency_active: conditions.any_medical(),
            actor_is_youth: age < 18,
            actor_is_retiree: age >= 65,
            has_household_bond: household,
            has_friend_present: friend,
            venue_open_now: self.active_building_kind() == Some(BuildingKind::Shop),
            ..Default::default()
        }
    }

    /// The receiver eats the offered bread where they stand. Do not
    /// attribute the player's bag or its other contents to the receiver.
    pub(crate) fn offered_meal_scene(
        &self,
        receiver: AgentId,
        partner: StoreyPosition,
        working: bool,
        seated: bool,
        age: u8,
    ) -> EvalInput<'static> {
        let here = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let (space, _, occupied) = derive_space_at(self, partner, false, &[here]);
        let weather = self.weather_at(partner.point);
        let conditions = self.agent_conditions(receiver);
        let outfit = self
            .agent_routine(receiver)
            .map_or(ClothingState::Everyday, |r| r.clothing);
        EvalInput {
            action: "EatMeal",
            action_class: ActionClass::ConsumeMeal,
            action_is_stationary: true,
            space,
            space_occupied_by_other: occupied,
            garment: default_diagram().garment_traits(outfit),
            object_or_media: default_diagram().item_traits(crate::stock::ItemKind::Bread),
            temp_c_tenths: weather.ambient_temp_c_tenths,
            minute_of_day: self.world_clock().minute_of_day % 1440,
            weather_precipitating: weather.precipitation_state != PrecipitationState::None
                || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm),
            actor_wet: conditions.has(ConditionFlags::WET),
            emergency_active: conditions.any_medical(),
            actor_on_shift: working,
            actor_seated: seated,
            actor_is_youth: age < 18,
            actor_is_retiree: age >= 65,
            venue_open_now: self.active_building_kind() == Some(BuildingKind::Shop),
            ..Default::default()
        }
    }

    /// Construct a candidate `EvalInput` for the player (`AgentId(0)`) before committing a step.
    pub fn build_player_eval_input(
        &self,
        action: AtomicKind,
        media: MediaChannel,
        clothing: ClothingState,
        custom_seated: bool,
        moving: bool,
        riding: bool,
    ) -> EvalInput<'static> {
        let diagram = default_diagram();
        let pos = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let others: Vec<StoreyPosition> = self.inhabitants().into_iter().map(|r| r.at).collect();
        let (space, _, occupied_by_other) = derive_space_at(self, pos, riding, &others);
        let bed_rest = self.player_bed_rest().is_some();
        let home_seated = self
            .player_home_activity()
            .is_some_and(|a| a.kind != ActivityKind::Music);
        let seated = bed_rest || home_seated || custom_seated || riding;
        let mut obj_bits = media_base_traits(media).0;
        for stack in self.inventory() {
            if stack.quantity > 0 {
                obj_bits |= diagram.item_traits(stack.item).0;
            }
        }
        if matches!(action, AtomicKind::EatMeal) && (obj_bits & ObjectTraits::HANDHELD_EDIBLE) == 0
        {
            obj_bits |= ObjectTraits::PLATED_MEAL;
        }
        let visible_bag_zone = !riding
            && self
                .active_building_plan()
                .is_none_or(|p| p.kind == BuildingKind::Shop);
        let weather = self.weather_at(pos.point);
        let precipitating = weather.precipitation_state != PrecipitationState::None
            || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm);
        let cond = self.player_conditions();
        EvalInput {
            action: atomic_tag(action),
            action_class: ActionClass::from_atomic(action),
            action_is_stationary: is_stationary_atomic(action),
            object_or_media: ObjectTraits(obj_bits),
            space,
            garment: diagram.garment_traits(clothing),
            temp_c_tenths: weather.ambient_temp_c_tenths,
            minute_of_day: self.world_clock().minute_of_day % 1440,
            weather_precipitating: precipitating,
            space_occupied_by_other: occupied_by_other,
            actor_seated: seated,
            actor_lying: bed_rest,
            actor_moving: moving,
            actor_riding: riding,
            actor_on_shift: matches!(
                action,
                AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut
            ),
            actor_has_media: media != MediaChannel::None,
            actor_carrying_visible_bag: (obj_bits & ObjectTraits::CARRY_BAG) != 0
                && visible_bag_zone,
            actor_wet: cond.has(ConditionFlags::WET),
            emergency_active: cond.any_medical(),
            ..EvalInput::default()
        }
    }

    /// Build a strictly read-only P0 `TraceTuple` + `DecisionTrace` for the player (`AgentId(0)`).
    pub fn sample_player_commonsense(
        &self,
        custom_seated: bool,
        moving: bool,
        riding: bool,
    ) -> (TraceTuple, DecisionTrace) {
        let diagram = default_diagram();
        let pos = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let others: Vec<StoreyPosition> = self.inhabitants().into_iter().map(|r| r.at).collect();
        let (space, room, occupied_by_other) = derive_space_at(self, pos, riding, &others);
        let routine = self.agent_routine(AgentId(0));
        let active_atomic = routine.and_then(|r| r.active_atomic.as_ref().map(|a| a.kind));
        let media = routine.map_or(MediaChannel::None, |r| r.media.channel);
        let clothing = routine.map_or(ClothingState::Everyday, |r| r.clothing);
        let bed_rest = self.player_bed_rest().is_some();
        let home_seated = self
            .player_home_activity()
            .is_some_and(|a| a.kind != worldgen::furnishing::activity::ActivityKind::Music);
        let seated = bed_rest || home_seated || custom_seated || riding;

        let mut obj_bits = media_base_traits(media).0;
        for stack in self.inventory() {
            if stack.quantity > 0 {
                obj_bits |= diagram.item_traits(stack.item).0;
            }
        }
        // If eating an indoor meal without a handheld sandwich explicitly in bag, tag plated meal.
        if matches!(active_atomic, Some(AtomicKind::EatMeal))
            && (obj_bits & ObjectTraits::HANDHELD_EDIBLE) == 0
        {
            obj_bits |= ObjectTraits::PLATED_MEAL;
        }
        let weather = self.weather_at(pos.point);
        let precipitating = weather.precipitation_state != PrecipitationState::None
            || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm);
        let cond = self.player_conditions();
        let needs = self.player_needs();
        let visible_bag_zone = !riding
            && self
                .active_building_plan()
                .is_none_or(|p| p.kind == BuildingKind::Shop);
        let action_str = active_atomic.map_or("Idle", atomic_tag);
        let input = EvalInput {
            action: action_str,
            action_class: active_atomic.map_or(ActionClass::Other, ActionClass::from_atomic),
            action_is_stationary: active_atomic.is_some_and(is_stationary_atomic),
            object_or_media: ObjectTraits(obj_bits),
            space,
            garment: diagram.garment_traits(clothing),
            temp_c_tenths: weather.ambient_temp_c_tenths,
            minute_of_day: self.world_clock().minute_of_day % 1440,
            weather_precipitating: precipitating,
            space_occupied_by_other: occupied_by_other,
            actor_seated: seated,
            actor_lying: bed_rest,
            actor_moving: moving,
            actor_riding: riding,
            actor_on_shift: matches!(
                active_atomic,
                Some(AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut)
            ),
            actor_has_media: media != MediaChannel::None,
            actor_carrying_visible_bag: (obj_bits & ObjectTraits::CARRY_BAG) != 0
                && visible_bag_zone,
            actor_wet: cond.has(ConditionFlags::WET),
            emergency_active: cond.any_medical(),
            ..EvalInput::default()
        };
        let trace = diagram.evaluate_fast(&input);
        let tuple = build_tuple(
            diagram,
            GateMode::AuditOnly,
            "player",
            0,
            self.seed(),
            room,
            media_tag(media),
            garment_key(clothing),
            weather_tag(weather.kind, weather.precipitation_state),
            needs,
            cond,
            &input,
            trace,
        );
        (tuple, trace)
    }

    /// Build strictly read-only P0 `TraceTuple` + `DecisionTrace` rows for all loaded residents.
    pub fn sample_inhabitants_commonsense(&self) -> Vec<(TraceTuple, DecisionTrace)> {
        let diagram = default_diagram();
        let residents: Vec<Resident> = self.inhabitants();
        let mut all_positions: Vec<StoreyPosition> = Vec::with_capacity(residents.len() + 1);
        all_positions.push(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        });
        for r in &residents {
            all_positions.push(r.at);
        }
        let minute = self.world_clock().minute_of_day % 1440;
        let weather = self.weather_at(self.player());
        let precipitating = weather.precipitation_state != PrecipitationState::None
            || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm);
        let wtag = weather_tag(weather.kind, weather.precipitation_state);

        residents
            .into_iter()
            .map(|r| {
                let (space, room, occupied_by_other) =
                    derive_space_at(self, r.at, false, &all_positions);
                let action_str = match r.activity {
                    InhabitantActivity::Walking => "Walking",
                    InhabitantActivity::Working => "Working",
                    InhabitantActivity::Eating => "EatMeal",
                    InhabitantActivity::Resting => "Resting",
                    InhabitantActivity::Waiting => "Idle",
                    InhabitantActivity::Browsing => "Browsing",
                };
                let action_class = match r.activity {
                    InhabitantActivity::Eating => ActionClass::ConsumeMeal,
                    InhabitantActivity::Working => ActionClass::Work,
                    InhabitantActivity::Resting => ActionClass::Rest,
                    InhabitantActivity::Browsing => ActionClass::Leisure,
                    InhabitantActivity::Walking | InhabitantActivity::Waiting => ActionClass::Other,
                };
                let mut obj_bits = r.carrying.map_or(0, |item| diagram.item_traits(item).0);
                let has_media = r.watching.is_some();
                if has_media {
                    obj_bits |= ObjectTraits::NOISE_EMITTING;
                }
                if r.activity == InhabitantActivity::Eating
                    && (obj_bits & ObjectTraits::HANDHELD_EDIBLE) == 0
                {
                    let sit_down_meal = r.home_activity == Some(ActivityKind::Dining)
                        || r.seated_at.is_some()
                        || r.assigned_seat.is_some();
                    if sit_down_meal {
                        obj_bits |= ObjectTraits::PLATED_MEAL;
                    } else {
                        // Autonomous shelf/counter `Job::Meal` rations are grab-and-go snacks.
                        obj_bits |= ObjectTraits::HANDHELD_EDIBLE;
                    }
                }
                let npc_visible_bag = (obj_bits & ObjectTraits::CARRY_BAG) != 0
                    && self
                        .active_building_plan()
                        .is_none_or(|p| p.kind == BuildingKind::Shop);
                let on_shift = r.occupation != "Resident";
                let seated = r.seated_at.is_some()
                    || r.assigned_seat.is_some()
                    || r.resting_at.is_some()
                    || matches!(
                        r.home_activity,
                        Some(a) if a != worldgen::furnishing::activity::ActivityKind::Music
                    );
                let lying = r.patient_bed.is_some() || r.guest_bed.is_some();
                let input = EvalInput {
                    action: action_str,
                    action_class,
                    action_is_stationary: matches!(
                        r.activity,
                        InhabitantActivity::Eating | InhabitantActivity::Resting
                    ),
                    object_or_media: ObjectTraits(obj_bits),
                    space,
                    garment: diagram.garment_traits(ClothingState::Everyday),
                    temp_c_tenths: weather.ambient_temp_c_tenths,
                    minute_of_day: minute,
                    weather_precipitating: precipitating,
                    space_occupied_by_other: occupied_by_other,
                    actor_seated: seated,
                    actor_lying: lying,
                    actor_moving: r.activity == InhabitantActivity::Walking,
                    actor_riding: false,
                    actor_on_shift: on_shift,
                    actor_has_media: has_media,
                    actor_carrying_visible_bag: npc_visible_bag,
                    actor_wet: false,
                    emergency_active: false,
                    ..EvalInput::default()
                };
                let trace = diagram.evaluate_fast(&input);
                let needs = NeedsPacked {
                    hunger: r.hunger,
                    ..NeedsPacked::default()
                };
                let tuple = build_tuple(
                    diagram,
                    GateMode::AuditOnly,
                    "npc",
                    r.id,
                    self.seed(),
                    room,
                    if has_media { "television" } else { "none" },
                    "everyday",
                    wtag,
                    needs,
                    ConditionFlags::NONE,
                    &input,
                    trace,
                );
                (tuple, trace)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_violation(d: &CompiledDiagram, tr: DecisionTrace, id: &str) -> bool {
        (0..usize::from(tr.violated_count).min(4)).any(|i| d.axiom_id(tr.violated_axioms[i]) == id)
    }

    #[test]
    fn embedded_pack_compiles_with_stable_hash_and_all_rules() {
        let d1 = default_diagram();
        let d2 = CompiledDiagram::from_json_str(DEFAULT_PACK_JSON).expect("valid pack");
        assert_eq!(d1.hash_prefix, d2.hash_prefix);
        assert_eq!(d1.hard_axioms.len(), 15);
        assert_eq!(d1.soft_clauses.len(), 11);
        let freezing = EvalInput {
            temp_c_tenths: -50,
            minute_of_day: 720,
            ..EvalInput::default()
        };
        let above_zero = EvalInput {
            temp_c_tenths: 30,
            minute_of_day: 720,
            ..EvalInput::default()
        };
        assert_eq!(
            d1.evaluate(&freezing).soft_energy_ml,
            d1.evaluate(&above_zero).soft_energy_ml - 1800
        );
        assert!(
            d1.garment_traits(ClothingState::Sleepwear)
                .has(GarmentTraits::INDOOR_SOCKS_ONLY)
        );
    }

    #[test]
    fn h01_forbids_paperback_in_exposed_rain_but_allows_shelter_and_headphones() {
        let d = default_diagram();
        let wet_book = EvalInput {
            action: "CommuteTravel",
            action_class: ActionClass::Commute,
            object_or_media: ObjectTraits(ObjectTraits::MOISTURE_SENSITIVE),
            space: SpaceTraits(SpaceTraits::PUBLIC_ZONE),
            weather_precipitating: true,
            actor_has_media: true,
            ..EvalInput::default()
        };
        assert!(has_violation(
            d,
            d.evaluate(&wet_book),
            "H01_moisture_sensitive_exposed"
        ));

        let sheltered = EvalInput {
            space: SpaceTraits(SpaceTraits::PUBLIC_ZONE | SpaceTraits::OVERHEAD_SHELTER),
            ..wet_book
        };
        assert!(d.evaluate(&sheltered).is_valid());

        let headphones = EvalInput {
            object_or_media: ObjectTraits(ObjectTraits::WEATHERPROOF_AUDIO),
            ..wet_book
        };
        assert!(d.evaluate(&headphones).is_valid());
    }

    #[test]
    fn h02_plated_meal_needs_seat_and_table_while_handheld_sandwich_passes() {
        let d = default_diagram();
        let standing_plate = EvalInput {
            action: "EatMeal",
            action_class: ActionClass::ConsumeMeal,
            object_or_media: ObjectTraits(ObjectTraits::PLATED_MEAL),
            ..EvalInput::default()
        };
        assert!(has_violation(
            d,
            d.evaluate(&standing_plate),
            "H02_plated_meal_requires_seat_and_table"
        ));

        let seated_table = EvalInput {
            actor_seated: true,
            space: SpaceTraits(SpaceTraits::TABLE_SUPPORT | SpaceTraits::SEAT_SUPPORT),
            ..standing_plate
        };
        assert!(d.evaluate(&seated_table).is_valid());

        let bench_sandwich = EvalInput {
            object_or_media: ObjectTraits(ObjectTraits::HANDHELD_EDIBLE),
            temp_c_tenths: 180,
            ..standing_plate
        };
        let tr = d.evaluate(&bench_sandwich);
        assert!(tr.is_valid());
        assert_eq!(tr.soft_energy_ml, 800);
    }

    #[test]
    fn h03_h06_h08_h10_catch_wardrobe_shower_bed_and_bag_violations() {
        let d = default_diagram();
        let wardrobe_less = EvalInput {
            action: "ChangeClothes",
            action_class: ActionClass::ChangeClothing,
            ..EvalInput::default()
        };
        assert!(has_violation(
            d,
            d.evaluate(&wardrobe_less),
            "H03_change_clothes_requires_storage"
        ));

        let dry_shower = EvalInput {
            action: "TakeShower",
            space: SpaceTraits(SpaceTraits::PLUMBING_HYGIENE),
            ..EvalInput::default()
        };
        assert!(has_violation(
            d,
            d.evaluate(&dry_shower),
            "H06_shower_requires_fixture_and_water"
        ));

        let bag_sleep = EvalInput {
            action: "Sleep",
            actor_lying: true,
            object_or_media: ObjectTraits(ObjectTraits::CARRY_BAG),
            actor_carrying_visible_bag: true,
            garment: d.garment_traits(ClothingState::Sleepwear),
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::SUPINE_SUPPORT),
            minute_of_day: 23 * 60 + 30,
            ..EvalInput::default()
        };
        let tr = d.evaluate(&bag_sleep);
        assert!(has_violation(
            d,
            tr,
            "H10_no_carry_bag_while_sleeping_or_washing"
        ));
        assert!(!has_violation(d, tr, "H08_sleep_requires_supine_support"));
        assert_eq!(tr.soft_energy_ml, 5500);

        let stowed_linen_sleep = EvalInput {
            actor_carrying_visible_bag: false,
            ..bag_sleep
        };
        assert!(d.evaluate(&stowed_linen_sleep).is_valid());
    }

    #[test]
    fn emergency_relaxes_social_strict_without_relaxing_physical() {
        let d = default_diagram();
        let input = EvalInput {
            action: "EatMeal",
            action_class: ActionClass::ConsumeMeal,
            object_or_media: ObjectTraits(ObjectTraits::PLATED_MEAL),
            space: SpaceTraits(SpaceTraits::SANITARY_HAZARD | SpaceTraits::PRIVATE_ENCLOSURE),
            space_occupied_by_other: true,
            emergency_active: false,
            ..EvalInput::default()
        };
        let normal = d.evaluate(&input);
        assert!(has_violation(
            d,
            normal,
            "H02_plated_meal_requires_seat_and_table"
        ));
        assert!(has_violation(d, normal, "H04_private_fixture_exclusion"));
        assert!(has_violation(d, normal, "H05_no_cook_or_meal_in_bathroom"));

        let emerg = d.evaluate(&EvalInput {
            emergency_active: true,
            ..input
        });
        assert!(has_violation(
            d,
            emerg,
            "H02_plated_meal_requires_seat_and_table"
        ));
        assert!(!has_violation(d, emerg, "H04_private_fixture_exclusion"));
        assert!(!has_violation(d, emerg, "H05_no_cook_or_meal_in_bathroom"));
    }

    #[test]
    fn reject_unknown_trait_flag_in_pack_json() {
        let bad = r#"{"schema_version":1,"pack_id":"bad","default_temperature_ml":400,"commitment_bonus_ml":500,"gbdt_clamp_ml":1000,"items":{"apple":["NO_SUCH_FLAG"]}}"#;
        assert!(CompiledDiagram::from_json_str(bad).is_err());
    }

    #[test]
    fn soft_clauses_penalize_cold_outdoor_sleepwear_and_rank_top_hits() {
        let d = default_diagram();
        let input = EvalInput {
            action: "Idle",
            garment: d.garment_traits(ClothingState::Sleepwear),
            temp_c_tenths: 20,
            actor_wet: true,
            ..EvalInput::default()
        };
        let tr = d.evaluate(&input);
        assert!(tr.is_valid());
        assert_eq!(tr.soft_energy_ml, -5200 - 2900 - 1100);
        assert_eq!(tr.top_clauses[0].delta_ml, -5200);
        assert_eq!(tr.top_clauses[1].delta_ml, -2900);
        assert_eq!(tr.top_clauses[2].delta_ml, -1100);
    }

    #[test]
    fn structural_sig_is_invariant_to_seed_and_actor_id() {
        let d = default_diagram();
        let input = EvalInput {
            action: "Sleep",
            actor_lying: true,
            garment: d.garment_traits(ClothingState::Sleepwear),
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::SUPINE_SUPPORT),
            minute_of_day: 23 * 60 + 15,
            ..EvalInput::default()
        };
        let tr = d.evaluate(&input);
        let t1 = build_tuple(
            d,
            GateMode::AuditOnly,
            "player",
            0,
            42,
            "indoor_rest".into(),
            "none",
            "sleepwear",
            "clear",
            NeedsPacked::default(),
            ConditionFlags::NONE,
            &input,
            tr,
        );
        let t2 = build_tuple(
            d,
            GateMode::AuditOnly,
            "player",
            999,
            573114,
            "indoor_rest".into(),
            "none",
            "sleepwear",
            "clear",
            NeedsPacked::default(),
            ConditionFlags::NONE,
            &input,
            tr,
        );
        assert_eq!(t1.sig, t2.sig);
        assert_ne!(t1.sample_ref, t2.sample_ref);
    }

    #[test]
    fn h15_forbids_athletic_workout_in_restaurant_but_allows_gym_and_home() {
        let d = default_diagram();
        let gym_in_diner = EvalInput {
            action: "LeisureActivity",
            action_class: ActionClass::Leisure,
            garment: d.garment_traits(ClothingState::Athletic),
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::FORMAL_VENUE),
            ..EvalInput::default()
        };
        assert!(has_violation(
            d,
            d.evaluate(&gym_in_diner),
            "H15_athletic_workout_requires_athletic_venue"
        ));

        let in_gym = EvalInput {
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::ATHLETIC_VENUE),
            ..gym_in_diner
        };
        assert!(d.evaluate(&in_gym).is_valid());

        let at_home = EvalInput {
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::HOME_DWELLING),
            ..gym_in_diner
        };
        assert!(d.evaluate(&at_home).is_valid());
    }

    #[test]
    fn repair_resolver_chains_two_hops_for_wet_standing_meal() {
        let d = default_diagram();
        let input = EvalInput {
            action: "EatMeal",
            action_class: ActionClass::ConsumeMeal,
            object_or_media: ObjectTraits(
                ObjectTraits::PLATED_MEAL | ObjectTraits::MOISTURE_SENSITIVE,
            ),
            space: SpaceTraits(SpaceTraits::PUBLIC_ZONE),
            weather_precipitating: true,
            actor_has_media: true,
            temp_c_tenths: 180,
            ..EvalInput::default()
        };
        let out = d.evaluate_with_repairs(&input, GateMode::AuditAndRepair);
        assert!(out.allowed);
        assert!(!out.deadlock);
        assert_eq!(out.depth_used, 2);
        assert!(out.trace.is_valid());
        assert_eq!(out.repairs.len(), 2);
    }

    #[test]
    fn repair_resolver_flags_deadlock_beyond_depth_cap() {
        let d = default_diagram();
        let triple = EvalInput {
            action: "EatMeal",
            action_class: ActionClass::ConsumeMeal,
            action_is_stationary: true,
            actor_moving: true,
            object_or_media: ObjectTraits(
                ObjectTraits::PLATED_MEAL | ObjectTraits::MOISTURE_SENSITIVE,
            ),
            space: SpaceTraits(
                SpaceTraits::PUBLIC_ZONE
                    | SpaceTraits::SANITARY_HAZARD
                    | SpaceTraits::RESTRICTED_STAFF,
            ),
            weather_precipitating: true,
            actor_has_media: true,
            ..EvalInput::default()
        };
        let out = d.evaluate_with_repairs(&triple, GateMode::Enforce);
        assert!(!out.allowed);
        assert!(out.deadlock);
        assert!(out.depth_used <= MAX_REPAIR_DEPTH);
    }

    #[test]
    fn repair_resolver_cycle_guard_stops_mutually_unrepairable_axiom() {
        let raw = r#"{
          "schema_version": 1,
          "pack_id": "cycle-test",
          "default_temperature_ml": 400,
          "commitment_bonus_ml": 500,
          "gbdt_clamp_ml": 1000,
          "hard_axioms": [{
            "id": "H_dead",
            "tier": "Physical",
            "forbid": { "action_is": "Sleep" },
            "repairs": ["log_gap_and_skip:impossible"]
          }]
        }"#;
        let d = CompiledDiagram::from_json_str(raw).expect("valid cycle pack");
        let input = EvalInput {
            action: "Sleep",
            ..EvalInput::default()
        };
        let out = d.evaluate_with_repairs(&input, GateMode::AuditAndRepair);
        assert!(!out.allowed);
        assert!(out.deadlock);
        assert_eq!(out.depth_used, 0);
    }

    #[test]
    fn gate_modes_distinguish_audit_repair_enforce_and_strict_test() {
        let d = default_diagram();
        let gym_in_diner = EvalInput {
            action: "LeisureActivity",
            action_class: ActionClass::Leisure,
            garment: d.garment_traits(ClothingState::Athletic),
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::FORMAL_VENUE),
            ..EvalInput::default()
        };
        let audit = d.evaluate_with_repairs(&gym_in_diner, GateMode::AuditOnly);
        assert!(audit.allowed);
        assert!(audit.repairs.is_empty());
        assert_eq!(audit.hint.as_deref(), Some("relocate_to_matching_venue"));

        let repaired = d.evaluate_with_repairs(&gym_in_diner, GateMode::AuditAndRepair);
        assert!(repaired.allowed);
        assert_eq!(
            repaired.repairs,
            vec![RepairAction::RelocateToMatchingVenue]
        );

        let enforced = d.evaluate_with_repairs(&gym_in_diner, GateMode::Enforce);
        assert!(enforced.allowed);

        let strict = d.evaluate_with_repairs(&gym_in_diner, GateMode::StrictTest);
        assert!(!strict.allowed);
    }

    #[test]
    fn all_embedded_pack_repairs_parse_to_known_variants() {
        let d = default_diagram();
        for ax in &d.hard_axioms {
            for raw in &ax.repairs {
                let parsed = parse_repair(raw);
                assert!(
                    !matches!(parsed, RepairAction::Unknown(_)),
                    "axiom {} has unparsed repair directive '{raw}'",
                    ax.id
                );
            }
        }
    }

    #[test]
    fn item_lut_matches_legacy_serde_lookup_for_every_variant() {
        let d = default_diagram();
        for (idx, &item) in ALL_ITEMS.iter().enumerate() {
            assert_eq!(item_index(item), idx);
            assert_eq!(d.item_traits(item), d.item_traits_legacy(item), "{item:?}");
        }
    }

    #[test]
    fn evaluate_fast_is_bit_exact_with_postfix_vm_across_256_snapshots() {
        let d = default_diagram();
        let garments = [
            ClothingState::Sleepwear,
            ClothingState::Everyday,
            ClothingState::WorkUniform,
            ClothingState::Athletic,
            ClothingState::Formal,
            ClothingState::ColdWeather,
        ];
        let actions = [
            ("EatMeal", ActionClass::ConsumeMeal, true),
            ("PrepareBreakfast", ActionClass::CookMeal, true),
            ("ChangeClothes", ActionClass::ChangeClothing, true),
            ("TakeShower", ActionClass::Hygiene, true),
            ("UseToilet", ActionClass::Hygiene, true),
            ("Sleep", ActionClass::Rest, true),
            ("CommuteTravel", ActionClass::Commute, false),
            ("LeisureActivity", ActionClass::Leisure, false),
            ("Idle", ActionClass::Other, false),
        ];
        for i in 0..256usize {
            let mut x = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            x ^= x >> 29;
            let (action, action_class, action_is_stationary) = actions[i % actions.len()];
            let input = EvalInput {
                action,
                action_class,
                action_is_stationary,
                object_or_media: ObjectTraits(x & 0xFFFF),
                space: SpaceTraits((x >> 16) & 0x00FF_FFFF),
                garment: d.garment_traits(garments[i % garments.len()]),
                temp_c_tenths: ((i as i16 * 13) % 340) - 60,
                minute_of_day: ((i * 23) % 1440) as u16,
                weather_precipitating: (x >> 40) & 1 != 0,
                space_occupied_by_other: (x >> 41) & 1 != 0,
                actor_seated: (x >> 42) & 1 != 0,
                actor_lying: (x >> 43) & 1 != 0,
                actor_moving: (x >> 44) & 1 != 0,
                actor_riding: (x >> 45) & 1 != 0,
                actor_on_shift: (x >> 46) & 1 != 0,
                actor_has_media: (x >> 47) & 1 != 0,
                actor_carrying_visible_bag: (x >> 48) & 1 != 0,
                actor_wet: (x >> 49) & 1 != 0,
                emergency_active: (x >> 50) & 3 == 0,
                ..EvalInput::default()
            };
            assert_eq!(d.evaluate(&input), d.evaluate_fast(&input), "case {i}");
        }
    }

    #[test]
    fn exp_neg_lut_is_monotone_and_bounded() {
        assert_eq!(EXP_NEG_LUT[0], 65535);
        assert!(EXP_NEG_LUT[EXP_LUT_LEN - 1] > 0);
        for w in EXP_NEG_LUT.windows(2) {
            assert!(w[0] >= w[1]);
        }
        assert_eq!(exp_neg_q16(0, 450), 65535);
        assert_eq!(exp_neg_q16(10_000, 450), 0);
        assert_eq!(exp_neg_q16(200, 0), 0);
    }

    #[test]
    fn score_candidates_prefers_higher_energy_and_respects_commitment_bonus() {
        let d = default_diagram();
        let cold_coat = EvalInput {
            action: "CommuteTravel",
            action_class: ActionClass::Commute,
            garment: d.garment_traits(ClothingState::ColdWeather),
            temp_c_tenths: 10,
            ..EvalInput::default()
        };
        let cold_uniform = EvalInput {
            garment: d.garment_traits(ClothingState::WorkUniform),
            ..cold_coat
        };
        let cands = [
            CandidateInput {
                id: 1,
                slot_key: None,
                is_current: false,
                input: cold_uniform,
            },
            CandidateInput {
                id: 2,
                slot_key: None,
                is_current: false,
                input: cold_coat,
            },
        ];
        let greedy = d.score_candidates(&cands, GateMode::Enforce, 42, 0);
        assert!(!greedy.deadlock);
        assert_eq!(greedy.chosen_id, Some(2));
        assert_eq!(greedy.chosen_energy_ml, 0);
        assert_eq!(greedy.runner_up_energy_ml, Some(-2900));

        let equal_a = CandidateInput {
            id: 10,
            slot_key: None,
            is_current: true,
            input: cold_coat,
        };
        let equal_b = CandidateInput {
            id: 20,
            slot_key: None,
            is_current: false,
            input: cold_coat,
        };
        let sticky = d.score_candidates(&[equal_b, equal_a], GateMode::Enforce, 7, 0);
        assert_eq!(sticky.chosen_id, Some(10));
        assert_eq!(sticky.chosen_energy_ml, d.commitment_bonus_ml);
    }

    #[test]
    fn score_candidates_seeded_boltzmann_is_reproducible_and_handles_empty_deadlock() {
        let d = default_diagram();
        let base = EvalInput {
            action: "Idle",
            temp_c_tenths: 180,
            ..EvalInput::default()
        };
        let cands = [
            CandidateInput {
                id: 1,
                slot_key: None,
                is_current: false,
                input: base,
            },
            CandidateInput {
                id: 2,
                slot_key: None,
                is_current: false,
                input: base,
            },
            CandidateInput {
                id: 3,
                slot_key: None,
                is_current: false,
                input: base,
            },
        ];
        let a = d.score_candidates(&cands, GateMode::Enforce, 98765, 450);
        let b = d.score_candidates(&cands, GateMode::Enforce, 98765, 450);
        assert_eq!(a, b);

        let empty = d.score_candidates(&[], GateMode::Enforce, 1, 0);
        assert!(empty.deadlock);
        assert_eq!(empty.chosen_id, None);
    }

    #[test]
    fn micro_clique_avoids_double_booking_private_bath_and_is_permutation_invariant() {
        let d = default_diagram();
        let bath = EvalInput {
            action: "UseToilet",
            action_class: ActionClass::Hygiene,
            space: SpaceTraits(
                SpaceTraits::ENCLOSED_INDOOR
                    | SpaceTraits::PRIVATE_ENCLOSURE
                    | SpaceTraits::PLUMBING_TOILET,
            ),
            temp_c_tenths: 200,
            ..EvalInput::default()
        };
        let wait_hall = EvalInput {
            action: "Idle",
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR),
            temp_c_tenths: 200,
            ..EvalInput::default()
        };
        let shared_cands = [
            CandidateInput {
                id: 100,
                slot_key: Some(777),
                is_current: true,
                input: bath,
            },
            CandidateInput {
                id: 200,
                slot_key: None,
                is_current: false,
                input: wait_hall,
            },
        ];
        let forward: Vec<_> = [1u64, 2, 3, 4, 5, 6]
            .into_iter()
            .map(|id| CliqueMember {
                agent_id: id,
                candidates: &shared_cands,
            })
            .collect();
        let shuffled: Vec<_> = [5u64, 2, 6, 1, 4, 3]
            .into_iter()
            .map(|id| CliqueMember {
                agent_id: id,
                candidates: &shared_cands,
            })
            .collect();

        let r_fwd = d.solve_micro_clique(&forward, GateMode::StrictTest, 55, 0);
        let r_shf = d.solve_micro_clique(&shuffled, GateMode::StrictTest, 55, 0);
        assert_eq!(r_fwd, r_shf);
        assert_eq!(r_fwd[0].agent_id, 1);
        assert_eq!(r_fwd[0].choice.chosen_id, Some(100));
        assert_eq!(r_fwd[0].claimed_slot, Some(777));
        for other in &r_fwd[1..] {
            assert_eq!(other.choice.chosen_id, Some(200));
            assert_eq!(other.claimed_slot, None);
        }
    }

    #[test]
    fn format_trace_compact_emits_status_and_top_clause() {
        let d = default_diagram();
        let input = EvalInput {
            action: "Idle",
            garment: d.garment_traits(ClothingState::WorkUniform),
            temp_c_tenths: 20,
            ..EvalInput::default()
        };
        let txt = d.format_trace_compact(d.evaluate_fast(&input));
        assert!(txt.starts_with("CS: OK | -2900 S03_"), "{txt}");
    }

    #[test]
    fn private_enclosure_gate_allows_empty_bath_and_blocks_occupied_via_h04() {
        let world = Sandbox::new(42);
        assert!(world.allows_private_enclosure_entry(101, 55, false));
        assert!(!world.allows_private_enclosure_entry(101, 55, true));
    }

    #[test]
    fn worldgen_space_trait_bits_match_sandbox_commonsense_40_bits() {
        use worldgen::interior_program::space_traits as wg;
        let pairs = [
            (SpaceTraits::OVERHEAD_SHELTER, wg::OVERHEAD_SHELTER),
            (SpaceTraits::ENCLOSED_INDOOR, wg::ENCLOSED_INDOOR),
            (SpaceTraits::SEAT_SUPPORT, wg::SEAT_SUPPORT),
            (SpaceTraits::TABLE_SUPPORT, wg::TABLE_SUPPORT),
            (SpaceTraits::SUPINE_SUPPORT, wg::SUPINE_SUPPORT),
            (SpaceTraits::PRIVATE_ENCLOSURE, wg::PRIVATE_ENCLOSURE),
            (SpaceTraits::EXCLUSIVE_SLOT, wg::EXCLUSIVE_SLOT),
            (SpaceTraits::GARMENT_STORAGE, wg::GARMENT_STORAGE),
            (SpaceTraits::PLUMBING_HYGIENE, wg::PLUMBING_HYGIENE),
            (SpaceTraits::PLUMBING_BASIN, wg::PLUMBING_BASIN),
            (SpaceTraits::PLUMBING_TOILET, wg::PLUMBING_TOILET),
            (SpaceTraits::COOKING_HEAT, wg::COOKING_HEAT),
            (SpaceTraits::COLD_STORAGE, wg::COLD_STORAGE),
            (SpaceTraits::HOME_DWELLING, wg::HOME_DWELLING),
            (SpaceTraits::WORKPLACE_ZONE, wg::WORKPLACE_ZONE),
            (SpaceTraits::PUBLIC_ZONE, wg::PUBLIC_ZONE),
            (SpaceTraits::RESTRICTED_STAFF, wg::RESTRICTED_STAFF),
            (SpaceTraits::QUIET_NORM, wg::QUIET_NORM),
            (SpaceTraits::VEHICLE_CABIN, wg::VEHICLE_CABIN),
            (SpaceTraits::POWERED, wg::POWERED),
            (SpaceTraits::WATER_ACTIVE, wg::WATER_ACTIVE),
            (SpaceTraits::FORMAL_VENUE, wg::FORMAL_VENUE),
            (SpaceTraits::ATHLETIC_VENUE, wg::ATHLETIC_VENUE),
            (SpaceTraits::SANITARY_HAZARD, wg::SANITARY_HAZARD),
            (SpaceTraits::THIRD_PLACE, wg::THIRD_PLACE),
            (SpaceTraits::CIVIC_COMMONS, wg::CIVIC_COMMONS),
            (SpaceTraits::TRANSIT_WAIT, wg::TRANSIT_WAIT),
            (SpaceTraits::SCHOOL_ZONE, wg::SCHOOL_ZONE),
            (SpaceTraits::CO_DINING, wg::CO_DINING),
            (SpaceTraits::QUIET_RESIDENTIAL, wg::QUIET_RESIDENTIAL),
            (SpaceTraits::LIVE_MUSIC, wg::LIVE_MUSIC),
            (SpaceTraits::STAGE_VIEW, wg::STAGE_VIEW),
            (SpaceTraits::DANCE_FLOOR, wg::DANCE_FLOOR),
            (SpaceTraits::DRIVE_THRU, wg::DRIVE_THRU),
            (SpaceTraits::MOBILE_VENDOR, wg::MOBILE_VENDOR),
            (SpaceTraits::OUTDOOR_PATIO, wg::OUTDOOR_PATIO),
            (SpaceTraits::POOL_SPA, wg::POOL_SPA),
            (SpaceTraits::VALET_ARRIVAL, wg::VALET_ARRIVAL),
            (SpaceTraits::LATE_NIGHT, wg::LATE_NIGHT),
            (SpaceTraits::DRESS_SMART, wg::DRESS_SMART),
        ];
        assert_eq!(pairs.len(), 40);
        for (idx, (sb, wg_bit)) in pairs.into_iter().enumerate() {
            assert_eq!(sb, wg_bit, "SpaceTraits bit {idx} diverged between crates");
        }
    }

    #[test]
    fn offgrid_bridge_satisfies_frozen_h06_h07_without_mutating_pack() {
        let alpine = worldgen::interior_program::preset_alpine_bakers_refuge();
        let hearth = alpine
            .zones
            .iter()
            .find(|z| z.role == worldgen::interior_program::InteriorZoneRole::HearthCore)
            .expect("alpine baker has central masonry hearth");
        let bath = alpine
            .zones
            .iter()
            .find(|z| z.role == worldgen::interior_program::InteriorZoneRole::BathWc)
            .expect("alpine baker has bath");

        // During municipal outage WITHOUT off-grid bridge, frozen H07 and H06 MUST fire!
        let cook_no_bridge = eval_synthesized_zone(
            hearth,
            "PrepareBreakfast",
            ActionClass::CookMeal,
            false,
            false,
            true,
        );
        assert!(
            !cook_no_bridge.is_valid(),
            "H07 should fail without power bridge"
        );

        let shower_no_bridge =
            eval_synthesized_zone(bath, "TakeShower", ActionClass::Hygiene, false, false, true);
        assert!(
            !shower_no_bridge.is_valid(),
            "H06 should fail without water catchment"
        );

        // WITH local off-grid bridge, both H07 & H06 pass cleanly against untouched frozen pack!
        let cook_bridged = eval_synthesized_zone(
            hearth,
            "PrepareBreakfast",
            ActionClass::CookMeal,
            alpine.has_local_power_bridge,
            alpine.has_local_water_catchment,
            true,
        );
        assert!(
            cook_bridged.is_valid(),
            "H07 should pass with off-grid bridge"
        );

        let shower_bridged = eval_synthesized_zone(
            bath,
            "TakeShower",
            ActionClass::Hygiene,
            alpine.has_local_power_bridge,
            alpine.has_local_water_catchment,
            true,
        );
        assert!(
            shower_bridged.is_valid(),
            "H06 should pass with rainwater catchment"
        );
    }

    #[test]
    fn castle_hotel_14_stage_holiday_vacation_journey_satisfies_commonsense_and_v9c() {
        let overlay = include_str!("../../../../assets/rules/overlays/modular_variants_v9c.json");
        let diagram = CompiledDiagram::from_json_with_overlays(DEFAULT_PACK_JSON, &[overlay])
            .expect("compile frozen pack + v9c hospitality overlay");
        let stages = worldgen::citadel::castle_hotel_holiday_stages();
        assert_eq!(stages.len(), 14);

        let mut total_spend_usd = 0u32;
        for st in &stages {
            total_spend_usd += u32::from(st.expense_usd);
            let (action_class, garment, seated, lying, riding) = match st.stage_num {
                1 => (
                    ActionClass::ChangeClothing,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::INSULATED),
                    false,
                    false,
                    false,
                ),
                2 | 14 => (
                    ActionClass::Commute,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::INSULATED),
                    true,
                    false,
                    true,
                ),
                3 => (
                    ActionClass::Hygiene,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::INSULATED),
                    true,
                    false,
                    false,
                ),
                4 => (
                    ActionClass::Other,
                    GarmentTraits(
                        GarmentTraits::OUTDOOR_ACCEPTABLE
                            | GarmentTraits::INSULATED
                            | GarmentTraits::FORMAL_GRADE,
                    ),
                    false,
                    false,
                    false,
                ),
                5 => (
                    ActionClass::Other,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
                    false,
                    false,
                    false,
                ),
                6 | 9 => (
                    ActionClass::ChangeClothing,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::FORMAL_GRADE),
                    false,
                    false,
                    false,
                ),
                7 | 13 => (
                    ActionClass::ConsumeMeal,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
                    true,
                    false,
                    false,
                ),
                8 => (
                    ActionClass::Hygiene,
                    GarmentTraits(GarmentTraits::DISROBED_WASHING),
                    false,
                    false,
                    false,
                ),
                10 => (
                    ActionClass::ConsumeMeal,
                    GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::FORMAL_GRADE),
                    true,
                    false,
                    false,
                ),
                11 => (
                    ActionClass::Leisure,
                    GarmentTraits(
                        GarmentTraits::OUTDOOR_ACCEPTABLE
                            | GarmentTraits::INSULATED
                            | GarmentTraits::FORMAL_GRADE,
                    ),
                    true,
                    false,
                    false,
                ),
                12 => (
                    ActionClass::Rest,
                    GarmentTraits(GarmentTraits::SLEEPWEAR),
                    false,
                    true,
                    false,
                ),
                _ => unreachable!(),
            };
            let input = EvalInput {
                action: st.action,
                action_class,
                space: SpaceTraits(st.space_traits),
                object_or_media: ObjectTraits(st.object_traits),
                garment,
                temp_c_tenths: st.temp_c_tenths,
                minute_of_day: st.minute_of_day,
                actor_seated: seated,
                actor_lying: lying,
                actor_riding: riding,
                venue_open_now: true,
                ..EvalInput::default()
            };
            let trace = diagram.evaluate(&input);
            assert!(
                trace.is_valid(),
                "Castle hotel stage {} ({}) failed hard axioms: {}",
                st.stage_num,
                st.title,
                diagram.format_trace_compact(trace)
            );
        }
        assert_eq!(total_spend_usd, 610);

        // Counterfactual 1: Dining at Stage 10 banquet in formal attire beats sleepwear/casual via DRESS_SMART (+950 vs -2400)!
        let st10 = stages[9];
        let formal_banquet = diagram.evaluate(&EvalInput {
            action: st10.action,
            action_class: ActionClass::ConsumeMeal,
            space: SpaceTraits(st10.space_traits),
            object_or_media: ObjectTraits(st10.object_traits),
            garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::FORMAL_GRADE),
            temp_c_tenths: st10.temp_c_tenths,
            minute_of_day: st10.minute_of_day,
            actor_seated: true,
            venue_open_now: true,
            ..EvalInput::default()
        });
        let sleepwear_banquet = diagram.evaluate(&EvalInput {
            action: st10.action,
            action_class: ActionClass::ConsumeMeal,
            space: SpaceTraits(st10.space_traits),
            object_or_media: ObjectTraits(st10.object_traits),
            garment: GarmentTraits(GarmentTraits::SLEEPWEAR),
            temp_c_tenths: st10.temp_c_tenths,
            minute_of_day: st10.minute_of_day,
            actor_seated: true,
            venue_open_now: true,
            ..EvalInput::default()
        });
        assert!(
            formal_banquet.soft_energy_ml > sleepwear_banquet.soft_energy_ml,
            "DRESS_SMART should reward formal attire ({}) over sleepwear ({})",
            formal_banquet.soft_energy_ml,
            sleepwear_banquet.soft_energy_ml
        );

        // Counterfactual 2: Stepping onto -9 C castle rampart with insulated coat beats uninsulated (-1600 penalty)!
        let st11 = stages[10];
        let coated_rampart = diagram.evaluate(&EvalInput {
            action: st11.action,
            action_class: ActionClass::Leisure,
            space: SpaceTraits(st11.space_traits),
            garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::INSULATED),
            temp_c_tenths: st11.temp_c_tenths,
            minute_of_day: st11.minute_of_day,
            actor_seated: true,
            venue_open_now: true,
            ..EvalInput::default()
        });
        let uninsulated_rampart = diagram.evaluate(&EvalInput {
            action: st11.action,
            action_class: ActionClass::Leisure,
            space: SpaceTraits(st11.space_traits),
            garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
            temp_c_tenths: st11.temp_c_tenths,
            minute_of_day: st11.minute_of_day,
            actor_seated: true,
            venue_open_now: true,
            ..EvalInput::default()
        });
        assert!(
            coated_rampart.soft_energy_ml > uninsulated_rampart.soft_energy_ml,
            "Cold rampart should reward insulated coat ({}) over uninsulated ({})",
            coated_rampart.soft_energy_ml,
            uninsulated_rampart.soft_energy_ml
        );

        // Counterfactual 3: Guest sneaking into Castle Hotel RESTRICTED_STAFF kitchen/back-office triggers H13!
        let staff_trespass = diagram.evaluate(&EvalInput {
            action: "LeisureActivity",
            action_class: ActionClass::Leisure,
            space: SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::RESTRICTED_STAFF),
            garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
            temp_c_tenths: 210,
            actor_on_shift: false,
            ..EvalInput::default()
        });
        assert!(
            !staff_trespass.is_valid(),
            "Holiday guest acting inside Castle Hotel RESTRICTED_STAFF back-office must trigger H13"
        );

        // Counterfactual 4: Carrying souvenir bag into Undercroft Spa shower triggers H10!
        let bag_in_spa_shower = diagram.evaluate(&EvalInput {
            action: "TakeShower",
            action_class: ActionClass::Hygiene,
            space: SpaceTraits(stages[7].space_traits),
            object_or_media: ObjectTraits(ObjectTraits::CARRY_BAG),
            garment: GarmentTraits(GarmentTraits::DISROBED_WASHING),
            actor_carrying_visible_bag: true,
            temp_c_tenths: 280,
            ..EvalInput::default()
        });
        assert!(
            !bag_in_spa_shower.is_valid(),
            "Carrying luggage/souvenir bag into thermal spa shower must trigger H10"
        );
    }
}
