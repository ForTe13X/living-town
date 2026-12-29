//! Multi-person `Household`s (`1-5` members scaled by bedroom count: `Solo | Couple | Family | Roommates`,
//! `Youth | Adult | Retiree` age brackets), shared family dining, and coworker social coordination.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, AgentKinematic, AgentStore, AgentWarm, FLAG_ALIVE, FLAG_HOUSEHOLD};
use crate::economy::labor_market::LaborSector;
use crate::economy::production::FacilityRole;
use crate::economy::spoilage::SpoilageLedger;
use crate::economy::waste::WasteLedger;
use crate::names::name_with_family_override;
use crate::relations::{RoleBond, SocialLedger};
use crate::stock::ItemKind;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    storeys::{FloorCellKind, StoreyPosition, plan_building},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HouseholdKind {
    Solo,
    Couple,
    Family,
    Roommates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgeBracket {
    Youth,
    Adult,
    Retiree,
}

impl AgeBracket {
    pub const fn from_age(age_years: u8) -> Self {
        if age_years < 18 {
            Self::Youth
        } else if age_years < 65 {
            Self::Adult
        } else {
            Self::Retiree
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HouseholdMember {
    pub agent: AgentId,
    pub stable_id: u64,
    pub age_years: u8,
    pub bracket: AgeBracket,
    pub is_head: bool,
    pub workplace: Option<Point>,
    #[serde(default)]
    pub occupation_role: Option<FacilityRole>,
    #[serde(default)]
    pub work_sector: Option<LaborSector>,
    #[serde(default)]
    pub wage_cents_per_hour: i64,
}

impl HouseholdMember {
    /// Human-readable occupation label respecting demographic brackets (`Youth -> Student`,
    /// `Retiree -> Retiree`, `Adult -> role title / Worker / Unemployed`).
    pub const fn occupation_label(&self) -> &'static str {
        match self.bracket {
            AgeBracket::Youth => "Student",
            AgeBracket::Retiree => "Retiree",
            AgeBracket::Adult => match self.occupation_role {
                Some(role) => role.occupation_label(),
                None => {
                    if self.workplace.is_some() {
                        "Worker"
                    } else {
                        "Unemployed"
                    }
                }
            },
        }
    }

    /// Human-readable macroeconomic labor sector label for HUD/inspector display.
    pub const fn sector_label(&self) -> &'static str {
        match self.bracket {
            AgeBracket::Youth => "Education & School",
            AgeBracket::Retiree => "Retired (Pension)",
            AgeBracket::Adult => match self.work_sector {
                Some(sector) => sector.label(),
                None => match self.occupation_role {
                    Some(role) => role.labor_sector().label(),
                    None => {
                        if self.workplace.is_some() {
                            LaborSector::ManufacturingApparel.label()
                        } else {
                            "Unemployed"
                        }
                    }
                },
            },
        }
    }

    /// Canonical 1-byte workwear/role code aligned with `#527` (`10=Student`, `11=Retiree`,
    /// `0=Unemployed`, `1..=9=FacilityRole::work_role_code`).
    pub const fn work_role_code(&self) -> u8 {
        match self.bracket {
            AgeBracket::Youth => 10,
            AgeBracket::Retiree => 11,
            AgeBracket::Adult => match self.occupation_role {
                Some(role) => role.work_role_code(),
                None => match self.work_sector {
                    Some(sector) => sector.work_role_code(),
                    None => {
                        if self.workplace.is_some() {
                            2
                        } else {
                            0
                        }
                    }
                },
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Household {
    pub id: u64,
    pub building: Point,
    pub home: StoreyPosition,
    pub district: Point,
    pub kind: HouseholdKind,
    pub bedroom_count: u8,
    pub members: Vec<HouseholdMember>,
    pub dinner_minute: u16,
    pub last_shared_dinner_day: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_slots: Vec<StoreyPosition>,
}

impl Household {
    pub fn size(&self) -> usize {
        self.members.len()
    }

    /// Distinct home room/seat tile assigned to `member_idx` (`0..size()`), guaranteeing
    /// multi-person families never stack on the same `home.point` tile.
    pub fn slot_for_member(&self, member_idx: usize) -> StoreyPosition {
        self.member_slots
            .get(member_idx)
            .copied()
            .unwrap_or_else(|| fallback_member_slot(self.home, member_idx))
    }

    pub fn display_names(&self) -> Vec<String> {
        self.members
            .iter()
            .map(|m| {
                let family_override = match self.kind {
                    HouseholdKind::Family | HouseholdKind::Couple => Some(self.id),
                    HouseholdKind::Solo | HouseholdKind::Roommates => None,
                };
                let (g, f) = name_with_family_override(m.stable_id, family_override);
                format!("{g} {f}")
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CohortRepresentative {
    pub agent: AgentId,
    pub stable_id: u64,
    pub name: String,
    pub household_id: u64,
    pub household_kind: HouseholdKind,
    pub age_years: u8,
    pub bracket: AgeBracket,
    pub home: StoreyPosition,
    pub workplace: Option<Point>,
    pub dinner_minute: u16,
}

#[derive(Clone, Debug, Default)]
pub struct HouseholdLedger {
    pub households: Vec<Household>,
    pub agent_to_household: FxHashMap<AgentId, usize>,
    pub home_to_household: FxHashMap<StoreyPosition, usize>,
    // Housing assigns each pantry a distinct planar stock key. Resolve
    // bins and utility circuits through the current signed lease.
    pub(crate) pantry_to_household: FxHashMap<Point, usize>,
    pub workplace_rosters: FxHashMap<Point, Vec<AgentId>>,
    pub demographics: FxHashMap<u64, crate::urban_demographics::DemographicProfile>,
    pub last_aged_year: u32,
}

#[inline]
const fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub fn household_id_for(seed: u64, home: StoreyPosition) -> u64 {
    let packed = (u64::from(home.point.x as u32) << 32) | u64::from(home.point.y as u32);
    mix(seed ^ packed ^ (u64::from(home.level as u8) << 11) ^ 0x484f_5553_4548_4f4c)
}

pub fn estimate_bedrooms_in_plan(plan: &BuildingPlan) -> u8 {
    let cots = plan
        .props
        .iter()
        .filter(|p| p.role == PropRole::Cot)
        .count();
    let rest_cells = plan
        .room_tiles
        .iter()
        .filter(|(_, r)| *r == RoomKind::Rest)
        .count();
    let est = cots.max(rest_cells / 8).clamp(1, 4);
    est as u8
}

/// Deterministic fallback offset around `home` when no `BuildingPlan` is available,
/// keeping `1..=5` members on strictly distinct tiles within `±1 m`.
pub fn fallback_member_slot(home: StoreyPosition, slot: usize) -> StoreyPosition {
    const OFFSETS: [(i32, i32); 9] = [
        (0, 0),
        (1, 0),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    let (dx, dy) = OFFSETS[slot % OFFSETS.len()];
    let cand = Point::new(
        home.point.x.saturating_add(dx),
        home.point.y.saturating_add(dy),
    );
    StoreyPosition {
        point: if cand.in_bounds() { cand } else { home.point },
        level: home.level,
    }
}

fn is_blocking_interior_prop(role: PropRole) -> bool {
    matches!(
        role,
        PropRole::Table
            | PropRole::Shelf
            | PropRole::Counter
            | PropRole::TextileMachine
            | PropRole::WoodMachine
            | PropRole::FoodMachine
            | PropRole::MachineFrame
            | PropRole::DepositBox
            | PropRole::CinemaScreen
            | PropRole::BedFoot
            | PropRole::FilmProjector
            | PropRole::PottedFicus
            | PropRole::LitterBin
            | PropRole::MetalMachine
    )
}

pub(super) fn room_slot_priority(room: RoomKind) -> u8 {
    match room {
        RoomKind::Living => 0,
        RoomKind::Rest => 1,
        RoomKind::Kitchen => 2,
        RoomKind::Reading | RoomKind::Meeting => 3,
        RoomKind::Circulation | RoomKind::Reception => 4,
        RoomKind::Bath => 5,
        _ => 6,
    }
}

/// Extract up to `max_slots` strictly distinct, walkable interior room/chair/cot tiles
/// inside `plan` on `home.level` (avoiding solid furniture and keeping clear of `plan.door`).
pub fn extract_household_member_slots(
    plan: &BuildingPlan,
    home: StoreyPosition,
    max_slots: usize,
) -> Vec<StoreyPosition> {
    let want = max_slots.max(1);
    let mut blocked: Vec<Point> = Vec::new();
    let mut seat_or_bed: Vec<Point> = Vec::new();
    if home.level == 0 {
        for prop in &plan.props {
            if is_blocking_interior_prop(prop.role) || plan.domestic_blocks_at(0, prop.point) {
                blocked.push(prop.point);
            } else if matches!(prop.role, PropRole::Chair | PropRole::Cot) {
                seat_or_bed.push(prop.point);
            }
        }
    }

    let mut candidates: Vec<(u8, u8, Point)> = Vec::new();
    let owned_storeys;
    let storeys = if let Some(s) = plan.resolved_storeys.as_deref() {
        s
    } else {
        owned_storeys = plan_building(plan);
        &owned_storeys
    };
    if let Some(floor) = storeys.floor(home.level) {
        for cell in &floor.cells {
            let FloorCellKind::Room(room) = cell.kind else {
                continue;
            };
            let pt = cell.point;
            if blocked.contains(&pt) || plan.domestic_blocks_at(home.level, pt) {
                continue;
            }
            let door_pen = u8::from(home.level == 0 && pt == plan.door) * 8;
            let furn_rank = if seat_or_bed.contains(&pt) { 0 } else { 1 };
            candidates.push((room_slot_priority(room) + door_pen, furn_rank, pt));
        }
    } else if home.level == 0 {
        for &(pt, room) in &plan.room_tiles {
            if blocked.contains(&pt) || plan.domestic_blocks_at(0, pt) {
                continue;
            }
            let door_pen = u8::from(pt == plan.door) * 8;
            let furn_rank = if seat_or_bed.contains(&pt) { 0 } else { 1 };
            candidates.push((room_slot_priority(room) + door_pen, furn_rank, pt));
        }
    }

    candidates.sort_unstable_by_key(|&(prio, furn, pt)| (prio, furn, pt.y, pt.x));
    let mut out: Vec<StoreyPosition> = Vec::with_capacity(want);
    for (_, _, pt) in candidates {
        let pos = StoreyPosition {
            point: pt,
            level: home.level,
        };
        if !out.contains(&pos) {
            out.push(pos);
            if out.len() >= want {
                return out;
            }
        }
    }
    if out.is_empty() {
        out.push(home);
    }
    let mut fallback_idx = 1usize;
    while out.len() < want && fallback_idx < 16 {
        let cand = fallback_member_slot(out[0], fallback_idx);
        fallback_idx += 1;
        if !out.contains(&cand) {
            out.push(cand);
        }
    }
    out
}

/// Starter domestic personal items seeded into each resident's bag so home
/// hygiene (`TakeShower`, `BrushTeeth`) and morning coffee/breakfast procedures
/// run on real conserved inventory from tick 0.
pub const STARTER_DOMESTIC_BAG_ITEMS: [(ItemKind, u16); 5] = [
    (ItemKind::Soap, 1),
    (ItemKind::Toothbrush, 1),
    (ItemKind::StonewareMug, 1),
    (ItemKind::CoffeeGrounds, 2),
    (ItemKind::Bread, 1),
];

/// Starter household pantry food units seeded into `SpoilageLedger` at `household.home.point`.
pub const STARTER_PANTRY_ITEMS: [(ItemKind, u16, bool); 4] = [
    (ItemKind::Bread, 4, false),
    (ItemKind::Milk, 2, true),
    (ItemKind::Apple, 3, false),
    (ItemKind::Egg, 2, true),
];

/// Starter household bath toiletry stock `(toilet_paper_rolls, soap_uses)` seeded per home.
pub const STARTER_HOME_TOILET_PAPER_ROLLS: u16 = 12;
pub const STARTER_HOME_SOAP_USES: u16 = 24;

/// Deterministic percentage (`60%`) of adult & retiree residents seeded with a folding
/// `ItemKind::Umbrella` at world creation (matching a realistic rain-city umbrella vs
/// raincoat split without saturating 100% of outdoor pedestrians).
pub const STARTER_UMBRELLA_CHANCE_PCT: u64 = 60;

/// Deterministic predicate deciding whether a household member receives a starter folding
/// umbrella (`true` for ~60% of `AgeBracket::Adult | AgeBracket::Retiree` residents, `false`
/// for `AgeBracket::Youth`).
#[inline]
pub const fn member_receives_starter_umbrella(member: &HouseholdMember) -> bool {
    if matches!(member.bracket, AgeBracket::Youth) {
        return false;
    }
    let mixed = member.stable_id.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (member.stable_id >> 29);
    (mixed % 100) < STARTER_UMBRELLA_CHANCE_PCT
}

/// Seed starter domestic essentials (`Soap`, `Toothbrush`, `StonewareMug`, `CoffeeGrounds`,
/// starter `Bread`, plus deterministic folding `Umbrella` for ~60% of adult/retiree residents)
/// into every member's bag in `household` without duplicating existing items.
pub fn seed_household_starter_items(agents: &mut AgentStore, household: &Household) {
    for member in &household.members {
        agents.seed_apparel(member.agent, mix(member.stable_id ^ 0x636c_6f74_6865_7301));
        for &(item, want_qty) in &STARTER_DOMESTIC_BAG_ITEMS {
            let have: u16 = agents
                .bag_of(member.agent)
                .iter()
                .filter(|s| s.item == item)
                .map(|s| s.quantity)
                .fold(0u16, u16::saturating_add);
            if have < want_qty {
                agents.add_bag_item(member.agent, item, want_qty - have);
            }
        }
        if member_receives_starter_umbrella(member) {
            let have_umbrella: u16 = agents
                .bag_of(member.agent)
                .iter()
                .filter(|s| s.item == ItemKind::Umbrella)
                .map(|s| s.quantity)
                .fold(0u16, u16::saturating_add);
            if have_umbrella == 0 {
                agents.add_bag_item(member.agent, ItemKind::Umbrella, 1);
            }
        }
    }
}

fn resolve_distinct_member_slots(
    home: StoreyPosition,
    provided: &[StoreyPosition],
    count: usize,
) -> Vec<StoreyPosition> {
    let mut resolved: Vec<StoreyPosition> = Vec::with_capacity(count);
    for &pos in provided {
        if !resolved.contains(&pos) {
            resolved.push(pos);
            if resolved.len() >= count {
                return resolved;
            }
        }
    }
    // When verified interior tiles were supplied (`!provided.is_empty()`), expand onto upper
    // storeys of those same verified interior tiles first so multi-member households NEVER
    // spill onto exterior sidewalks or inside solid non-grid building walls.
    if !provided.is_empty() {
        for extra_level in 1i8..=4 {
            for &pos in provided {
                let lifted = StoreyPosition {
                    point: pos.point,
                    level: pos.level.saturating_add(extra_level).min(5),
                };
                if !resolved.contains(&lifted) {
                    resolved.push(lifted);
                    if resolved.len() >= count {
                        return resolved;
                    }
                }
            }
        }
    }
    let anchor = resolved.first().copied().unwrap_or(home);
    let mut attempt = 0usize;
    while resolved.len() < count && attempt < 24 {
        let cand = if attempt < 9 {
            fallback_member_slot(anchor, attempt)
        } else {
            let ring = (attempt / 4) as i32;
            let dir = attempt % 4;
            let (dx, dy) = match dir {
                0 => (ring, 0),
                1 => (-ring, 0),
                2 => (0, ring),
                _ => (0, -ring),
            };
            StoreyPosition {
                point: Point::new(anchor.point.x + dx, anchor.point.y + dy),
                level: anchor.level,
            }
        };
        attempt += 1;
        if cand.point.in_bounds() && !resolved.contains(&cand) {
            resolved.push(cand);
        }
    }
    while resolved.len() < count {
        resolved.push(anchor);
    }
    resolved
}

fn household_draw(seed: u64, home: StoreyPosition) -> u64 {
    mix(household_id_for(seed, home) ^ 0x517c_c1b7_2722_0a95)
}

pub(super) fn planned_members(seed: u64, home: StoreyPosition, bedrooms: u8) -> usize {
    sample_household_composition(household_draw(seed, home), bedrooms).1
}

/// Choose `(HouseholdKind, member_count)` scaled by `bedroom_count` (`1..=5` members)
/// yielding a realistic town mean of `~2.3-2.7`.
pub fn sample_household_composition(draw: u64, bedroom_count: u8) -> (HouseholdKind, usize) {
    let beds = bedroom_count.clamp(1, 4);
    let roll = (draw % 100) as u8;
    match beds {
        1 => {
            if roll < 52 {
                (HouseholdKind::Solo, 1)
            } else {
                (HouseholdKind::Couple, 2)
            }
        }
        2 => {
            if roll < 22 {
                (HouseholdKind::Couple, 2)
            } else if roll < 76 {
                (HouseholdKind::Family, 3)
            } else {
                (HouseholdKind::Roommates, 2)
            }
        }
        3 => {
            if roll < 38 {
                (HouseholdKind::Family, 3)
            } else if roll < 68 {
                (HouseholdKind::Family, 4)
            } else {
                (HouseholdKind::Roommates, 3)
            }
        }
        _ => {
            if roll < 45 {
                (HouseholdKind::Family, 4)
            } else if roll < 75 {
                (HouseholdKind::Family, 5)
            } else {
                (HouseholdKind::Roommates, 4)
            }
        }
    }
}

impl HouseholdLedger {
    pub(crate) fn pantry_at(&self, site: Point) -> Option<&Household> {
        self.households
            .get(*self.pantry_to_household.get(&site)?)
            .filter(|h| h.home.point == site)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate_household(
        &mut self,
        seed: u64,
        building: Point,
        home: StoreyPosition,
        district: Point,
        bedroom_count: u8,
        workplaces: &[Point],
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> Option<usize> {
        self.generate_household_with_slots(
            seed,
            building,
            home,
            &[],
            district,
            bedroom_count,
            workplaces,
            agents,
            social,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate_household_with_slots(
        &mut self,
        seed: u64,
        building: Point,
        home: StoreyPosition,
        interior_slots: &[StoreyPosition],
        district: Point,
        bedroom_count: u8,
        workplaces: &[Point],
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> Option<usize> {
        if let Some(&existing) = self.home_to_household.get(&home) {
            return Some(existing);
        }
        let hid = household_id_for(seed, home);
        let draw = household_draw(seed, home);
        let (kind, count) = sample_household_composition(draw, bedroom_count);
        let dinner_minute = 18 * 60 + ((draw >> 16) % 90) as u16; // 18:00..19:29
        let member_slots = resolve_distinct_member_slots(home, interior_slots, count);
        let primary_home = member_slots.first().copied().unwrap_or(home);

        let mut members = Vec::with_capacity(count);
        for (slot, &slot_pos) in member_slots.iter().enumerate().take(count) {
            let m_seed = mix(hid ^ ((slot as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
            let age_years = match kind {
                HouseholdKind::Solo => {
                    if (m_seed % 10) < 3 {
                        65 + ((m_seed >> 8) % 20) as u8
                    } else {
                        22 + ((m_seed >> 8) % 40) as u8
                    }
                }
                HouseholdKind::Couple => {
                    if draw.is_multiple_of(5) {
                        65 + ((m_seed >> 8) % 18) as u8
                    } else {
                        24 + ((m_seed >> 8) % 36) as u8
                    }
                }
                HouseholdKind::Roommates => 20 + ((m_seed >> 8) % 18) as u8,
                HouseholdKind::Family => {
                    if slot < 2 {
                        28 + ((m_seed >> 8) % 24) as u8
                    } else if slot == 4 && m_seed.is_multiple_of(3) {
                        66 + ((m_seed >> 8) % 16) as u8
                    } else {
                        5 + ((m_seed >> 8) % 12) as u8 // Youth
                    }
                }
            };
            let bracket = AgeBracket::from_age(age_years);
            let workplace = if bracket == AgeBracket::Adult && !workplaces.is_empty() {
                Some(workplaces[((m_seed >> 24) as usize) % workplaces.len()])
            } else {
                None
            };
            let agent = agents
                .spawn(
                    AgentKinematic {
                        pos_x: slot_pos.point.x,
                        pos_y: slot_pos.point.y,
                        goal_x: slot_pos.point.x,
                        goal_y: slot_pos.point.y,
                        level: slot_pos.level,
                        facing: ((m_seed >> 5) % 4) as u8,
                        tier: 2,
                        flags: FLAG_ALIVE | FLAG_HOUSEHOLD,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id: m_seed,
                        age_years,
                        temperament: (m_seed % 3) as u8,
                        ..Default::default()
                    },
                )
                .ok()?;
            members.push(HouseholdMember {
                agent,
                stable_id: m_seed,
                age_years,
                bracket,
                is_head: slot == 0,
                workplace,
                occupation_role: None,
                work_sector: None,
                wage_cents_per_hour: 0,
            });
            if let Some(wp) = workplace {
                self.workplace_rosters.entry(wp).or_default().push(agent);
            }
        }

        // Seed household social bonds.
        for i in 0..members.len() {
            for j in (i + 1)..members.len() {
                agents.record_relation(members[i].agent, members[j].stable_id, 1, true);
                agents.record_relation(members[j].agent, members[i].stable_id, 1, true);
                social.record_pair(
                    members[i].stable_id,
                    members[j].stable_id,
                    1,
                    RoleBond::Household,
                    25,
                    20,
                    25,
                );
            }
        }

        let idx = self.households.len();
        for m in &members {
            self.agent_to_household.insert(m.agent, idx);
        }
        self.home_to_household.insert(home, idx);
        self.home_to_household.entry(primary_home).or_insert(idx);
        self.pantry_to_household.insert(primary_home.point, idx);
        self.households.push(Household {
            id: hid,
            building,
            home: primary_home,
            district,
            kind,
            bedroom_count: bedroom_count.clamp(1, 4),
            members,
            dinner_minute,
            last_shared_dinner_day: None,
            member_slots,
        });
        Some(idx)
    }

    /// Generate a household calibrated from Report 16 `v8c` IPF synthesis with gravity-weighted
    /// adult commutes, `Youth -> School` enrollment, and a stored `DemographicProfile` sidecar.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_ipf_household(
        &mut self,
        seed: u64,
        building: Point,
        home: StoreyPosition,
        district: Point,
        bedroom_count: u8,
        sub_kind: crate::urban_demographics::HouseholdSubKind,
        income_quintile: u8,
        monthly_income: u32,
        ages: &[u8],
        owns_home: bool,
        has_car: bool,
        culture_tag: u8,
        school: Option<Point>,
        workplaces: &[Point],
        third_places: Vec<Point>,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> Option<usize> {
        self.generate_ipf_household_with_slots(
            seed,
            building,
            home,
            &[],
            district,
            bedroom_count,
            sub_kind,
            income_quintile,
            monthly_income,
            ages,
            owns_home,
            has_car,
            culture_tag,
            school,
            workplaces,
            third_places,
            agents,
            social,
        )
    }

    /// Generate an IPF-calibrated household placing each family member onto a distinct interior
    /// room/bed/chair tile from `interior_slots`.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_ipf_household_with_slots(
        &mut self,
        seed: u64,
        building: Point,
        home: StoreyPosition,
        interior_slots: &[StoreyPosition],
        district: Point,
        bedroom_count: u8,
        sub_kind: crate::urban_demographics::HouseholdSubKind,
        income_quintile: u8,
        monthly_income: u32,
        ages: &[u8],
        owns_home: bool,
        has_car: bool,
        culture_tag: u8,
        school: Option<Point>,
        workplaces: &[Point],
        third_places: Vec<Point>,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> Option<usize> {
        if let Some(&existing) = self.home_to_household.get(&home) {
            return Some(existing);
        }
        let hid = household_id_for(seed, home);
        let draw = mix(hid ^ 0x517c_c1b7_2722_0a95);
        let kind = sub_kind.household_kind();
        let dinner_minute = 18 * 60 + ((draw >> 16) % 90) as u16;
        let fallback_age = [32u8];
        let member_ages = if ages.is_empty() {
            &fallback_age[..]
        } else {
            ages
        };
        let member_slots =
            resolve_distinct_member_slots(home, interior_slots, member_ages.len().max(1));
        let primary_home = member_slots.first().copied().unwrap_or(home);
        let mut members = Vec::with_capacity(member_ages.len());
        let mut commute_sum = 0u64;
        let mut commute_count = 0u64;

        for (slot, &age_years) in member_ages.iter().enumerate() {
            let slot_pos = member_slots[slot];
            let m_seed = mix(hid ^ ((slot as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
            let bracket = AgeBracket::from_age(age_years);
            let workplace = if bracket == AgeBracket::Adult {
                crate::urban_demographics::assign_weighted_workplace(
                    seed, m_seed, building, workplaces, has_car,
                )
                .map(|(wp, dist_m)| {
                    commute_sum += u64::from(dist_m);
                    commute_count += 1;
                    wp
                })
            } else {
                None
            };
            let agent = agents
                .spawn(
                    AgentKinematic {
                        pos_x: slot_pos.point.x,
                        pos_y: slot_pos.point.y,
                        goal_x: slot_pos.point.x,
                        goal_y: slot_pos.point.y,
                        level: slot_pos.level,
                        facing: ((m_seed >> 5) % 4) as u8,
                        tier: 2,
                        flags: FLAG_ALIVE | FLAG_HOUSEHOLD,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id: m_seed,
                        age_years,
                        temperament: (m_seed % 3) as u8,
                        ..Default::default()
                    },
                )
                .ok()?;
            members.push(HouseholdMember {
                agent,
                stable_id: m_seed,
                age_years,
                bracket,
                is_head: slot == 0,
                workplace,
                occupation_role: None,
                work_sector: None,
                wage_cents_per_hour: 0,
            });
            if let Some(wp) = workplace {
                self.workplace_rosters.entry(wp).or_default().push(agent);
            }
        }

        for i in 0..members.len() {
            for j in (i + 1)..members.len() {
                agents.record_relation(members[i].agent, members[j].stable_id, 1, true);
                agents.record_relation(members[j].agent, members[i].stable_id, 1, true);
                social.record_pair(
                    members[i].stable_id,
                    members[j].stable_id,
                    1,
                    RoleBond::Household,
                    25,
                    20,
                    25,
                );
            }
        }

        let has_youth = members.iter().any(|m| m.bracket == AgeBracket::Youth);
        let mean_commute_m = commute_sum.checked_div(commute_count).unwrap_or(0) as u32;
        let idx = self.households.len();
        for m in &members {
            self.agent_to_household.insert(m.agent, idx);
        }
        self.home_to_household.insert(home, idx);
        self.home_to_household.entry(primary_home).or_insert(idx);
        self.pantry_to_household.insert(primary_home.point, idx);
        self.demographics.insert(
            hid,
            crate::urban_demographics::DemographicProfile {
                sub_kind,
                income_quintile: income_quintile.clamp(1, 5),
                monthly_income,
                owns_home,
                has_car,
                culture_tag,
                school: has_youth.then_some(school).flatten(),
                mean_commute_m,
                third_places,
            },
        );
        self.households.push(Household {
            id: hid,
            building,
            home: primary_home,
            district,
            kind,
            bedroom_count: bedroom_count.clamp(1, 4),
            members,
            dinner_minute,
            last_shared_dinner_day: None,
            member_slots,
        });
        Some(idx)
    }

    pub fn member_of_agent(&self, agent: AgentId) -> Option<&HouseholdMember> {
        let &h_idx = self.agent_to_household.get(&agent)?;
        self.households
            .get(h_idx)?
            .members
            .iter()
            .find(|m| m.agent == agent)
    }

    /// Assign or clear a household member's workplace, typed `FacilityRole`, `LaborSector`,
    /// and hourly wage, keeping `workplace_rosters` and `DemographicProfile::mean_commute_m`
    /// synchronized. Strictly refuses paid jobs for `Youth` (`< 18`) and `Retiree` (`>= 65`).
    pub fn assign_member_job(
        &mut self,
        agent: AgentId,
        workplace: Option<Point>,
        role: Option<FacilityRole>,
        wage_cents_per_hour: i64,
    ) -> bool {
        let Some(&h_idx) = self.agent_to_household.get(&agent) else {
            return false;
        };
        let Some(hh) = self.households.get_mut(h_idx) else {
            return false;
        };
        let hh_id = hh.id;
        let home_bldg = hh.building;
        let Some(member) = hh.members.iter_mut().find(|m| m.agent == agent) else {
            return false;
        };

        // Strict demographic labor guard: Youth & Retirees never hold paid commercial shifts.
        if workplace.is_some() && member.bracket != AgeBracket::Adult {
            return false;
        }

        if let Some(old_wp) = member.workplace
            && Some(old_wp) != workplace
            && let Some(roster) = self.workplace_rosters.get_mut(&old_wp)
        {
            roster.retain(|&id| id != agent);
        }

        member.workplace = workplace;
        if let Some(wp) = workplace {
            let resolved_role = role.unwrap_or(FacilityRole::Factory);
            member.occupation_role = Some(resolved_role);
            member.work_sector = Some(resolved_role.labor_sector());
            member.wage_cents_per_hour = wage_cents_per_hour.max(0);
            let roster = self.workplace_rosters.entry(wp).or_default();
            if !roster.contains(&agent) {
                roster.push(agent);
            }
        } else {
            member.occupation_role = None;
            member.work_sector = None;
            member.wage_cents_per_hour = 0;
        }

        // Refresh mean adult commute distance in demographics sidecar when present.
        if let Some(prof) = self.demographics.get_mut(&hh_id) {
            let mut sum = 0u64;
            let mut cnt = 0u64;
            for m in &hh.members {
                if m.bracket == AgeBracket::Adult
                    && let Some(wp) = m.workplace
                {
                    let d = u64::from(
                        home_bldg
                            .x
                            .abs_diff(wp.x)
                            .saturating_add(home_bldg.y.abs_diff(wp.y)),
                    );
                    sum = sum.saturating_add(d);
                    cnt = cnt.saturating_add(1);
                }
            }
            prof.mean_commute_m = sum.checked_div(cnt).unwrap_or(0) as u32;
        }
        true
    }

    pub fn mean_size(&self) -> f64 {
        if self.households.is_empty() {
            return 0.0;
        }
        let total: usize = self.households.iter().map(Household::size).sum();
        total as f64 / self.households.len() as f64
    }

    pub fn demographic_counts(&self) -> (usize, usize, usize) {
        let mut youth = 0;
        let mut adult = 0;
        let mut retiree = 0;
        for h in &self.households {
            for m in &h.members {
                match m.bracket {
                    AgeBracket::Youth => youth += 1,
                    AgeBracket::Adult => adult += 1,
                    AgeBracket::Retiree => retiree += 1,
                }
            }
        }
        (youth, adult, retiree)
    }

    /// Share dinner among household members who made it home.
    /// Each resident's routine retains control over travel.
    pub fn step_family_dinners(
        &mut self,
        day: u32,
        minute_of_day: u16,
        tick: u64,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> usize {
        self.step_family_dinners_inner(day, minute_of_day, tick, agents, social, None, None)
    }

    /// Use the assigned slots when only a ledger and its pantry are available.
    #[allow(clippy::too_many_arguments)]
    pub fn step_family_dinners_with_pantry(
        &mut self,
        day: u32,
        minute_of_day: u16,
        tick: u64,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
        spoilage: &mut SpoilageLedger,
        waste: &mut WasteLedger,
    ) -> usize {
        self.step_family_dinners_inner(
            day,
            minute_of_day,
            tick,
            agents,
            social,
            Some((spoilage, waste)),
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_family_dinners_inner(
        &mut self,
        day: u32,
        minute_of_day: u16,
        tick: u64,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
        mut economy_io: Option<(&mut SpoilageLedger, &mut WasteLedger)>,
        homes: Option<&FxHashMap<StoreyPosition, crate::housing::HomeLease>>,
    ) -> usize {
        const PANTRY_DINNER_FOODS: [ItemKind; 11] = [
            ItemKind::PreparedBreakfast,
            ItemKind::Bread,
            ItemKind::Meat,
            ItemKind::Ham,
            ItemKind::Bacon,
            ItemKind::Egg,
            ItemKind::SaladGreens,
            ItemKind::Apple,
            ItemKind::Milk,
            ItemKind::Beans,
            ItemKind::ConvenienceSandwich,
        ];
        let mut dined_households = 0usize;
        for h in &mut self.households {
            if h.last_shared_dinner_day == Some(day) || h.members.is_empty() {
                continue;
            }
            let diff = minute_of_day.abs_diff(h.dinner_minute);
            if diff > 15 {
                continue;
            }

            let floor = homes.and_then(|index| index.get(&h.home));
            let mut present_members = Vec::new();
            for (m_idx, m) in h.members.iter().enumerate() {
                let Some(k) = agents.get_kinematic(m.agent) else {
                    continue;
                };
                if k.flags
                    & (FLAG_ALIVE | crate::agents::FLAG_SLEEPING | crate::agents::FLAG_SEATED)
                    != FLAG_ALIVE
                {
                    continue;
                }
                let at = StoreyPosition {
                    point: Point::new(k.pos_x, k.pos_y),
                    level: k.level,
                };
                if floor.map_or_else(
                    || at == h.home || h.member_slots.contains(&at),
                    |lease| lease.entry().contains(at),
                ) {
                    present_members.push(m_idx);
                }
            }

            if present_members.is_empty() {
                continue;
            }

            // Grounded pantry check: consume real food units from the household pantry when coupled to economy.
            let mut served_portions = present_members.len();
            if let Some((spoilage, waste)) = economy_io.as_mut() {
                let mut pulled = 0usize;
                for _ in 0..present_members.len() {
                    let mut got_one = false;
                    for item in PANTRY_DINNER_FOODS {
                        if spoilage.consume_from_site(h.home.point, item, 1) > 0 {
                            got_one = true;
                            break;
                        }
                    }
                    if got_one {
                        pulled += 1;
                    } else {
                        break;
                    }
                }
                if pulled == 0 {
                    // Empty pantry: do not magically feed for free — resident AI will shop or dine out.
                    continue;
                }
                served_portions = pulled;
                waste.deposit_waste(h.home, h.building, 1);
            }

            h.last_shared_dinner_day = Some(day);
            if present_members.len() >= 2 {
                dined_households += 1;
            }
            for &m_idx in present_members.iter().take(served_portions) {
                let m = h.members[m_idx];
                let mut n = agents.needs_of(m.agent);
                n.hunger = n.hunger.saturating_sub(35);
                n.thirst = n.thirst.saturating_sub(8);
                n.morale = n.morale.saturating_add(5).min(100);
                agents.set_needs(m.agent, n);
                let mut drv = agents.drives_of(m.agent);
                drv.apply_social(12);
                drv.apply_entertainment(4, 0);
                agents.set_drives(m.agent, drv);
                if let Some(w) = agents.get_warm_mut(m.agent) {
                    w.meals = w.meals.saturating_add(1);
                }
            }
            for (ii, &i) in present_members.iter().enumerate() {
                for &j in &present_members[(ii + 1)..] {
                    social.record_pair(
                        h.members[i].stable_id,
                        h.members[j].stable_id,
                        tick,
                        RoleBond::Household,
                        4,
                        2,
                        3,
                    );
                }
            }
        }
        dined_households
    }

    /// Cross-address coworkers meet at workplaces or off-site venues, strengthening `RoleBond::Coworker`.
    pub fn step_coworker_meetings(
        &self,
        tick: u64,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> usize {
        let mut meetings = 0usize;
        for roster in self.workplace_rosters.values() {
            if roster.len() < 2 {
                continue;
            }
            // Pair adjacent roster members deterministically so work is O(total workers).
            for pair in roster.windows(2) {
                let a = pair[0];
                let b = pair[1];
                let Some(wa) = agents.get_warm(a).map(|w| w.stable_id) else {
                    continue;
                };
                let Some(wb) = agents.get_warm(b).map(|w| w.stable_id) else {
                    continue;
                };
                agents.record_relation(a, wb, tick, false);
                agents.record_relation(b, wa, tick, false);
                social.record_pair(wa, wb, tick, RoleBond::Coworker, 5, 3, 2);
                meetings += 1;
            }
        }
        meetings
    }

    /// Age every household resident by `years`, updating their `AgeBracket` (`Youth -> Adult -> Retiree`).
    /// Returns the number of life-stage bracket transitions that occurred.
    pub fn advance_year_aging(&mut self, years: u8) -> usize {
        if years == 0 {
            return 0;
        }
        let mut transitions = 0usize;
        for h in &mut self.households {
            for m in &mut h.members {
                let prev = m.bracket;
                m.age_years = m.age_years.saturating_add(years).min(105);
                m.bracket = AgeBracket::from_age(m.age_years);
                if m.bracket != prev {
                    transitions += 1;
                }
                if m.bracket == AgeBracket::Retiree
                    && let Some(old_wp) = m.workplace.take()
                {
                    if let Some(roster) = self.workplace_rosters.get_mut(&old_wp) {
                        roster.retain(|&id| id != m.agent);
                    }
                    m.occupation_role = None;
                    m.work_sector = None;
                    m.wage_cents_per_hour = 0;
                }
            }
        }
        transitions
    }

    /// Trigger annual life-course aging automatically whenever `WorldClock.year` advances.
    pub fn maybe_rollover_year(&mut self, current_year: u32) -> usize {
        if self.last_aged_year == 0 {
            self.last_aged_year = current_year;
            return 0;
        }
        if current_year <= self.last_aged_year {
            return 0;
        }
        let delta = current_year.saturating_sub(self.last_aged_year).min(100) as u8;
        self.last_aged_year = current_year;
        self.advance_year_aging(delta)
    }

    /// Deterministically sample up to `count` stratified cohort representatives spanning
    /// `HouseholdKind × AgeBracket` buckets while maximizing distinct households.
    pub fn cohort_sample(&self, count: usize) -> Vec<CohortRepresentative> {
        if count == 0 || self.households.is_empty() {
            return Vec::new();
        }
        let mut buckets: std::collections::BTreeMap<
            (HouseholdKind, u8),
            Vec<CohortRepresentative>,
        > = std::collections::BTreeMap::new();
        for h in &self.households {
            let names = h.display_names();
            for (idx, m) in h.members.iter().enumerate() {
                let bracket_ord = match m.bracket {
                    AgeBracket::Youth => 0u8,
                    AgeBracket::Adult => 1u8,
                    AgeBracket::Retiree => 2u8,
                };
                let name = names
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| format!("Resident {}", m.agent.0));
                buckets
                    .entry((h.kind, bracket_ord))
                    .or_default()
                    .push(CohortRepresentative {
                        agent: m.agent,
                        stable_id: m.stable_id,
                        name,
                        household_id: h.id,
                        household_kind: h.kind,
                        age_years: m.age_years,
                        bracket: m.bracket,
                        home: h.slot_for_member(idx),
                        workplace: m.workplace,
                        dinner_minute: h.dinner_minute,
                    });
            }
        }
        let mut picked = Vec::with_capacity(count);
        let mut used_households = std::collections::BTreeSet::new();
        let mut used_agents = std::collections::BTreeSet::new();
        let keys: Vec<_> = buckets.keys().copied().collect();
        // Pass 1: round-robin across distinct (HouseholdKind, AgeBracket) buckets & distinct households.
        let mut progress = true;
        while picked.len() < count && progress {
            progress = false;
            for &key in &keys {
                if picked.len() >= count {
                    break;
                }
                if let Some(list) = buckets.get_mut(&key)
                    && let Some(pos) = list.iter().position(|rep| {
                        !used_agents.contains(&rep.agent)
                            && !used_households.contains(&rep.household_id)
                    })
                {
                    let rep = list.remove(pos);
                    used_households.insert(rep.household_id);
                    used_agents.insert(rep.agent);
                    picked.push(rep);
                    progress = true;
                }
            }
        }
        // Pass 2: if fewer distinct households than requested, fill remaining slots across buckets.
        progress = true;
        while picked.len() < count && progress {
            progress = false;
            for &key in &keys {
                if picked.len() >= count {
                    break;
                }
                if let Some(list) = buckets.get_mut(&key)
                    && let Some(pos) = list
                        .iter()
                        .position(|rep| !used_agents.contains(&rep.agent))
                {
                    let rep = list.remove(pos);
                    used_agents.insert(rep.agent);
                    picked.push(rep);
                    progress = true;
                }
            }
        }
        picked
    }
}

pub fn is_residential_kind(kind: BuildingKind) -> bool {
    matches!(kind, BuildingKind::House | BuildingKind::Apartment)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_member(id: u32, age_years: u8) -> HouseholdMember {
        HouseholdMember {
            agent: AgentId(id),
            stable_id: u64::from(id) + 100,
            age_years,
            bracket: AgeBracket::from_age(age_years),
            is_head: id.is_multiple_of(3),
            workplace: None,
            occupation_role: None,
            work_sector: None,
            wage_cents_per_hour: 0,
        }
    }

    #[test]
    fn annual_aging_rollover_promotes_youth_and_retiree_brackets() {
        let mut ledger = HouseholdLedger::default();
        ledger.households.push(Household {
            id: 1,
            building: Point::new(10, 10),
            home: StoreyPosition {
                point: Point::new(10, 10),
                level: 0,
            },
            district: Point::new(0, 0),
            kind: HouseholdKind::Family,
            bedroom_count: 3,
            members: vec![mk_member(1, 17), mk_member(2, 42), mk_member(3, 64)],
            dinner_minute: 19 * 60,
            last_shared_dinner_day: None,
            member_slots: Vec::new(),
        });
        assert_eq!(ledger.maybe_rollover_year(1), 0);
        assert_eq!(ledger.demographic_counts(), (1, 2, 0));

        let transitions = ledger.maybe_rollover_year(2);
        assert_eq!(transitions, 2);
        assert_eq!(ledger.demographic_counts(), (0, 2, 1));
        assert_eq!(ledger.households[0].members[0].age_years, 18);
        assert_eq!(ledger.households[0].members[0].bracket, AgeBracket::Adult);
        assert_eq!(ledger.households[0].members[2].age_years, 65);
        assert_eq!(ledger.households[0].members[2].bracket, AgeBracket::Retiree);
    }

    #[test]
    fn cohort_sample_stratifies_households_and_age_brackets() {
        let mut ledger = HouseholdLedger::default();
        let specs = [
            (1u64, HouseholdKind::Solo, vec![mk_member(1, 30)]),
            (
                2,
                HouseholdKind::Couple,
                vec![mk_member(2, 28), mk_member(3, 66)],
            ),
            (
                3,
                HouseholdKind::Family,
                vec![mk_member(4, 12), mk_member(5, 39), mk_member(6, 70)],
            ),
            (
                4,
                HouseholdKind::Roommates,
                vec![mk_member(7, 23), mk_member(8, 25)],
            ),
        ];
        for (id, kind, members) in specs {
            ledger.households.push(Household {
                id,
                building: Point::new(id as i32 * 10, 0),
                home: StoreyPosition {
                    point: Point::new(id as i32 * 10, 0),
                    level: 0,
                },
                district: Point::new(0, 0),
                kind,
                bedroom_count: 2,
                members,
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
                member_slots: Vec::new(),
            });
        }
        let sample = ledger.cohort_sample(6);
        assert_eq!(sample.len(), 6);
        let kinds: std::collections::BTreeSet<_> =
            sample.iter().map(|r| r.household_kind).collect();
        let brackets: std::collections::BTreeSet<_> =
            sample.iter().map(|r| format!("{:?}", r.bracket)).collect();
        assert_eq!(kinds.len(), 4, "must span all 4 household archetypes");
        assert_eq!(brackets.len(), 3, "must span Youth, Adult, and Retiree");
    }

    #[test]
    fn starter_umbrellas_seed_approx_60pct_of_adults_and_retirees_deterministically() {
        let mut agents = AgentStore::new();
        let mut members = Vec::new();
        for i in 0u64..120 {
            let bracket_age = if i < 20 {
                12u8 // Youth
            } else if i < 90 {
                34u8 // Adult
            } else {
                72u8 // Retiree
            };
            let stable_id = 10_000 + i;
            let pos = StoreyPosition {
                point: Point::new(i as i32, 0),
                level: 0,
            };
            let aid = agents
                .spawn(
                    AgentKinematic {
                        pos_x: pos.point.x,
                        pos_y: pos.point.y,
                        goal_x: pos.point.x,
                        goal_y: pos.point.y,
                        level: pos.level,
                        tier: 2,
                        flags: FLAG_ALIVE | FLAG_HOUSEHOLD,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id,
                        age_years: bracket_age,
                        ..Default::default()
                    },
                )
                .expect("spawn test household member");
            members.push(HouseholdMember {
                agent: aid,
                stable_id,
                age_years: bracket_age,
                bracket: AgeBracket::from_age(bracket_age),
                is_head: i == 0,
                workplace: None,
                occupation_role: None,
                work_sector: None,
                wage_cents_per_hour: 0,
            });
        }
        let household = Household {
            id: 42,
            building: Point::new(0, 0),
            home: StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            },
            district: Point::new(0, 0),
            kind: HouseholdKind::Family,
            bedroom_count: 4,
            members,
            dinner_minute: 19 * 60,
            last_shared_dinner_day: None,
            member_slots: Vec::new(),
        };

        seed_household_starter_items(&mut agents, &household);
        let seeded = agents.saved_apparel();
        assert!(seeded.windows(2).any(|pair| pair[0].1 != pair[1].1));
        for (_, a) in &seeded {
            assert!(!a.needs_replacement() && !a.needs_laundry());
        }
        let first = household.members[0].agent;
        agents.set_apparel(first, Default::default());
        // Calling a second time must be idempotent (never stacks 2 umbrellas).
        seed_household_starter_items(&mut agents, &household);
        assert_eq!(agents.apparel_of(first), Default::default());
        for m in &household.members[1..] {
            let state = seeded
                .iter()
                .find(|a| a.0 == m.stable_id)
                .expect("seeded resident")
                .1;
            assert_eq!(agents.apparel_of(m.agent), state);
        }

        let mut youth_with_umbrella = 0usize;
        let mut adult_retiree_with_umbrella = 0usize;
        for m in &household.members {
            let qty: u16 = agents
                .bag_of(m.agent)
                .iter()
                .filter(|s| s.item == ItemKind::Umbrella)
                .map(|s| s.quantity)
                .sum();
            assert!(qty <= 1, "starter umbrella seeding must be idempotent");
            if m.bracket == AgeBracket::Youth {
                if qty > 0 {
                    youth_with_umbrella += 1;
                }
            } else if qty == 1 {
                adult_retiree_with_umbrella += 1;
            }
        }
        assert_eq!(
            youth_with_umbrella, 0,
            "Youth should not receive starter umbrellas"
        );
        assert!(
            (48..=72).contains(&adult_retiree_with_umbrella),
            "expected ~60% of 100 adults/retirees to carry starter umbrellas, got {adult_retiree_with_umbrella}"
        );
    }
}
