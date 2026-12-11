//! Custody of a sealed preserves case from the factory to the public sales shelf.
mod carrier;
#[cfg(test)]
mod tests;
pub use carrier::{PreservesMarketCarrier, PreservesMarketPhase, PreservesMarketUnloader};

use self::carrier::Trip;
use crate::{
    Sandbox, WorldSource,
    corrugated::CorrugatedLedger,
    stock::{ItemKind, Stock},
};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{PreservesMarket, RegionalWorld},
    storeys::StoreyPosition,
};

pub(crate) const SALES_CAPACITY: u16 = PreservesMarket::SHELF_CAPACITY;
const RECEIVING_CAPACITY: u16 = PreservesMarket::CASE_CAPACITY;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreservesMarketStation {
    Dispatch,
    Receiver,
    Sales,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreservesMarketHeld {
    SealedCase,
    JarTray,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreservesMarketAction {
    Dispatched,
    PickedUp,
    Unpacked,
    Stocked,
    NoCase,
    ReceiverFull,
    CarrierBusy,
    NoDelivery,
    HandsFull,
    NeedTray,
    ShelfFull,
    NotAtStation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PreservesMarketStatus {
    pub converter: Point,
    pub factory: Point,
    pub grocer: Point,
    pub packed_cases: u16,
    pub on_pallet: u16,
    pub received_cases: u16,
    pub sealed_receiver: u16,
    pub outbound_cases: u16,
    pub opened_cases: u16,
    pub stocked_cases: u16,
    pub held: Option<PreservesMarketHeld>,
    pub shelf_jars: u16,
    pub carrier: Option<PreservesMarketCarrier>,
}

/// Released jars enter the regular stock ledger. A held tray still owns its
/// two jars here until the entire tray can be credited to the sales shelf.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetailCases {
    received: u16,
    stocked: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    held: Option<PreservesMarketHeld>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trip: Option<Trip>,
}

impl RetailCases {
    pub(crate) fn dispatched_cases(self) -> u16 {
        self.received.saturating_add(u16::from(self.outbound()))
    }

    pub(crate) fn stocked_cases(self) -> u16 {
        self.stocked
    }

    pub(crate) fn held(self) -> Option<PreservesMarketHeld> {
        self.held
    }

    fn outbound(self) -> bool {
        self.trip.is_some_and(Trip::cargo_pending)
    }

    fn at_receiver(self) -> Option<u16> {
        self.received
            .checked_sub(self.stocked)?
            .checked_sub(u16::from(self.held.is_some()))
    }

    fn opened(self) -> u16 {
        self.stocked + u16::from(self.held == Some(PreservesMarketHeld::JarTray))
    }
}

pub(crate) fn link(source: &WorldSource, id: Point) -> Option<&PreservesMarket> {
    let WorldSource::Region(region) = source else {
        return None;
    };
    region.preserves_market(id)
}

pub(crate) fn is_sales_shelf(source: &WorldSource, id: Point, at: StoreyPosition) -> bool {
    at.level == 0
        && link(source, id).is_some_and(|site| site.grocer == id && site.sales.point == at.point)
}

pub(crate) fn shelf_accepts(
    source: &WorldSource,
    id: Point,
    at: StoreyPosition,
    item: ItemKind,
) -> bool {
    item == ItemKind::Preserves || !is_sales_shelf(source, id, at)
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

impl Sandbox {
    pub(crate) fn preserves_market_for(&self, id: Point) -> Option<&PreservesMarket> {
        link(self.worldgen(), id)
    }

    pub fn carried_preserves_market(&self) -> Option<(Point, PreservesMarketHeld)> {
        self.stock
            .corrugated
            .values()
            .find_map(|state| Some((state.converter, state.retail?.held?)))
    }

    pub fn nearby_preserves_market_station(&self) -> Option<(Point, PreservesMarketStation)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        let owner = self.active_building_plan()?.id;
        let site = self.preserves_market_for(owner)?;
        let player = self.player();
        let station = if owner == site.factory && player == site.dispatch {
            PreservesMarketStation::Dispatch
        } else if owner == site.grocer && player == site.receiver.stand {
            PreservesMarketStation::Receiver
        } else if owner == site.grocer && player == site.sales.stand {
            PreservesMarketStation::Sales
        } else {
            return None;
        };
        Some((site.converter, station))
    }

    pub fn preserves_market_status(&self, id: Point) -> Option<PreservesMarketStatus> {
        let site = self.preserves_market_for(id)?;
        let carton = self.stock.corrugated.get(&site.converter).copied();
        let retail = carton.and_then(|state| state.retail).unwrap_or_default();
        Some(PreservesMarketStatus {
            converter: site.converter,
            factory: site.factory,
            grocer: site.grocer,
            packed_cases: carton.map_or(0, |state| state.packed_cases),
            on_pallet: carton.and_then(CorrugatedLedger::on_pallet).unwrap_or(0),
            received_cases: retail.received,
            sealed_receiver: retail.at_receiver()?,
            outbound_cases: u16::from(retail.outbound()),
            opened_cases: retail.opened(),
            stocked_cases: retail.stocked,
            held: retail.held,
            shelf_jars: self.preserves_shelf_jars(site.grocer, site.sales.point),
            carrier: retail
                .trip
                .and_then(|trip| trip.pose(site, self.inhabitant_tick(), self.tick_fraction())),
        })
    }

    pub fn operate_preserves_market(
        &mut self,
        id: Point,
        station: PreservesMarketStation,
    ) -> PreservesMarketAction {
        use PreservesMarketAction::*;
        if self.nearby_preserves_market_station() != Some((id, station)) {
            return NotAtStation;
        }
        let Some(site) = self.preserves_market_for(id) else {
            return NotAtStation;
        };
        let Some(mut carton) = self.stock.corrugated.get(&id).copied() else {
            return match station {
                PreservesMarketStation::Dispatch => NoCase,
                PreservesMarketStation::Receiver => NoDelivery,
                PreservesMarketStation::Sales => NeedTray,
            };
        };
        let mut retail = carton.retail.unwrap_or_default();
        let action = match station {
            PreservesMarketStation::Dispatch => {
                if retail.trip.is_some() {
                    return CarrierBusy;
                }
                if carton.on_pallet().unwrap_or(0) == 0 {
                    return NoCase;
                }
                if retail.at_receiver().unwrap_or(RECEIVING_CAPACITY) >= RECEIVING_CAPACITY {
                    return ReceiverFull;
                }
                let Some(trip) = Trip::new(site, self.inhabitant_tick()) else {
                    return CarrierBusy;
                };
                retail.trip = Some(trip);
                self.schedule_preserves_carrier();
                Dispatched
            }
            PreservesMarketStation::Receiver => match retail.held {
                Some(PreservesMarketHeld::SealedCase) => {
                    retail.held = Some(PreservesMarketHeld::JarTray);
                    Unpacked
                }
                Some(PreservesMarketHeld::JarTray) => return HandsFull,
                None => {
                    if self.carried_corrugated_case().is_some()
                        || self.carried_preserves_market().is_some()
                    {
                        return HandsFull;
                    }
                    if retail.at_receiver().unwrap_or(0) == 0 {
                        return NoDelivery;
                    }
                    retail.held = Some(PreservesMarketHeld::SealedCase);
                    PickedUp
                }
            },
            PreservesMarketStation::Sales => {
                if retail.held != Some(PreservesMarketHeld::JarTray) {
                    return NeedTray;
                }
                let (shop, shelf, stand) = (site.grocer, site.sales.point, site.sales.stand);
                if !self.stock_preserves_tray(shop, shelf, stand) {
                    return ShelfFull;
                }
                retail.stocked += 1;
                retail.held = None;
                Stocked
            }
        };
        carton.retail = Some(retail);
        self.stock.corrugated.insert(id, carton);
        action
    }

    pub(crate) fn has_preserves_market_carrier(&self) -> bool {
        self.stock
            .corrugated
            .values()
            .any(|state| state.retail.is_some_and(|retail| retail.trip.is_some()))
    }

    pub(crate) fn preserves_uses_grocery_bay(&self, shop: Point) -> bool {
        self.preserves_market_for(shop).is_some_and(|site| {
            site.grocer == shop
                && self
                    .stock
                    .corrugated
                    .get(&site.converter)
                    .and_then(|state| state.retail)
                    .and_then(|retail| retail.trip)
                    .is_some_and(Trip::uses_bay)
        })
    }

    pub(crate) fn preserves_unloader_blocks(&self, grocer: Point, point: Point) -> bool {
        self.preserves_market_for(grocer)
            .and_then(|site| {
                self.stock
                    .corrugated
                    .get(&site.converter)?
                    .retail?
                    .trip?
                    .active_handler(site)
            })
            .is_some_and(|actor| point == actor.at || point == actor.next)
    }

    pub(crate) fn preserves_market_blocks_ground(&self, point: Point) -> bool {
        self.stock.corrugated.values().any(|state| {
            state
                .retail
                .and_then(|retail| retail.trip)
                .is_some_and(|trip| {
                    self.preserves_market_for(state.converter)
                        .is_some_and(|site| trip.blocks(site, point))
                })
        })
    }

    pub(crate) fn advance_preserves_markets(
        &mut self,
        region: &RegionalWorld,
        tick: u64,
    ) -> Option<u64> {
        if !self
            .stock
            .corrugated
            .values()
            .any(|state| state.retail.is_some_and(|r| r.trip.is_some()))
        {
            return None;
        }
        let active: Vec<_> = self
            .stock
            .corrugated
            .values()
            .filter_map(|state| {
                state.retail?.trip?;
                region
                    .preserves_market(state.converter)
                    .map(|site| (*state, site))
            })
            .collect();
        active
            .into_iter()
            .filter_map(|(mut state, site)| {
                let mut retail = state.retail?;
                let mut trip = retail.trip?;
                let update = trip.advance(self, site, tick);
                if update.receipt {
                    retail.received += 1;
                }
                retail.trip = update.next.map(|_| trip);
                state.retail = Some(retail);
                self.stock.corrugated.insert(state.converter, state);
                update.next
            })
            .min()
    }

    pub(crate) fn valid_preserves_market_custody(
        &self,
        state: CorrugatedLedger,
        clock: u64,
    ) -> bool {
        let Some(retail) = state.retail else {
            return true;
        };
        let Some(site) = self.preserves_market_for(state.converter) else {
            return false;
        };
        let player = (self.player_level() == 0).then(|| self.player());
        retail != RetailCases::default()
            && !(state.hand_case() && retail.held.is_some())
            && retail.dispatched_cases() <= state.packed_cases
            && retail.at_receiver().is_some_and(|quantity| {
                quantity + u16::from(retail.outbound()) <= RECEIVING_CAPACITY
            })
            && retail.trip.is_none_or(|trip| {
                (trip.cargo_pending() || retail.received > 0)
                    && trip.valid(site, clock)
                    && player.is_none_or(|point| !trip.blocks(site, point))
                    && trip.active_handler(site).is_none_or(|actor| {
                        self.tile(actor.at).feature != Some(worldgen::Feature::Door)
                            || self.door_open(actor.at)
                    })
            })
    }

    pub(crate) fn valid_preserves_market_bays(&self, stock: &Stock, clock: u64) -> bool {
        stock.corrugated.values().all(|state| {
            state
                .retail
                .and_then(|retail| retail.trip)
                .is_none_or(|trip| {
                    !trip.uses_bay()
                        || self
                            .preserves_market_for(state.converter)
                            .is_some_and(|site| !stock.apple_uses_grocery_bay(site.grocer, clock))
                })
        })
    }
}
