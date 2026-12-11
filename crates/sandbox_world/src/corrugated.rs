//! Finite corrugated conversion, hauls, and packing at a linked preserves works.

use crate::{Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{CorrugatedLink, GrainStation, RegionalWorld},
};

#[cfg(test)]
mod tests;

const SHEETS: u16 = 4;
const CARTONS: u16 = 3;
const LINE_TICKS: u64 = 10;
const METRES_PER_TICK: u64 = 2;
const HANDOFF_TICKS: u64 = 2;
pub(crate) const PRESERVES_PER_CASE: u16 = 2;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrugatedStation {
    Intake,
    Line,
    Dispatch,
    Trim,
    Receiver,
    Packing,
}

impl CorrugatedStation {
    const ALL: [Self; 6] = [
        Self::Intake,
        Self::Line,
        Self::Dispatch,
        Self::Trim,
        Self::Receiver,
        Self::Packing,
    ];

    fn signed(self, link: &CorrugatedLink) -> GrainStation {
        match self {
            Self::Intake => link.intake,
            Self::Line => link.line,
            Self::Dispatch => link.dispatch,
            Self::Trim => link.trim,
            Self::Receiver => link.receiver,
            Self::Packing => link.packing,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrugatedAction {
    Inspected,
    Started,
    Running,
    NoSheets,
    OutputFull,
    NoDelivery,
    HandsFull,
    PickedUp,
    NeedCase,
    NeedPreserves,
    Packed,
    NotAtStation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrugatedCycle {
    pub started: u64,
    pub due: u64,
}

impl CorrugatedCycle {
    fn new(started: u64) -> Option<Self> {
        Some(Self {
            started,
            due: started.checked_add(LINE_TICKS)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrugatedShipment {
    pub quantity: u16,
    pub departed: u64,
    pub due: u64,
}

impl CorrugatedShipment {
    fn new(route: &[Point], departed: u64) -> Option<Self> {
        let due = departed.checked_add(delivery_ticks(route))?;
        due.checked_add(return_ticks(route))?;
        Some(Self {
            quantity: CARTONS,
            departed,
            due,
        })
    }
}

fn drive_ticks(route: &[Point]) -> u64 {
    (route.len().saturating_sub(1) as u64).div_ceil(METRES_PER_TICK)
}

fn delivery_ticks(route: &[Point]) -> u64 {
    drive_ticks(route) + 2 * HANDOFF_TICKS
}

fn return_ticks(route: &[Point]) -> u64 {
    drive_ticks(route) + 1
}

fn vehicle_tile(route: &[Point], ticks: u64, returning: bool) -> Option<Point> {
    let last = route.len().checked_sub(1)?;
    let travel = ticks.saturating_mul(METRES_PER_TICK).min(last as u64) as usize;
    let index = if returning { last - travel } else { travel };
    route.get(index).copied()
}

fn earliest_departure(route: &[Point], completed_trips: u64) -> u64 {
    LINE_TICKS
        .saturating_add(completed_trips.saturating_mul(delivery_ticks(route) + return_ticks(route)))
}

fn earliest_receipt(route: &[Point], lots: u64) -> u64 {
    lots.checked_sub(1).map_or(0, |prior| {
        earliest_departure(route, prior).saturating_add(delivery_ticks(route))
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct CorrugatedStatus {
    pub converter: Point,
    pub factory: Point,
    pub sheets: u16,
    pub flat_cases: u16,
    pub trim: u16,
    pub converted_batches: u16,
    pub available_cases: u16,
    pub received_cases: u16,
    pub hand_case: bool,
    pub packed_cases: u16,
    pub consumed_preserves: u32,
    pub cycle: Option<CorrugatedCycle>,
    pub shipment: Option<CorrugatedShipment>,
    pub truck: Option<Point>,
    pub returning: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CorrugatedLedger {
    pub(crate) converter: Point,
    converted_batches: u16,
    received_cases: u16,
    pub(crate) packed_cases: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    hand_case: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cycle: Option<CorrugatedCycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shipment: Option<CorrugatedShipment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unloaded: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) retail: Option<crate::preserves_market::RetailCases>,
}

impl CorrugatedLedger {
    fn new(converter: Point) -> Self {
        Self {
            converter,
            converted_batches: 0,
            received_cases: 0,
            packed_cases: 0,
            hand_case: false,
            cycle: None,
            shipment: None,
            unloaded: None,
            retail: None,
        }
    }

    fn sheets(self, link: &CorrugatedLink) -> u16 {
        link.intake.capacity - SHEETS * (self.converted_batches + u16::from(self.cycle.is_some()))
    }

    fn flat_cases(self) -> u16 {
        CARTONS * self.converted_batches - self.received_cases - self.in_transit()
    }

    fn in_transit(self) -> u16 {
        self.shipment.map_or(0, |load| load.quantity)
    }

    fn available_cases(self) -> u16 {
        self.received_cases - self.packed_cases - u16::from(self.hand_case)
    }

    pub(crate) fn hand_case(self) -> bool {
        self.hand_case
    }

    pub(crate) fn consumed_preserves(self) -> u32 {
        u32::from(self.packed_cases) * u32::from(PRESERVES_PER_CASE)
    }

    pub(crate) fn sealed_preserves(self) -> u32 {
        self.consumed_preserves()
            - u32::from(self.retail.map_or(0, |retail| retail.stocked_cases()))
                * u32::from(PRESERVES_PER_CASE)
    }

    pub(crate) fn on_pallet(self) -> Option<u16> {
        self.packed_cases
            .checked_sub(self.retail.map_or(0, |retail| retail.dispatched_cases()))
    }

    fn start(&mut self, link: &CorrugatedLink, tick: u64) -> CorrugatedAction {
        if self.cycle.is_some() {
            return CorrugatedAction::Running;
        }
        if self.sheets(link) < SHEETS {
            return CorrugatedAction::NoSheets;
        }
        if link.dispatch.capacity - self.flat_cases() < CARTONS
            || self.converted_batches >= link.trim.capacity
        {
            return CorrugatedAction::OutputFull;
        }
        let Some(cycle) = CorrugatedCycle::new(tick) else {
            return CorrugatedAction::OutputFull;
        };
        self.cycle = Some(cycle);
        CorrugatedAction::Started
    }

    fn advance(&mut self, link: &CorrugatedLink, tick: u64) {
        let route = &link.truck_route;
        if self.cycle.is_some_and(|cycle| cycle.due == tick) {
            self.cycle = None;
            self.converted_batches += 1;
        }
        if self
            .unloaded
            .is_some_and(|unloaded| unloaded.saturating_add(return_ticks(route)) == tick)
        {
            self.unloaded = None;
        }
        if let Some(load) = self.shipment.filter(|load| load.due == tick) {
            self.shipment = None;
            self.received_cases += load.quantity;
            self.unloaded = Some(tick);
        }
        if self.shipment.is_none()
            && self.unloaded.is_none()
            && self.flat_cases() >= CARTONS
            && link.receiver.capacity - self.available_cases() >= CARTONS
        {
            self.shipment = CorrugatedShipment::new(route, tick);
        }
    }

    fn next_event(self, route: &[Point], tick: u64) -> Option<u64> {
        self.cycle
            .map(|cycle| cycle.due)
            .into_iter()
            .chain(self.shipment.map(|load| load.due))
            .chain(
                self.unloaded
                    .map(|unloaded| unloaded.saturating_add(return_ticks(route))),
            )
            .filter(|&next| next > tick)
            .min()
    }

    pub(crate) fn valid(self, link: &CorrugatedLink, clock: u64) -> bool {
        let route = &link.truck_route;
        let converted = u32::from(self.converted_batches);
        let reserved = u32::from(self.cycle.is_some());
        let produced = converted * u32::from(CARTONS);
        let delivered = u32::from(self.received_cases);
        let used = u32::from(self.packed_cases) + u32::from(self.hand_case);
        let transit = u32::from(self.in_transit());
        let minimum_tick = u64::from(converted) * LINE_TICKS;
        let trips = u64::from(self.received_cases / CARTONS);
        route.len() >= 2
            && self.converter == link.converter
            && self != Self::new(link.converter)
            && minimum_tick <= clock
            && (converted + reserved) * u32::from(SHEETS) <= u32::from(link.intake.capacity)
            && converted + reserved <= u32::from(link.trim.capacity)
            && delivered.is_multiple_of(u32::from(CARTONS))
            && delivered + transit <= produced
            && produced - delivered - transit + reserved * u32::from(CARTONS)
                <= u32::from(link.dispatch.capacity)
            && used <= delivered
            && delivered - used + transit <= u32::from(link.receiver.capacity)
            && self
                .on_pallet()
                .is_some_and(|count| count <= link.packing.capacity)
            && earliest_receipt(route, trips) <= clock
            && self.cycle.is_none_or(|cycle| {
                minimum_tick <= cycle.started
                    && cycle.started <= clock
                    && clock < cycle.due
                    && CorrugatedCycle::new(cycle.started) == Some(cycle)
            })
            && self.shipment.is_none_or(|load| {
                earliest_departure(route, trips) <= load.departed
                    && load.departed <= clock
                    && clock < load.due
                    && CorrugatedShipment::new(route, load.departed) == Some(load)
            })
            && self.unloaded.is_none_or(|tick| {
                self.shipment.is_none()
                    && trips > 0
                    && earliest_receipt(route, trips) <= tick
                    && tick <= clock
                    && clock < tick.saturating_add(return_ticks(route))
            })
    }
}

impl Sandbox {
    pub(crate) fn corrugated_link(&self, id: Point) -> Option<&CorrugatedLink> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.corrugated_link(id)
    }

    /// The converter key of the actual delivered carton in the player's hands.
    pub fn carried_corrugated_case(&self) -> Option<Point> {
        self.stock
            .corrugated
            .values()
            .find(|state| state.hand_case)
            .map(|state| state.converter)
    }

    /// The exact signed contact at the player's current ground position.
    /// All contacts use the converter's key, including the receiving works.
    pub fn nearby_corrugated_station(&self) -> Option<(Point, CorrugatedStation)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let here = self.player();
        region.corrugated_links().find_map(|link| {
            CorrugatedStation::ALL
                .into_iter()
                .find(|&station| station.signed(link).stand == here)
                .map(|station| (link.converter, station))
        })
    }

    /// Stock, hand custody, and the carrier for this converter or receiving works.
    pub fn corrugated_status(&self, id: Point) -> Option<CorrugatedStatus> {
        let link = self.corrugated_link(id)?;
        let state = self
            .stock
            .corrugated
            .get(&link.converter)
            .copied()
            .unwrap_or_else(|| CorrugatedLedger::new(link.converter));
        let tick = self.inhabitant_tick();
        let route = &link.truck_route;
        let truck = state
            .shipment
            .and_then(|load| {
                let duration = tick
                    .checked_sub(load.departed)?
                    .saturating_sub(HANDOFF_TICKS);
                vehicle_tile(route, duration, false)
            })
            .or_else(|| vehicle_tile(route, tick.checked_sub(state.unloaded?)?, true));
        Some(CorrugatedStatus {
            converter: link.converter,
            factory: link.factory,
            sheets: state.sheets(link),
            flat_cases: state.flat_cases(),
            trim: state.converted_batches,
            converted_batches: state.converted_batches,
            available_cases: state.available_cases(),
            received_cases: state.received_cases,
            hand_case: state.hand_case,
            packed_cases: state.packed_cases,
            consumed_preserves: state.consumed_preserves(),
            cycle: state.cycle,
            shipment: state.shipment,
            truck,
            returning: state.unloaded.is_some(),
        })
    }

    /// Start the line, pick up a delivered carton, or use it to pack real jars.
    pub fn operate_corrugated(
        &mut self,
        id: Point,
        station: CorrugatedStation,
    ) -> CorrugatedAction {
        if self.nearby_corrugated_station() != Some((id, station)) {
            return CorrugatedAction::NotAtStation;
        }
        let Some(link) = self.corrugated_link(id) else {
            return CorrugatedAction::NotAtStation;
        };
        let mut state = self
            .stock
            .corrugated
            .get(&id)
            .copied()
            .unwrap_or_else(|| CorrugatedLedger::new(id));
        let action = match station {
            CorrugatedStation::Line => state.start(link, self.inhabitant_tick()),
            CorrugatedStation::Receiver => {
                if self.carried_corrugated_case().is_some()
                    || self.carried_preserves_market().is_some()
                {
                    return CorrugatedAction::HandsFull;
                }
                if state.available_cases() == 0 {
                    return CorrugatedAction::NoDelivery;
                }
                state.hand_case = true;
                CorrugatedAction::PickedUp
            }
            CorrugatedStation::Packing => {
                if !state.hand_case {
                    return CorrugatedAction::NeedCase;
                }
                if state
                    .on_pallet()
                    .is_none_or(|count| count >= link.packing.capacity)
                {
                    return CorrugatedAction::OutputFull;
                }
                let (factory, shelf) = (link.factory, link.preserves);
                if !self.use_preserves_for_packing(factory, shelf) {
                    return CorrugatedAction::NeedPreserves;
                }
                state.hand_case = false;
                state.packed_cases += 1;
                CorrugatedAction::Packed
            }
            _ => return CorrugatedAction::Inspected,
        };
        if matches!(
            action,
            CorrugatedAction::Started | CorrugatedAction::PickedUp | CorrugatedAction::Packed
        ) {
            self.stock.corrugated.insert(id, state);
        }
        action
    }

    pub(crate) fn advance_corrugated_since(
        &mut self,
        region: &RegionalWorld,
        first: u64,
        clock: u64,
    ) {
        for state in self.stock.corrugated.values_mut() {
            let Some(link) = region.corrugated_link(state.converter) else {
                continue;
            };
            let mut tick = first;
            while tick <= clock {
                state.advance(link, tick);
                let Some(next) = state.next_event(&link.truck_route, tick) else {
                    break;
                };
                tick = next;
            }
        }
    }
}
