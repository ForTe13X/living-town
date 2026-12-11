//! Timed rubble reclamation and precast casting at adjoining road-served yards.

mod haul;

#[cfg(test)]
mod tests;

use crate::{Sandbox, WorldSource};
pub use haul::ConstructionShipment;
use haul::Haul;
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{ConstructionKind, ConstructionPair, ConstructionYard, GrainStation, RegionalWorld},
};

const RUBBLE: u16 = 4;
const AGGREGATE: u16 = 3;
const KERBS: u16 = 2;
const CRUSH_TICKS: u64 = 12;
const MIX_TICKS: u64 = 6;
const CURE_TICKS: u64 = 18;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructionStation {
    Intake,
    Process,
    Output,
    Auxiliary,
    Curing,
}

impl ConstructionStation {
    const ALL: [Self; 5] = [
        Self::Intake,
        Self::Process,
        Self::Output,
        Self::Auxiliary,
        Self::Curing,
    ];

    fn signed(self, yard: &ConstructionYard) -> Option<GrainStation> {
        Some(match self {
            Self::Intake => yard.intake,
            Self::Process => yard.machine,
            Self::Output => yard.output,
            Self::Auxiliary => yard.auxiliary,
            Self::Curing => return yard.curing,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructionAction {
    Inspected,
    CrushStarted,
    CastStarted,
    Running,
    InputEmpty,
    AuxiliaryEmpty,
    OutputFull,
    CureReady,
    Demoulded,
    NotReady,
    NotAtStation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionCycle {
    pub started: u64,
    pub due: u64,
}

impl ConstructionCycle {
    fn new(started: u64) -> Option<Self> {
        Some(Self {
            started,
            due: started.checked_add(CRUSH_TICKS)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionCast {
    pub started: u64,
    pub mixed: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructionCastPhase {
    Mixing,
    Curing,
    Ready,
}

impl ConstructionCast {
    fn new(started: u64) -> Option<Self> {
        let mixed = started.checked_add(MIX_TICKS)?;
        Some(Self {
            started,
            mixed,
            due: mixed.checked_add(CURE_TICKS)?,
        })
    }

    fn phase(self, tick: u64) -> ConstructionCastPhase {
        if tick < self.mixed {
            ConstructionCastPhase::Mixing
        } else if tick < self.due {
            ConstructionCastPhase::Curing
        } else {
            ConstructionCastPhase::Ready
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ConstructionStatus {
    pub id: Point,
    pub reclamation: Point,
    pub precast: Point,
    pub rubble: u16,
    pub graded_aggregate: u16,
    pub fines: u16,
    pub aggregate_received: u16,
    pub aggregate: u16,
    pub allotments: u16,
    pub kerbs: u16,
    pub crush_batches: u16,
    pub cast_batches: u16,
    pub crush: Option<ConstructionCycle>,
    pub cast: Option<ConstructionCast>,
    pub cast_phase: Option<ConstructionCastPhase>,
    pub shipment: Option<ConstructionShipment>,
    pub truck: Option<Point>,
    pub returning: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConstructionLedger {
    pub(crate) id: Point,
    crush_batches: u16,
    cast_batches: u16,
    aggregate_received: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crush: Option<ConstructionCycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cast: Option<ConstructionCast>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shipment: Option<ConstructionShipment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unloaded: Option<u64>,
}

impl ConstructionLedger {
    fn new(id: Point) -> Self {
        Self {
            id,
            crush_batches: 0,
            cast_batches: 0,
            aggregate_received: 0,
            crush: None,
            cast: None,
            shipment: None,
            unloaded: None,
        }
    }

    fn rubble(self, pair: &ConstructionPair) -> u16 {
        pair.reclamation.intake.capacity
            - RUBBLE * (self.crush_batches + u16::from(self.crush.is_some()))
    }

    fn graded(self) -> u16 {
        AGGREGATE * self.crush_batches - self.aggregate_received - self.in_transit()
    }

    fn in_transit(self) -> u16 {
        self.shipment.map_or(0, |load| load.quantity)
    }

    fn cast_inputs(self) -> u16 {
        self.cast_batches + u16::from(self.cast.is_some())
    }

    fn aggregate(self) -> u16 {
        self.aggregate_received - AGGREGATE * self.cast_inputs()
    }

    fn allotments(self, pair: &ConstructionPair) -> u16 {
        pair.precast.auxiliary.capacity - self.cast_inputs()
    }

    fn start_crush(&mut self, pair: &ConstructionPair, tick: u64) -> ConstructionAction {
        if self.crush.is_some() {
            return ConstructionAction::Running;
        }
        if self.rubble(pair) < RUBBLE {
            return ConstructionAction::InputEmpty;
        }
        if pair.reclamation.output.capacity - self.graded() < AGGREGATE
            || self.crush_batches >= pair.reclamation.auxiliary.capacity
        {
            return ConstructionAction::OutputFull;
        }
        let Some(cycle) = ConstructionCycle::new(tick) else {
            return ConstructionAction::NotReady;
        };
        self.crush = Some(cycle);
        ConstructionAction::CrushStarted
    }

    fn start_cast(&mut self, pair: &ConstructionPair, tick: u64) -> ConstructionAction {
        if let Some(cast) = self.cast {
            return if cast.phase(tick) == ConstructionCastPhase::Ready {
                ConstructionAction::CureReady
            } else {
                ConstructionAction::Running
            };
        }
        if self.aggregate() < AGGREGATE {
            return ConstructionAction::InputEmpty;
        }
        if self.allotments(pair) == 0 {
            return ConstructionAction::AuxiliaryEmpty;
        }
        if pair.precast.output.capacity - KERBS * self.cast_batches < KERBS {
            return ConstructionAction::OutputFull;
        }
        let Some(cast) = ConstructionCast::new(tick) else {
            return ConstructionAction::NotReady;
        };
        self.cast = Some(cast);
        ConstructionAction::CastStarted
    }

    fn demould(&mut self, tick: u64) -> ConstructionAction {
        if !self
            .cast
            .is_some_and(|cast| cast.phase(tick) == ConstructionCastPhase::Ready)
        {
            return ConstructionAction::NotReady;
        }
        self.cast = None;
        self.cast_batches += 1;
        ConstructionAction::Demoulded
    }

    fn advance(&mut self, pair: &ConstructionPair, haul: Haul<'_>, tick: u64) {
        if self.crush.is_some_and(|cycle| cycle.due == tick) {
            self.crush = None;
            self.crush_batches += 1;
        }
        if self
            .unloaded
            .is_some_and(|unloaded| haul.exit_tick(unloaded) == tick)
        {
            self.unloaded = None;
        }
        if let Some(load) = self.shipment.filter(|load| load.due == tick) {
            self.shipment = None;
            self.aggregate_received += load.quantity;
            self.unloaded = Some(tick);
        }
        if self.shipment.is_none()
            && self.unloaded.is_none()
            && self.graded() >= AGGREGATE
            && pair.precast.intake.capacity - self.aggregate() >= AGGREGATE
        {
            self.shipment = ConstructionShipment::new(haul, tick);
        }
    }

    fn next_event(self, haul: Haul<'_>, tick: u64) -> Option<u64> {
        self.crush
            .map(|cycle| cycle.due)
            .into_iter()
            .chain(self.shipment.map(|load| load.due))
            .chain(self.unloaded.map(|unloaded| haul.exit_tick(unloaded)))
            .filter(|&next| next > tick)
            .min()
    }

    pub(crate) fn valid(self, pair: &ConstructionPair, clock: u64) -> bool {
        let Some(haul) = Haul::new(pair) else {
            return false;
        };
        let crushed = u32::from(self.crush_batches);
        let crush_reserved = u32::from(self.crush.is_some());
        let cast = u32::from(self.cast_batches) + u32::from(self.cast.is_some());
        let aggregate = u32::from(AGGREGATE);
        let received = u32::from(self.aggregate_received);
        let in_transit = u32::from(self.in_transit());
        let graded = aggregate * crushed;
        let lots = u64::from(self.aggregate_received / AGGREGATE);
        let crushed_by = u64::from(crushed) * CRUSH_TICKS;
        let cast_by = haul
            .min_receipt(1)
            .saturating_add(u64::from(self.cast_batches) * (MIX_TICKS + CURE_TICKS));
        self.id == pair.reclamation.id
            && self != Self::new(self.id)
            && crushed_by <= clock
            && (crushed + crush_reserved) * u32::from(RUBBLE)
                <= u32::from(pair.reclamation.intake.capacity)
            && crushed + crush_reserved <= u32::from(pair.reclamation.auxiliary.capacity)
            && received.is_multiple_of(aggregate)
            && received + in_transit <= graded
            && graded - received - in_transit + crush_reserved * aggregate
                <= u32::from(pair.reclamation.output.capacity)
            && cast * aggregate <= received
            && received - cast * aggregate + in_transit <= u32::from(pair.precast.intake.capacity)
            && cast <= u32::from(pair.precast.auxiliary.capacity)
            && cast * u32::from(KERBS) <= u32::from(pair.precast.output.capacity)
            && haul.min_receipt(lots) <= clock
            && (self.cast_batches == 0 || cast_by <= clock)
            && self.crush.is_none_or(|cycle| {
                crushed_by <= cycle.started
                    && cycle.started <= clock
                    && clock < cycle.due
                    && ConstructionCycle::new(cycle.started) == Some(cycle)
            })
            && self.cast.is_none_or(|batch| {
                cast_by.max(haul.min_receipt(u64::from(cast))) <= batch.started
                    && batch.started <= clock
                    && ConstructionCast::new(batch.started) == Some(batch)
            })
            && self.shipment.is_none_or(|load| {
                load.departed >= haul.min_departure(lots)
                    && load.departed <= clock
                    && clock < load.due
                    && ConstructionShipment::new(haul, load.departed) == Some(load)
            })
            && self.unloaded.is_none_or(|tick| {
                self.shipment.is_none()
                    && lots > 0
                    && haul.min_receipt(lots) <= tick
                    && tick <= clock
                    && clock < haul.exit_tick(tick)
            })
    }
}

impl Sandbox {
    pub(crate) fn construction_pair(&self, yard: Point) -> Option<&ConstructionPair> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.construction_pair(yard)
    }

    /// The exact signed construction contact at the player's current ground position.
    pub fn nearby_construction_station(&self) -> Option<(Point, ConstructionStation)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let (_, yard, _) = region.construction_at(self.player())?;
        ConstructionStation::ALL
            .into_iter()
            .find(|&station| {
                station
                    .signed(yard)
                    .is_some_and(|fit| fit.stand == self.player())
            })
            .map(|station| (yard.id, station))
    }

    pub fn construction_status(&self, id: Point) -> Option<ConstructionStatus> {
        let pair = self.construction_pair(id)?;
        let state = self
            .stock
            .construction
            .get(&pair.reclamation.id)
            .copied()
            .unwrap_or_else(|| ConstructionLedger::new(pair.reclamation.id));
        let tick = self.inhabitant_tick();
        let haul = Haul::new(pair)?;
        Some(ConstructionStatus {
            id,
            reclamation: pair.reclamation.id,
            precast: pair.precast.id,
            rubble: state.rubble(pair),
            graded_aggregate: state.graded(),
            fines: state.crush_batches,
            aggregate_received: state.aggregate_received,
            aggregate: state.aggregate(),
            allotments: state.allotments(pair),
            kerbs: KERBS * state.cast_batches,
            crush_batches: state.crush_batches,
            cast_batches: state.cast_batches,
            crush: state.crush,
            cast: state.cast,
            cast_phase: state.cast.map(|cast| cast.phase(tick)),
            shipment: state.shipment,
            truck: state
                .shipment
                .and_then(|load| haul.loaded_truck(load, tick))
                .or_else(|| haul.returning_truck(state.unloaded?, tick)),
            returning: state.unloaded.is_some(),
        })
    }

    /// Start a batch at its controls or demould a cured cast at the dispatch pallet.
    pub fn operate_construction(
        &mut self,
        id: Point,
        station: ConstructionStation,
    ) -> ConstructionAction {
        if self.nearby_construction_station() != Some((id, station)) {
            return ConstructionAction::NotAtStation;
        }
        let Some(pair) = self.construction_pair(id) else {
            return ConstructionAction::NotAtStation;
        };
        let key = pair.reclamation.id;
        let mut state = self
            .stock
            .construction
            .get(&key)
            .copied()
            .unwrap_or_else(|| ConstructionLedger::new(key));
        let tick = self.inhabitant_tick();
        let kind = if id == key {
            ConstructionKind::Reclamation
        } else {
            ConstructionKind::Precast
        };
        let action = match (kind, station) {
            (ConstructionKind::Reclamation, ConstructionStation::Process) => {
                state.start_crush(pair, tick)
            }
            (ConstructionKind::Precast, ConstructionStation::Process) => {
                state.start_cast(pair, tick)
            }
            (ConstructionKind::Precast, ConstructionStation::Output) => state.demould(tick),
            _ => ConstructionAction::Inspected,
        };
        if matches!(
            action,
            ConstructionAction::CrushStarted
                | ConstructionAction::CastStarted
                | ConstructionAction::Demoulded
        ) {
            self.stock.construction.insert(key, state);
        }
        action
    }

    pub(crate) fn advance_construction_since(
        &mut self,
        region: &RegionalWorld,
        first: u64,
        clock: u64,
    ) {
        for state in self.stock.construction.values_mut() {
            let Some(pair) = region.construction_pair(state.id) else {
                continue;
            };
            let Some(haul) = Haul::new(pair) else {
                continue;
            };
            let mut tick = first;
            while tick <= clock {
                state.advance(pair, haul, tick);
                let Some(next) = state.next_event(haul, tick) else {
                    break;
                };
                tick = next;
            }
        }
    }
}
