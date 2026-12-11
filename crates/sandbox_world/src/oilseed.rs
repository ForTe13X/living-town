//! Timed mechanical batches at fitted soybean presses.

use crate::{
    Sandbox, WorldSource,
    stock::{FeedDelivery, FeedMaterial, ItemKind},
};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{GrainStation, OilseedPress},
};

const RAW_PER_BATCH: u16 = 4;
const MEAL_PER_BATCH: u16 = 3;
const BATCH_TICKS: u64 = 12;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OilseedStation {
    Raw,
    Press,
    Meal,
    Oil,
}

impl OilseedStation {
    const ALL: [Self; 4] = [Self::Raw, Self::Press, Self::Meal, Self::Oil];

    fn signed(self, fit: &OilseedPress) -> GrainStation {
        match self {
            Self::Raw => fit.raw,
            Self::Press => fit.press,
            Self::Meal => fit.meal,
            Self::Oil => fit.oil,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OilseedBatch {
    pub started: u64,
    pub due: u64,
}

impl OilseedBatch {
    fn new(started: u64) -> Option<Self> {
        Some(Self {
            started,
            due: started.checked_add(BATCH_TICKS)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OilseedAction {
    Inspected,
    Started,
    Running,
    ReserveEmpty,
    OutputFull,
    OilCollected,
    OilEmpty,
    PocketFull,
    NotAtStation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct OilseedStatus {
    pub id: Point,
    pub mill: Point,
    pub raw: u16,
    pub meal: u16,
    pub oil: u16,
    pub batch: Option<OilseedBatch>,
    pub batches_completed: u16,
    pub meal_dispatched: u16,
    pub oil_collected: u16,
    pub delivery: Option<FeedDelivery>,
    pub truck: Option<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OilseedLedger {
    pub(crate) id: Point,
    pub(crate) batch: Option<OilseedBatch>,
    batches_completed: u16,
    pub(crate) meal_dispatched: u16,
    pub(crate) oil_collected: u16,
}

impl OilseedLedger {
    fn new(id: Point) -> Self {
        Self {
            id,
            batch: None,
            batches_completed: 0,
            meal_dispatched: 0,
            oil_collected: 0,
        }
    }

    fn raw(self, fit: &OilseedPress) -> u16 {
        fit.raw.capacity
            - RAW_PER_BATCH * (self.batches_completed + u16::from(self.batch.is_some()))
    }

    pub(crate) fn meal(self) -> u16 {
        MEAL_PER_BATCH * self.batches_completed - self.meal_dispatched
    }

    fn oil(self) -> u16 {
        self.batches_completed - self.oil_collected
    }

    pub(crate) fn valid(self, fit: &OilseedPress, clock: u64) -> bool {
        let completed = u32::from(self.batches_completed);
        let reserved = u32::from(self.batch.is_some());
        let meal_produced = completed * u32::from(MEAL_PER_BATCH);
        let meal_dispatched = u32::from(self.meal_dispatched);
        let oil_collected = u32::from(self.oil_collected);
        let minimum_tick = u64::from(self.batches_completed) * BATCH_TICKS;
        self != Self::new(fit.id)
            && minimum_tick <= clock
            && (completed + reserved) * u32::from(RAW_PER_BATCH) <= u32::from(fit.raw.capacity)
            && meal_dispatched <= meal_produced
            && oil_collected <= completed
            && meal_produced - meal_dispatched + reserved * u32::from(MEAL_PER_BATCH)
                <= u32::from(fit.meal.capacity)
            && completed - oil_collected + reserved <= u32::from(fit.oil.capacity)
            && self.batch.is_none_or(|batch| {
                minimum_tick <= batch.started
                    && batch.started <= clock
                    && clock < batch.due
                    && OilseedBatch::new(batch.started) == Some(batch)
            })
    }

    fn start(&mut self, fit: &OilseedPress, tick: u64) -> OilseedAction {
        if self.batch.is_some() {
            return OilseedAction::Running;
        }
        if self.raw(fit) < RAW_PER_BATCH {
            return OilseedAction::ReserveEmpty;
        }
        if fit.meal.capacity - self.meal() < MEAL_PER_BATCH || self.oil() >= fit.oil.capacity {
            return OilseedAction::OutputFull;
        }
        let Some(batch) = OilseedBatch::new(tick) else {
            return OilseedAction::NotAtStation;
        };
        self.batch = Some(batch);
        OilseedAction::Started
    }

    pub(crate) fn complete_at(&mut self, tick: u64) -> bool {
        if self.batch.is_some_and(|batch| batch.due == tick) {
            self.batch = None;
            self.batches_completed += 1;
            true
        } else {
            false
        }
    }
}

impl Sandbox {
    pub(crate) fn oilseed_site(&self, id: Point) -> Option<&OilseedPress> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.oilseed_press(id)
    }

    /// The exact signed contact at the player's current ground position.
    pub fn nearby_oilseed_station(&self) -> Option<(Point, OilseedStation)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let (fit, _) = region.oilseed_at(self.player())?;
        OilseedStation::ALL
            .into_iter()
            .find(|station| station.signed(fit).stand == self.player())
            .map(|station| (fit.id, station))
    }

    pub fn oilseed_status(&self, id: Point) -> Option<OilseedStatus> {
        let fit = self.oilseed_site(id)?;
        let ledger = self
            .stock
            .oilseed
            .get(&id)
            .copied()
            .unwrap_or_else(|| OilseedLedger::new(id));
        let mill = self.feed_mill_stock(fit.mill)?;
        let delivery = mill
            .delivery
            .filter(|load| load.material == FeedMaterial::SoybeanMeal);
        Some(OilseedStatus {
            id,
            mill: fit.mill,
            raw: ledger.raw(fit),
            meal: ledger.meal(),
            oil: ledger.oil(),
            batch: ledger.batch,
            batches_completed: ledger.batches_completed,
            meal_dispatched: ledger.meal_dispatched,
            oil_collected: ledger.oil_collected,
            delivery,
            truck: delivery.and(mill.truck),
        })
    }

    /// Start a batch at its controls or take a retained oil can at the packout.
    pub fn operate_oilseed(&mut self, id: Point, station: OilseedStation) -> OilseedAction {
        if self.nearby_oilseed_station() != Some((id, station)) {
            return OilseedAction::NotAtStation;
        }
        let Some(fit) = self.oilseed_site(id) else {
            return OilseedAction::NotAtStation;
        };
        let mut ledger = self
            .stock
            .oilseed
            .get(&id)
            .copied()
            .unwrap_or_else(|| OilseedLedger::new(id));
        let action = match station {
            OilseedStation::Raw | OilseedStation::Meal => return OilseedAction::Inspected,
            OilseedStation::Press => ledger.start(fit, self.inhabitant_tick()),
            OilseedStation::Oil => {
                if ledger.oil() == 0 {
                    return OilseedAction::OilEmpty;
                }
                if !self.pocket_unit(ItemKind::CrudeSoyOil) {
                    return OilseedAction::PocketFull;
                }
                ledger.oil_collected += 1;
                OilseedAction::OilCollected
            }
        };
        if matches!(action, OilseedAction::Started | OilseedAction::OilCollected) {
            self.stock.oilseed.insert(id, ledger);
        }
        action
    }
}
