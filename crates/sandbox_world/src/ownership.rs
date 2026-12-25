//! `P5.7` Room/container ownership (`Public | StaffOnly | Private | Restricted`),
//! witness detection, graduated theft/trespass escalation (`Warn -> Escort -> ReportOrLock -> Flee`),
//! and polite doorway/road blockage cues (`1-3` pause -> `4-8` sidestep/horn -> `>8` detour/report).

#![warn(clippy::unwrap_used)]

use crate::Sandbox;
use crate::agents::{AgentId, FLAG_ALIVE};
use crate::economy::accounts::base_price_cents;
use crate::memory::{EpisodicMemory, MemoryKind};
use crate::perception::SoundKind;
use crate::stock::ItemKind;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::{
    BuildingKind, Point, RoomKind,
    storeys::{FloorCellKind, StoreyPosition},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnershipZone {
    Public,
    StaffOnly,
    Private,
    Restricted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrimeKind {
    Theft,
    Trespass,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WitnessResponse {
    #[default]
    None,
    Warn,
    Escort,
    ReportOrLock,
    Flee,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockageCue {
    Clear,
    Pause,
    SidestepOrHorn,
    DetourOrReport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrimeReport {
    pub tick: u64,
    pub offender: AgentId,
    pub witness: AgentId,
    pub at: StoreyPosition,
    pub kind: CrimeKind,
    pub value_cents: i64,
    pub response: WitnessResponse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnseenTheft {
    pub at: StoreyPosition,
    pub item: ItemKind,
    pub qty: u16,
    pub tick: u64,
    pub discovered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnershipTakeOutcome {
    pub taken: bool,
    pub witnessed: bool,
    pub response: WitnessResponse,
    pub witness: Option<AgentId>,
}

#[derive(Clone, Debug, Default)]
pub struct OwnershipState {
    pub zone_overrides: FxHashMap<StoreyPosition, OwnershipZone>,
    pub offense_counts: FxHashMap<AgentId, u16>,
    pub crime_reports: Vec<CrimeReport>,
    pub unseen_thefts: Vec<UnseenTheft>,
    pub blockage_ticks: FxHashMap<(AgentId, AgentId), u16>,
}

impl OwnershipState {
    pub fn record_blockage(&mut self, blocked_agent: AgentId, blocker: AgentId) -> BlockageCue {
        let count = self
            .blockage_ticks
            .entry((blocked_agent, blocker))
            .or_default();
        *count = count.saturating_add(1);
        match *count {
            0 => BlockageCue::Clear,
            1..=3 => BlockageCue::Pause,
            4..=8 => BlockageCue::SidestepOrHorn,
            _ => BlockageCue::DetourOrReport,
        }
    }

    pub fn clear_blockage(&mut self, blocked_agent: AgentId, blocker: AgentId) {
        self.blockage_ticks.remove(&(blocked_agent, blocker));
    }
}

impl Sandbox {
    pub fn set_ownership_override(&mut self, pos: StoreyPosition, zone: OwnershipZone) {
        self.ownership.zone_overrides.insert(pos, zone);
    }

    fn non_grid_building_role_at(
        &self,
        pos: StoreyPosition,
    ) -> Option<worldgen::regional::NonGridBuildingRole> {
        if let Some((b, fx)) = &self.active_non_grid
            && Self::non_grid_level_walkable(b, fx, pos)
        {
            return Some(b.role());
        }
        let crate::WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if !region.features().non_grid_towns {
            return None;
        }
        region
            .non_grid_building_at_door_or_interior(pos.point)
            .map(|b| b.role())
    }

    pub fn ownership_at(&self, pos: StoreyPosition) -> OwnershipZone {
        if let Some(&ov) = self.ownership.zone_overrides.get(&pos) {
            return ov;
        }
        let active_building = self
            .active_building_plan()
            .filter(|b| b.id == self.worldgen().building_id_at(pos.point).unwrap_or(b.id));
        if active_building.is_none()
            && self.effective_building_id_at(pos.point).is_none()
            && let Some(role) = self.non_grid_building_role_at(pos)
        {
            use worldgen::regional::NonGridBuildingRole as R;
            return match role {
                R::ResidentialHouse | R::ApartmentBlock => OwnershipZone::Private,
                R::HotelLodging if pos.level > 0 => OwnershipZone::Private,
                R::WorkshopIndustrial | R::WarehouseDepot => OwnershipZone::StaffOnly,
                R::GroceryShop
                | R::DinerCafe
                | R::BarLounge
                | R::CinemaEntertainment
                | R::CivicHall
                | R::ClinicApothecary
                | R::HotelLodging => OwnershipZone::Public,
            };
        }
        let building_kind = active_building.map(|b| b.kind);
        let is_r2_venue = active_building.is_some_and(|b| {
            matches!(self.worldgen(), crate::WorldSource::Region(r) if r.building_r2_venue(b.id).is_some())
        });
        let room_kind = self
            .active_interior()
            .and_then(|plan| plan.floor(pos.level))
            .and_then(|floor| floor.cell(pos.point))
            .and_then(|c| match c {
                FloorCellKind::Room(r) => Some(r),
                _ => None,
            });
        if is_r2_venue && room_kind == Some(RoomKind::Service) {
            return OwnershipZone::Public;
        }
        match (building_kind, room_kind) {
            (Some(BuildingKind::House | BuildingKind::Apartment), Some(_)) => {
                OwnershipZone::Private
            }
            (
                Some(BuildingKind::Hotel | BuildingKind::Motel),
                Some(RoomKind::Rest | RoomKind::Bath),
            ) => OwnershipZone::Private,
            (Some(BuildingKind::Hospital), Some(RoomKind::Nursing | RoomKind::Examination)) => {
                OwnershipZone::Restricted
            }
            (_, Some(RoomKind::Staff | RoomKind::Storage | RoomKind::Service)) => {
                OwnershipZone::StaffOnly
            }
            (_, Some(RoomKind::Rest)) => OwnershipZone::Private,
            _ => OwnershipZone::Public,
        }
    }

    pub fn recent_crime_reports(&self) -> &[CrimeReport] {
        &self.ownership.crime_reports
    }

    pub fn player_reputation_at(&self, district: Option<Point>) -> i16 {
        self.social.player_reputation.score_for_district(district)
    }

    pub fn graduated_response(
        &self,
        offender: AgentId,
        kind: CrimeKind,
        witness: AgentId,
    ) -> WitnessResponse {
        let count = self
            .ownership
            .offense_counts
            .get(&offender)
            .copied()
            .unwrap_or(0);
        let timid = self
            .agents
            .get_warm(witness)
            .is_some_and(|w| w.temperament == 2);
        match (count, kind, timid) {
            (0, CrimeKind::Trespass, _) => WitnessResponse::Warn,
            (0, CrimeKind::Theft, false) => WitnessResponse::Warn,
            (1, _, false) => WitnessResponse::Escort,
            (_, _, true) if count >= 2 => WitnessResponse::Flee,
            _ => WitnessResponse::ReportOrLock,
        }
    }

    /// Find the nearest alive NPC (`!= offender`) that currently has `110°` vision cone + LOS on `at`.
    pub fn find_witness(&self, offender: AgentId, at: StoreyPosition) -> Option<AgentId> {
        let mut best: Option<(u32, AgentId)> = None;
        for (idx, k) in self.agents.kinematics().iter().enumerate() {
            if (k.flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if id == offender || id == AgentId(0) {
                continue;
            }
            let obs_pos = StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            };
            if self.can_agent_see_point(obs_pos, k.facing, at) {
                let dist =
                    obs_pos.point.x.abs_diff(at.point.x) + obs_pos.point.y.abs_diff(at.point.y);
                if best.is_none_or(|(bd, _)| dist < bd) {
                    best = Some((dist, id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// Evaluate taking an item from an owned container/shelf:
    /// - If seen by a witness: triggers graduated response (`Warn -> Escort -> ReportOrLock -> Flee`),
    ///   updates `PlayerReputation`, records `WitnessedTheft` in the witness's `MemoryRing<16>`,
    ///   and emits a `CrimeReport` (and `SoundKind::Alarm` on `ReportOrLock`).
    /// - If unseen: records an undiscovered `UnseenTheft` (no witness knows yet!).
    pub fn record_owned_item_theft(
        &mut self,
        offender: AgentId,
        at: StoreyPosition,
        item: ItemKind,
        qty: u16,
    ) -> OwnershipTakeOutcome {
        let zone = self.ownership_at(at);
        if zone == OwnershipZone::Public && at.level == 0 && !self.is_indoors() {
            return OwnershipTakeOutcome {
                taken: true,
                witnessed: false,
                response: WitnessResponse::None,
                witness: None,
            };
        }
        let tick = self.inhabitant_tick();
        if let Some(witness) = self.find_witness(offender, at) {
            let response = self.graduated_response(offender, CrimeKind::Theft, witness);
            *self.ownership.offense_counts.entry(offender).or_default() += 1;
            let value_cents = base_price_cents(item) * i64::from(qty.max(1));
            self.ownership.crime_reports.push(CrimeReport {
                tick,
                offender,
                witness,
                at,
                kind: CrimeKind::Theft,
                value_cents,
                response,
            });
            let offender_stable = self
                .agents
                .get_warm(offender)
                .map_or(u64::from(offender.0), |w| w.stable_id);
            let witness_stable = self
                .agents
                .get_warm(witness)
                .map_or(u64::from(witness.0), |w| w.stable_id);
            self.perception.memories.record_for(
                witness,
                EpisodicMemory {
                    tick,
                    place: at,
                    subject_id: offender_stable,
                    kind: MemoryKind::WitnessedTheft,
                    salience: 90,
                    gossip_hops: 0,
                },
            );
            if offender == AgentId(0) {
                let district = self.district_anchor_at(at.point);
                self.social
                    .player_reputation
                    .adjust_npc(witness_stable, district, -25);
            }
            if response == WitnessResponse::ReportOrLock {
                self.emit_sound_event(
                    at,
                    Some(witness),
                    SoundKind::Alarm,
                    None,
                    36,
                    offender_stable,
                );
            }
            OwnershipTakeOutcome {
                taken: true,
                witnessed: true,
                response,
                witness: Some(witness),
            }
        } else {
            self.ownership.unseen_thefts.push(UnseenTheft {
                at,
                item,
                qty,
                tick,
                discovered: false,
            });
            OwnershipTakeOutcome {
                taken: true,
                witnessed: false,
                response: WitnessResponse::None,
                witness: None,
            }
        }
    }

    /// Clerk / staff patrol checks shelves in their `110°` vision cone + LOS.
    /// Any previously unseen theft at a visible shelf becomes known (`MissingStockDiscovered`).
    pub fn patrol_inspect_shelves(&mut self, inspector: AgentId) -> usize {
        let Some(k) = self.agents.get_kinematic(inspector) else {
            return 0;
        };
        if (k.flags & FLAG_ALIVE) == 0 {
            return 0;
        }
        let obs_pos = StoreyPosition {
            point: Point::new(k.pos_x, k.pos_y),
            level: k.level,
        };
        let facing = k.facing;
        let tick = self.inhabitant_tick();
        let mut discovered_now = 0usize;
        let indices: Vec<usize> = self
            .ownership
            .unseen_thefts
            .iter()
            .enumerate()
            .filter(|(_, u)| !u.discovered && self.can_agent_see_point(obs_pos, facing, u.at))
            .map(|(i, _)| i)
            .collect();
        for idx in indices {
            let theft = &mut self.ownership.unseen_thefts[idx];
            theft.discovered = true;
            let place = theft.at;
            let item_code = crate::agents::item_to_u16(theft.item) as u64;
            self.perception.memories.record_for(
                inspector,
                EpisodicMemory {
                    tick,
                    place,
                    subject_id: item_code,
                    kind: MemoryKind::MissingStockDiscovered,
                    salience: 75,
                    gossip_hops: 0,
                },
            );
            discovered_now += 1;
        }
        discovered_now
    }

    pub fn check_trespass_for(&mut self, visitor: AgentId, pos: StoreyPosition) -> WitnessResponse {
        let zone = self.ownership_at(pos);
        if zone == OwnershipZone::Public {
            return WitnessResponse::None;
        }
        let Some(witness) = self.find_witness(visitor, pos) else {
            return WitnessResponse::None;
        };
        let resp = self.graduated_response(visitor, CrimeKind::Trespass, witness);
        *self.ownership.offense_counts.entry(visitor).or_default() += 1;
        let tick = self.inhabitant_tick();
        self.ownership.crime_reports.push(CrimeReport {
            tick,
            offender: visitor,
            witness,
            at: pos,
            kind: CrimeKind::Trespass,
            value_cents: 0,
            response: resp,
        });
        resp
    }

    pub fn step_blockage_cue(
        &mut self,
        blocked_agent: AgentId,
        blocker: AgentId,
        is_vehicle: bool,
    ) -> BlockageCue {
        let cue = self.ownership.record_blockage(blocked_agent, blocker);
        if cue == BlockageCue::SidestepOrHorn {
            let pos = self.agent_position(blocked_agent);
            let kind = if is_vehicle {
                SoundKind::VehicleHorn
            } else {
                SoundKind::Speech
            };
            self.emit_sound_event(
                pos,
                Some(blocked_agent),
                kind,
                None,
                16,
                u64::from(blocker.0),
            );
        }
        cue
    }

    pub fn clear_blockage_cue(&mut self, blocked_agent: AgentId, blocker: AgentId) {
        self.ownership.clear_blockage(blocked_agent, blocker);
    }
}
