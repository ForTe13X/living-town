//! Conserved linen custody through a fitted hotel service room.

use crate::agents::{AgentId, ApparelWearState};
use crate::needs::{CharacterDrivesPacked, ConditionFlags, NeedsPacked};
use crate::{Sandbox, WorldSource, stock::ItemKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    hall_hotel::{LaundryFixture, LaundryFixtureKind, LaundryPlan},
    storeys::StoreyPosition,
};

const SOILED_CAPACITY: u8 = 2;
pub const LAUNDRY_WASH_TICKS: u64 = 12;
pub const LAUNDRY_DRY_TICKS: u64 = 9;
const CYCLE_TICKS: u64 = LAUNDRY_WASH_TICKS + LAUNDRY_DRY_TICKS;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaundryLoadStage {
    Soiled,
    Wet,
    Dry,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LaundryLoad {
    pub site: Point,
    /// Numbered within a hotel's return batch, starting at one.
    pub serial: u8,
    pub stage: LaundryLoadStage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LaundryMachineStatus {
    pub serial: u8,
    pub ready_in_ticks: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LaundryStatus {
    pub soiled: u8,
    pub washer: Option<LaundryMachineStatus>,
    pub dryer: Option<LaundryMachineStatus>,
    pub folded: u8,
    pub carried: Option<LaundryLoad>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentLaundryOutcome {
    Washed {
        hygiene_gain: u8,
        morale_gain: u8,
        water_used: bool,
    },
    NoWater,
    NotSoiled,
    UnknownAgent,
}

impl ApparelWearState {
    /// Even lightly soiled or rain-soaked garments may be washed before a
    /// resident would choose to make a separate trip for the job.
    pub fn washable(self, flags: ConditionFlags) -> bool {
        self.soil_01 >= 0.05 || flags.has(ConditionFlags::WET)
    }
}

/// Wash a resident's soiled or wet garments at a home washer or neighborhood laundromat.
/// Restores garment cleanliness, clears `ConditionFlags::WET`, and boosts hygiene/morale.
pub fn wash_resident_garment(
    apparel: &mut ApparelWearState,
    needs: &mut NeedsPacked,
    flags: &mut ConditionFlags,
    tick: u64,
    has_water: bool,
) -> ResidentLaundryOutcome {
    if !has_water {
        return ResidentLaundryOutcome::NoWater;
    }
    if !apparel.washable(*flags) {
        return ResidentLaundryOutcome::NotSoiled;
    }
    let hygiene_gain = ((apparel.soil_01 * 24.0).round() as u8).clamp(4, 24);
    let morale_gain = ((apparel.soil_01 * 12.0).round() as u8).clamp(2, 12);
    apparel.wash_clean(tick);
    needs.hygiene = needs.hygiene.saturating_add(hygiene_gain).min(100);
    needs.morale = needs.morale.saturating_add(morale_gain).min(100);
    needs.stress = needs.stress.saturating_sub(4);
    flags.set(ConditionFlags::WET, false);
    ResidentLaundryOutcome::Washed {
        hygiene_gain,
        morale_gain,
        water_used: true,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaundryAction {
    SoiledCollected,
    WashStarted,
    WashPending { ready_in_ticks: u64 },
    WetCollected,
    DryStarted,
    DryPending { ready_in_ticks: u64 },
    DryCollected,
    Folded,
    NotAtFixture,
    WrongSite,
    CarryFull,
    SoiledEmpty,
    MachineOccupied,
    NoLoad,
    WrongStage { expected: LaundryLoadStage },
    FoldTableFull,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Cycle {
    Wash,
    Dry,
}

impl Cycle {
    fn duration(self) -> u64 {
        match self {
            Self::Wash => LAUNDRY_WASH_TICKS,
            Self::Dry => LAUNDRY_DRY_TICKS,
        }
    }

    fn input(self) -> LaundryLoadStage {
        match self {
            Self::Wash => LaundryLoadStage::Soiled,
            Self::Dry => LaundryLoadStage::Wet,
        }
    }

    fn output(self) -> LaundryLoadStage {
        match self {
            Self::Wash => LaundryLoadStage::Wet,
            Self::Dry => LaundryLoadStage::Dry,
        }
    }

    fn action_started(self) -> LaundryAction {
        match self {
            Self::Wash => LaundryAction::WashStarted,
            Self::Dry => LaundryAction::DryStarted,
        }
    }

    fn action_pending(self, ready_in_ticks: u64) -> LaundryAction {
        match self {
            Self::Wash => LaundryAction::WashPending { ready_in_ticks },
            Self::Dry => LaundryAction::DryPending { ready_in_ticks },
        }
    }

    fn action_collected(self) -> LaundryAction {
        match self {
            Self::Wash => LaundryAction::WetCollected,
            Self::Dry => LaundryAction::DryCollected,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RunningCycle {
    cycle: Cycle,
    started_at: u64,
}

impl RunningCycle {
    fn remaining(self, now: u64) -> u64 {
        self.cycle
            .duration()
            .saturating_sub(now.saturating_sub(self.started_at))
    }
}

#[derive(Clone, Copy, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct SiteEdits {
    folded: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    machine: Option<RunningCycle>,
}

#[derive(Default)]
pub(super) struct LaundryState {
    sites: BTreeMap<Point, SiteEdits>,
    pub(crate) carried: Option<LaundryLoad>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LaundrySnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sites: Vec<(Point, SiteEdits)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    carried: Option<LaundryLoad>,
}

impl LaundrySnapshot {
    pub(super) fn is_empty(&self) -> bool {
        self.sites.is_empty() && self.carried.is_none()
    }
}

impl LaundryState {
    pub(super) fn folded_units(&self) -> i64 {
        self.sites.values().map(|edit| i64::from(edit.folded)).sum()
    }

    pub(super) fn snapshot(&self) -> LaundrySnapshot {
        LaundrySnapshot {
            sites: self
                .sites
                .iter()
                .map(|(&site, &edit)| (site, edit))
                .collect(),
            carried: self.carried,
        }
    }

    fn restore(
        snapshot: LaundrySnapshot,
        now: u64,
        site_exists: impl Fn(Point) -> bool,
    ) -> Option<Self> {
        let mut sites = BTreeMap::new();
        for (site, edit) in snapshot.sites {
            let earliest = u64::from(edit.folded) * CYCLE_TICKS;
            if !site_exists(site)
                || edit == SiteEdits::default()
                || edit.folded > SOILED_CAPACITY
                || now < earliest
                || edit.machine.is_some_and(|machine| {
                    let wash = u64::from(machine.cycle == Cycle::Dry) * LAUNDRY_WASH_TICKS;
                    edit.folded == SOILED_CAPACITY
                        || machine.started_at > now
                        || machine.started_at < earliest + wash
                })
                || sites.insert(site, edit).is_some()
            {
                return None;
            }
        }
        if let Some(load) = snapshot.carried {
            let edit = sites.get(&load.site).copied().unwrap_or_default();
            let earliest = match load.stage {
                LaundryLoadStage::Soiled => 0,
                LaundryLoadStage::Wet => LAUNDRY_WASH_TICKS,
                LaundryLoadStage::Dry => CYCLE_TICKS,
            };
            if !site_exists(load.site)
                || edit.machine.is_some()
                || edit.folded == SOILED_CAPACITY
                || load.serial != edit.folded + 1
                || now < u64::from(edit.folded) * CYCLE_TICKS + earliest
            {
                return None;
            }
        }
        Some(Self {
            sites,
            carried: snapshot.carried,
        })
    }

    fn status(&self, site: Point, now: u64) -> LaundryStatus {
        let edit = self.sites.get(&site).copied().unwrap_or_default();
        let carried = self.carried.filter(|load| load.site == site);
        let machine = |cycle| {
            edit.machine
                .filter(|machine| machine.cycle == cycle)
                .map(|machine| LaundryMachineStatus {
                    serial: edit.folded + 1,
                    ready_in_ticks: machine.remaining(now),
                })
        };
        LaundryStatus {
            soiled: SOILED_CAPACITY
                - edit.folded
                - u8::from(carried.is_some() || edit.machine.is_some()),
            washer: machine(Cycle::Wash),
            dryer: machine(Cycle::Dry),
            folded: edit.folded,
            carried,
        }
    }

    fn install_edit(&mut self, site: Point, edit: SiteEdits) {
        if edit == SiteEdits::default() {
            self.sites.remove(&site);
        } else {
            self.sites.insert(site, edit);
        }
    }

    fn take_soiled(&mut self, site: Point, hands_occupied: bool) -> LaundryAction {
        if self.carried.is_some_and(|load| load.site != site) {
            return LaundryAction::WrongSite;
        }
        if self.carried.is_some() || hands_occupied {
            return LaundryAction::CarryFull;
        }
        let edit = self.sites.get(&site).copied().unwrap_or_default();
        if edit.machine.is_some() {
            return LaundryAction::MachineOccupied;
        }
        if edit.folded == SOILED_CAPACITY {
            return LaundryAction::SoiledEmpty;
        }
        self.carried = Some(LaundryLoad {
            site,
            serial: edit.folded + 1,
            stage: LaundryLoadStage::Soiled,
        });
        LaundryAction::SoiledCollected
    }

    fn run_machine(
        &mut self,
        site: Point,
        cycle: Cycle,
        now: u64,
        hands_occupied: bool,
    ) -> LaundryAction {
        let mut edit = self.sites.get(&site).copied().unwrap_or_default();
        let action = if let Some(load) = self.carried {
            if load.site != site {
                return LaundryAction::WrongSite;
            }
            if load.stage != cycle.input() {
                return LaundryAction::WrongStage {
                    expected: cycle.input(),
                };
            }
            self.carried = None;
            edit.machine = Some(RunningCycle {
                cycle,
                started_at: now,
            });
            cycle.action_started()
        } else {
            let Some(machine) = edit.machine.filter(|machine| machine.cycle == cycle) else {
                return LaundryAction::NoLoad;
            };
            let remaining = machine.remaining(now);
            if remaining > 0 {
                return cycle.action_pending(remaining);
            }
            if hands_occupied {
                return LaundryAction::CarryFull;
            }
            self.carried = Some(LaundryLoad {
                site,
                serial: edit.folded + 1,
                stage: cycle.output(),
            });
            edit.machine = None;
            cycle.action_collected()
        };
        self.install_edit(site, edit);
        action
    }

    fn foldable(&self, site: Point) -> Result<LaundryLoad, LaundryAction> {
        let load = self.carried.ok_or(LaundryAction::NoLoad)?;
        if load.site != site {
            return Err(LaundryAction::WrongSite);
        }
        if load.stage != LaundryLoadStage::Dry {
            return Err(LaundryAction::WrongStage {
                expected: LaundryLoadStage::Dry,
            });
        }
        Ok(load)
    }

    fn finish_fold(&mut self, load: LaundryLoad, deposited: bool) -> LaundryAction {
        if !deposited {
            return LaundryAction::FoldTableFull;
        }
        self.carried = None;
        self.sites.insert(
            load.site,
            SiteEdits {
                folded: load.serial,
                machine: None,
            },
        );
        LaundryAction::Folded
    }
}

impl Sandbox {
    fn laundry_plan(&self, site: Point) -> Option<&LaundryPlan> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        // Hall-hotel addresses are indexed by their ground-floor main entrances.
        let plan = region.hall_hotel_building_on(site, 0)?.laundry()?;
        (plan.site == site).then_some(plan)
    }

    /// The work contact must match the player's tile and signed floor.
    pub fn nearby_laundry_fixture(&self) -> Option<(Point, &LaundryFixture)> {
        if !self.at_service_fixture() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let at = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let plan = region
            .hall_hotel_building_on(at.point, at.level)?
            .laundry()?;
        let fixture = plan
            .fixtures
            .iter()
            .find(|fixture| fixture.approach == at)?;
        Some((plan.site, fixture))
    }

    pub fn operate_laundry(&mut self, site: Point, fixture: StoreyPosition) -> LaundryAction {
        let Some((id, contact)) = self.nearby_laundry_fixture() else {
            return LaundryAction::NotAtFixture;
        };
        if id != site {
            return LaundryAction::WrongSite;
        }
        if contact.at != fixture {
            return LaundryAction::NotAtFixture;
        }
        let approach = contact.approach;
        let kind = contact.kind;
        let now = self.inhabitant_tick();
        let hands_occupied =
            self.carried_postal_parcel().is_some() || self.carried_plant().is_some();
        match kind {
            LaundryFixtureKind::SoiledCart => self.laundry.take_soiled(site, hands_occupied),
            LaundryFixtureKind::Washer => {
                self.laundry
                    .run_machine(site, Cycle::Wash, now, hands_occupied)
            }
            LaundryFixtureKind::Dryer => {
                self.laundry
                    .run_machine(site, Cycle::Dry, now, hands_occupied)
            }
            LaundryFixtureKind::FoldTable => {
                let load = match self.laundry.foldable(site) {
                    Ok(load) => load,
                    Err(action) => return action,
                };
                let deposited = self.deposit_stock(site, fixture, approach, ItemKind::Cloth);
                self.laundry.finish_fold(load, deposited)
            }
        }
    }

    /// Unified laundry operation for both active protagonist and autonomous NPCs.
    pub fn operate_laundry_for(
        &mut self,
        agent: crate::agents::AgentId,
        site: Point,
        fixture: Point,
    ) -> LaundryAction {
        if self.is_active_protagonist(agent) {
            return self.operate_laundry(
                site,
                StoreyPosition {
                    point: fixture,
                    level: self.player_level(),
                },
            );
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return LaundryAction::NotAtFixture;
        };
        let stand = StoreyPosition {
            point: Point::new(k.pos_x, k.pos_y),
            level: k.level,
        };
        let Some(plan) = self.laundry_plan(site) else {
            return LaundryAction::WrongSite;
        };
        let Some(contact) = plan
            .fixtures
            .iter()
            .find(|f| f.at.point == fixture && f.approach == stand)
        else {
            return LaundryAction::NotAtFixture;
        };
        let approach = contact.approach;
        let kind = contact.kind;
        let f_pos = contact.at;
        let now = self.inhabitant_tick();
        let prev_carried = self.laundry.carried;
        let npc_carried = self.npc_custody.laundry_carried.remove(&agent);
        // Temporarily swap NPC carried load into the shared state machine for identical logic.
        self.laundry.carried = npc_carried;
        let action = match kind {
            LaundryFixtureKind::SoiledCart => {
                if prev_carried.is_some() {
                    LaundryAction::MachineOccupied
                } else {
                    self.laundry.take_soiled(site, false)
                }
            }
            LaundryFixtureKind::Washer => self.laundry.run_machine(site, Cycle::Wash, now, false),
            LaundryFixtureKind::Dryer => self.laundry.run_machine(site, Cycle::Dry, now, false),
            LaundryFixtureKind::FoldTable => match self.laundry.foldable(site) {
                Ok(load) => {
                    let deposited = self.deposit_stock(site, f_pos, approach, ItemKind::Cloth);
                    self.laundry.finish_fold(load, deposited)
                }
                Err(action) => action,
            },
        };
        if let Some(updated) = self.laundry.carried.take() {
            self.npc_custody.laundry_carried.insert(agent, updated);
        }
        self.laundry.carried = prev_carried;
        action
    }

    pub fn laundry_status(&self, site: Point) -> Option<LaundryStatus> {
        self.laundry_plan(site)?;
        Some(self.laundry.status(site, self.inhabitant_tick()))
    }

    pub fn carried_laundry_load(&self) -> Option<LaundryLoad> {
        self.laundry.carried
    }

    pub(super) fn restore_laundry(&mut self, snapshot: LaundrySnapshot, clock: u64) -> bool {
        let Some(laundry) =
            LaundryState::restore(snapshot, clock, |site| self.laundry_plan(site).is_some())
        else {
            return false;
        };
        self.laundry = laundry;
        true
    }

    /// Unified resident garment wash for player (`AgentId(0)`) and autonomous NPCs at home
    /// washers or laundromats (respecting live district water utility availability).
    pub fn wash_resident_garment(&mut self, agent: AgentId, site: Point) -> ResidentLaundryOutcome {
        if !self.agents.is_alive(agent) {
            return ResidentLaundryOutcome::UnknownAgent;
        }
        let has_water = self.building_has_water(site);
        let tick = self.inhabitant_tick();
        let mut apparel = self.agents.apparel_of(agent);
        let mut needs = self.agents.needs_of(agent);
        let mut flags = self.agents.conditions_of(agent);
        let outcome = wash_resident_garment(&mut apparel, &mut needs, &mut flags, tick, has_water);
        if matches!(outcome, ResidentLaundryOutcome::Washed { .. }) {
            self.agents.set_apparel(agent, apparel);
            self.agents.set_needs(agent, needs);
            self.agents.set_conditions(agent, flags);
            if let Some(drives) = self.agents.drives_mut_of(agent) {
                drives.set_flag(
                    CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED,
                    apparel.needs_laundry(),
                );
                drives.set_flag(
                    CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
                    apparel.needs_replacement(),
                );
                drives.comfort = drives.comfort.saturating_add(8).min(100);
            }
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use worldgen::{hall_hotel::HallHotelProgram, regional::RegionalWorld};

    const HOTEL: Point = Point::new(4, 8);
    const OTHER: Point = Point::new(8, 4);

    fn walk_in_room(world: &mut Sandbox, plan: &LaundryPlan, target: StoreyPosition) {
        let start = world.player();
        let mut parents = BTreeMap::from([(start, start)]);
        let mut open = VecDeque::from([start]);
        while let Some(point) = open.pop_front() {
            if point == target.point {
                let mut path = Vec::new();
                let mut next = point;
                while next != start {
                    path.push(next);
                    next = parents[&next];
                }
                for next in path.into_iter().rev() {
                    let current = world.player();
                    assert!(world.step(next.x - current.x, next.y - current.y));
                }
                return;
            }
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let next = Point::new(point.x + dx, point.y + dy);
                if plan.contains(StoreyPosition {
                    point: next,
                    level: target.level,
                }) && !parents.contains_key(&next)
                    && world.can_step_between(point, next)
                {
                    parents.insert(next, point);
                    open.push_back(next);
                }
            }
        }
        panic!("no workroom route to {target:?}");
    }

    #[test]
    fn fitted_workroom_reloads_a_timed_batch_and_accounts_for_its_inventory() {
        use LaundryAction::*;
        use LaundryFixtureKind::*;
        let region = RegionalWorld::new(42).unwrap();
        let plan = region
            .first_hall_hotel(HallHotelProgram::Compact32)
            .unwrap()
            .laundry()
            .unwrap()
            .clone();
        let cart = plan.fixture(SoiledCart).unwrap();
        let washer = plan.fixture(Washer).unwrap();
        let dryer = plan.fixture(Dryer).unwrap();
        let fold = plan.fixture(FoldTable).unwrap();
        let mut world = Sandbox::from_region_at(region, cart.approach.point).unwrap();
        assert_eq!(world.operate_laundry(plan.site, cart.at), SoiledCollected);
        walk_in_room(&mut world, &plan, washer.approach);
        assert_eq!(world.operate_laundry(plan.site, washer.at), WashStarted);
        let running = world.to_json().unwrap();
        world = world.restore_json(&running).unwrap();
        assert_eq!(world.to_json().unwrap(), running);
        for _ in 0..LAUNDRY_WASH_TICKS {
            world.advance_inhabitants();
        }
        assert_eq!(world.operate_laundry(plan.site, washer.at), WetCollected);
        walk_in_room(&mut world, &plan, dryer.approach);
        assert_eq!(world.operate_laundry(plan.site, dryer.at), DryStarted);
        for _ in 0..LAUNDRY_DRY_TICKS {
            world.advance_inhabitants();
        }
        assert_eq!(world.operate_laundry(plan.site, dryer.at), DryCollected);
        walk_in_room(&mut world, &plan, fold.approach);
        assert_eq!(world.operate_laundry(plan.site, fold.at), Folded);
        assert!(world.take_item(fold.at, ItemKind::Cloth));

        let packed = world.to_json().unwrap();
        assert_eq!(
            world.restore_json(&packed).unwrap().to_json().unwrap(),
            packed
        );
        let mut without_production = serde_json::from_str::<serde_json::Value>(&packed).unwrap();
        without_production
            .as_object_mut()
            .unwrap()
            .remove("laundry");
        assert!(matches!(
            world.restore_json(&without_production.to_string()),
            Err(crate::SaveError::InvalidStock)
        ));
    }

    fn round_trip(state: &mut LaundryState, clock: u64) {
        let saved = serde_json::to_string(&state.snapshot()).unwrap();
        *state = LaundryState::restore(serde_json::from_str(&saved).unwrap(), clock, |site| {
            matches!(site, HOTEL | OTHER)
        })
        .unwrap();
        assert_eq!(saved, serde_json::to_string(&state.snapshot()).unwrap());
    }

    #[test]
    fn finite_return_batch_keeps_serial_through_wash_dry_and_fold() {
        let mut state = LaundryState::default();
        for serial in 1..=SOILED_CAPACITY {
            let start = u64::from(serial - 1) * CYCLE_TICKS;
            assert_eq!(state.take_soiled(HOTEL, true), LaundryAction::CarryFull);
            assert_eq!(
                state.take_soiled(HOTEL, false),
                LaundryAction::SoiledCollected
            );
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Dry, start, false),
                LaundryAction::WrongStage {
                    expected: LaundryLoadStage::Wet
                }
            );
            round_trip(&mut state, start);
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Wash, start, false),
                LaundryAction::WashStarted
            );
            assert_eq!(state.status(HOTEL, start).washer.unwrap().serial, serial);
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Wash, start + 1, false),
                LaundryAction::WashPending {
                    ready_in_ticks: LAUNDRY_WASH_TICKS - 1
                }
            );
            assert_eq!(
                state.take_soiled(HOTEL, false),
                LaundryAction::MachineOccupied
            );
            round_trip(&mut state, start + 1);
            let wet = start + LAUNDRY_WASH_TICKS;
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Wash, wet, true),
                LaundryAction::CarryFull
            );
            assert_eq!(state.status(HOTEL, wet).washer.unwrap().serial, serial);
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Wash, wet, false),
                LaundryAction::WetCollected
            );
            assert_eq!(
                state.foldable(HOTEL),
                Err(LaundryAction::WrongStage {
                    expected: LaundryLoadStage::Dry
                })
            );
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Dry, wet, false),
                LaundryAction::DryStarted
            );
            round_trip(&mut state, wet);
            assert_eq!(state.status(HOTEL, wet).dryer.unwrap().serial, serial);
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Dry, wet + 1, false),
                LaundryAction::DryPending {
                    ready_in_ticks: LAUNDRY_DRY_TICKS - 1
                }
            );
            let dry = wet + LAUNDRY_DRY_TICKS;
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Dry, dry, true),
                LaundryAction::CarryFull
            );
            assert_eq!(state.status(HOTEL, dry).dryer.unwrap().serial, serial);
            assert_eq!(
                state.run_machine(HOTEL, Cycle::Dry, dry, false),
                LaundryAction::DryCollected
            );
            round_trip(&mut state, dry);
            let load = state.foldable(HOTEL).unwrap();
            assert_eq!(load.serial, serial);
            assert_eq!(load.stage, LaundryLoadStage::Dry);
            assert_eq!(state.finish_fold(load, false), LaundryAction::FoldTableFull);
            assert_eq!(state.carried, Some(load));
            assert_eq!(state.finish_fold(load, true), LaundryAction::Folded);
            let result = state.status(HOTEL, dry);
            assert_eq!(result.soiled + result.folded, SOILED_CAPACITY);
            assert_eq!(result.folded, serial);
            assert!(result.washer.is_none() && result.dryer.is_none() && result.carried.is_none());
            round_trip(&mut state, dry);
        }
        assert_eq!(state.take_soiled(HOTEL, false), LaundryAction::SoiledEmpty);
    }

    #[test]
    fn pending_machines_survive_a_visit_to_another_hotel() {
        let mut state = LaundryState::default();
        assert_eq!(
            state.take_soiled(HOTEL, false),
            LaundryAction::SoiledCollected
        );
        assert_eq!(state.take_soiled(OTHER, false), LaundryAction::WrongSite);
        assert_eq!(
            state.run_machine(OTHER, Cycle::Wash, 0, false),
            LaundryAction::WrongSite
        );
        assert_eq!(
            state.run_machine(HOTEL, Cycle::Wash, 0, false),
            LaundryAction::WashStarted
        );
        assert_eq!(
            state.take_soiled(OTHER, false),
            LaundryAction::SoiledCollected
        );
        round_trip(&mut state, 1);
        assert_eq!(
            state.run_machine(HOTEL, Cycle::Wash, LAUNDRY_WASH_TICKS, false),
            LaundryAction::WrongSite
        );
        assert_eq!(
            state.run_machine(OTHER, Cycle::Wash, LAUNDRY_WASH_TICKS, false),
            LaundryAction::WashStarted
        );
        assert_eq!(
            state.run_machine(HOTEL, Cycle::Wash, LAUNDRY_WASH_TICKS, false),
            LaundryAction::WetCollected
        );
        assert_eq!(
            state
                .status(OTHER, LAUNDRY_WASH_TICKS)
                .washer
                .unwrap()
                .ready_in_ticks,
            LAUNDRY_WASH_TICKS
        );
        assert_eq!(state.foldable(OTHER), Err(LaundryAction::WrongSite));
    }

    #[test]
    fn restore_rejects_invalid_sites_custody_and_clocks() {
        let load = LaundryLoad {
            site: HOTEL,
            serial: 1,
            stage: LaundryLoadStage::Dry,
        };
        let active = SiteEdits {
            folded: 0,
            machine: Some(RunningCycle {
                cycle: Cycle::Dry,
                started_at: LAUNDRY_WASH_TICKS,
            }),
        };
        let restore = |snapshot, now| LaundryState::restore(snapshot, now, |site| site == HOTEL);
        assert!(
            restore(
                LaundrySnapshot {
                    carried: Some(load),
                    ..Default::default()
                },
                CYCLE_TICKS - 1,
            )
            .is_none()
        );
        assert!(
            restore(
                LaundrySnapshot {
                    carried: Some(LaundryLoad {
                        site: OTHER,
                        ..load
                    }),
                    ..Default::default()
                },
                CYCLE_TICKS,
            )
            .is_none()
        );
        assert!(
            restore(
                LaundrySnapshot {
                    sites: vec![(HOTEL, active)],
                    carried: Some(load)
                },
                CYCLE_TICKS,
            )
            .is_none()
        );
        assert!(
            restore(
                LaundrySnapshot {
                    sites: vec![(HOTEL, active), (HOTEL, active)],
                    carried: None
                },
                CYCLE_TICKS,
            )
            .is_none()
        );
        assert!(
            restore(
                LaundrySnapshot {
                    sites: vec![(HOTEL, active)],
                    carried: None
                },
                LAUNDRY_WASH_TICKS - 1,
            )
            .is_none()
        );
        assert!(
            restore(
                LaundrySnapshot {
                    sites: vec![(
                        HOTEL,
                        SiteEdits {
                            folded: 2,
                            machine: None
                        }
                    )],
                    carried: None
                },
                CYCLE_TICKS,
            )
            .is_none()
        );
        assert!(
            restore(LaundrySnapshot::default(), 0)
                .unwrap()
                .snapshot()
                .is_empty()
        );
    }

    #[test]
    fn resident_laundry_wash_cleans_soiled_garments_respects_water_outage_and_clears_wet() {
        let mut apparel = ApparelWearState {
            wear_01: 0.20,
            soil_01: 0.80,
            has_winter_coat: true,
            has_rain_gear: false,
            last_wash_tick: 0,
        };
        let mut needs = NeedsPacked {
            hygiene: 55,
            morale: 60,
            stress: 30,
            ..NeedsPacked::default()
        };
        let mut flags = ConditionFlags(ConditionFlags::WET);

        // Water outage blocks wash cleanly without resetting soil.
        assert_eq!(
            wash_resident_garment(&mut apparel, &mut needs, &mut flags, 300, false),
            ResidentLaundryOutcome::NoWater
        );
        assert!(apparel.soil_01 >= 0.79);
        assert!(flags.has(ConditionFlags::WET));

        // With water online, garments wash clean, WET clears, hygiene & morale rise.
        let res = wash_resident_garment(&mut apparel, &mut needs, &mut flags, 300, true);
        assert!(matches!(
            res,
            ResidentLaundryOutcome::Washed {
                hygiene_gain,
                morale_gain,
                water_used: true
            } if hygiene_gain >= 16 && morale_gain >= 8
        ));
        assert_eq!(apparel.soil_01, 0.0);
        assert_eq!(apparel.last_wash_tick, 300);
        assert!(!flags.has(ConditionFlags::WET));
        assert!(needs.hygiene > 55);
        assert!(needs.morale > 60);

        // Already clean dry clothes skip washing.
        assert_eq!(
            wash_resident_garment(&mut apparel, &mut needs, &mut flags, 301, true),
            ResidentLaundryOutcome::NotSoiled
        );

        // Sandbox integration for player AgentId(0) respects district water utility!
        let mut world = Sandbox::new(42);
        let site = world.player();
        let player = world.agents.ensure_player_slot_zero(site.x, site.y, 0);
        world.agents.set_apparel(
            player,
            ApparelWearState {
                soil_01: 0.75,
                ..ApparelWearState::default()
            },
        );
        world.set_district_water(Some(site), false);
        assert_eq!(
            world.wash_resident_garment(player, site),
            ResidentLaundryOutcome::NoWater
        );
        world.set_district_water(Some(site), true);
        assert!(matches!(
            world.wash_resident_garment(player, site),
            ResidentLaundryOutcome::Washed { .. }
        ));
        assert_eq!(world.agents.apparel_of(player).soil_01, 0.0);
        assert!(
            !world
                .agents
                .drives_of(player)
                .has_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED)
        );
    }
}
