//! Check-in uses a signed reception and the ordinary private suite latch.
mod town;
pub(crate) use town::RoomOffer;
#[cfg(test)]
mod tests;

use crate::{Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    BuildingPlan, Point,
    furnishing::lodging::{GuestAccess, GuestRoom, HotelReception, guest_rooms, reception},
    regional::{HOTEL_CHECK_IN_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorEdgeKind, StoreyPosition},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HotelStay {
    pub hotel: Point,
    pub suite: StoreyPosition,
}

/// Stays are canonical. The signed edges are built on check-in or load,
/// so a rented room never adds a building lookup to every actor's step.
#[derive(Clone, Debug, Default)]
pub(super) struct Register {
    stays: BTreeMap<(Point, Option<u64>), StoreyPosition>,
    entrances: BTreeMap<(i8, Point, Point), (u64, StoreyPosition)>,
}

impl Register {
    fn issue(&mut self, stay: SavedStay, edges: Vec<(Point, Point)>) {
        self.stays.insert((stay.hotel, stay.guest), stay.suite);
        if let Some(guest) = stay.guest {
            for (outside, inside) in edges {
                self.entrances
                    .insert((stay.suite.level, outside, inside), (guest, stay.suite));
            }
        }
    }

    fn release(&mut self, hotel: Point, guest: u64) {
        if let Some(suite) = self.stays.remove(&(hotel, Some(guest))) {
            self.entrances.retain(|_, &mut (_, held)| held != suite);
        }
    }
}

/// Pre-existing grid hotels use a single player key. Fitted suites
/// belong to a stable guest, independently of which actor is controlled.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedStay {
    hotel: Point,
    suite: StoreyPosition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guest: Option<u64>,
}

impl SavedStay {
    pub(crate) fn stay(self) -> HotelStay {
        HotelStay {
            hotel: self.hotel,
            suite: self.suite,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckIn {
    Assigned(HotelStay),
    Existing(HotelStay),
    ClerkAway,
    NoVacancy,
}

impl Sandbox {
    fn hotel_region(&self) -> Option<&RegionalWorld> {
        match self.worldgen() {
            WorldSource::Region(region)
                if region.version() >= HOTEL_CHECK_IN_REGION_GENERATOR_VERSION =>
            {
                Some(region)
            }
            _ => None,
        }
    }

    /// The same counter and approaches used by the fitted lobby.
    pub fn hotel_reception(&self) -> Option<HotelReception> {
        if self.player_level() != 0 {
            return None;
        }
        reception(self.hotel_region()?, self.active_building_plan()?)
    }

    pub fn hotel_stay(&self, hotel: Point) -> Option<HotelStay> {
        self.stay_for(hotel, self.protagonist_economy_id())
    }

    pub(crate) fn stay_for(&self, hotel: Point, guest: u64) -> Option<HotelStay> {
        let suite = *self
            .hotel_register
            .stays
            .get(&(hotel, Some(guest)))
            .or_else(|| self.hotel_register.stays.get(&(hotel, None)))?;
        Some(HotelStay { hotel, suite })
    }

    pub fn hotel_stays(&self) -> impl Iterator<Item = HotelStay> + '_ {
        let owner = self.protagonist_economy_id();
        self.saved_stays()
            .filter(move |s| s.guest.is_none_or(|id| id == owner))
            .map(SavedStay::stay)
    }

    pub(crate) fn saved_stays(&self) -> impl Iterator<Item = SavedStay> + '_ {
        self.hotel_register
            .stays
            .iter()
            .map(|(&(hotel, guest), &suite)| SavedStay {
                hotel,
                guest,
                suite,
            })
    }

    pub(super) fn check_in_at(&mut self, target: Point) -> Option<CheckIn> {
        let desk = self.hotel_reception()?;
        if self.player() != desk.visitor || target != desk.counter.point {
            return None;
        }
        let plan = self.active_building_plan()?;
        let hotel = plan.id;
        if let Some(stay) = self.hotel_stay(hotel) {
            return Some(CheckIn::Existing(stay));
        }
        if self.hotel_clerk(hotel, desk.staff).is_none() {
            return Some(CheckIn::ClerkAway);
        }
        let suite = plan
            .resolved_storeys
            .as_deref()?
            .floors
            .iter()
            .filter(|floor| floor.level > 0)
            .flat_map(|floor| {
                guest_rooms(plan, floor.level)
                    .iter()
                    .map(|room| StoreyPosition {
                        level: floor.level,
                        point: room.entrance,
                    })
            })
            .filter(|&suite| {
                self.bookable_suite(plan, suite).is_some() && self.door_locked_at(suite)
            })
            .min_by_key(|suite| (suite.level, suite.point));
        let Some(suite) = suite else {
            return Some(CheckIn::NoVacancy);
        };
        self.hotel_register.stays.insert((hotel, None), suite);
        Some(CheckIn::Assigned(HotelStay { hotel, suite }))
    }

    fn booked_property(&self, hotel: Point) -> Option<&BuildingPlan> {
        let region = self.hotel_region()?;
        let plan = region
            .hall_hotel_building_on(hotel, 0)
            .filter(|b| b.site.entrance == hotel)
            .map(|b| b.plan())
            .or_else(|| {
                region
                    .hotel_building_at(hotel)
                    .filter(|b| b.site.entrance == hotel)
                    .map(|b| b.plan())
            })?;
        reception(region, plan)?;
        Some(plan)
    }

    fn bookable_suite<'a>(
        &self,
        plan: &'a BuildingPlan,
        suite: StoreyPosition,
    ) -> Option<&'a GuestRoom> {
        if suite.level <= 0 || self.generated_private_lock(suite) != Some((suite.point, true)) {
            return None;
        }
        let floor = plan.resolved_storeys.as_deref()?.floor(suite.level)?;
        let room = guest_rooms(plan, suite.level).iter().find(|room| {
            room.entrance == suite.point
                && room.access == GuestAccess::Corridor
                && !room.beds.is_empty()
        })?;
        matches!(
            floor.edge_between(room.outside, room.entrance).map(|edge| edge.kind),
            Some(FloorEdgeKind::Door { anchor }) if anchor == suite.point
        )
        .then_some(room)
    }

    pub(super) fn restore_hotel_stay(&mut self, stay: SavedStay) -> bool {
        if self
            .hotel_register
            .stays
            .contains_key(&(stay.hotel, stay.guest))
            || self
                .hotel_register
                .stays
                .values()
                .any(|&held| held == stay.suite)
        {
            return false;
        }
        let thresholds = if stay.guest.is_some() {
            self.town_thresholds(stay.stay())
        } else {
            self.booked_property(stay.hotel)
                .and_then(|plan| self.bookable_suite(plan, stay.suite))
                .map(|_| Vec::new())
        };
        let Some(edges) = thresholds else {
            return false;
        };
        self.hotel_register.issue(stay, edges);
        true
    }

    /// Named bookings are issued to a registered wallet even when a
    /// household paid the bill. Deferred agents still have ledger entries.
    pub(super) fn validate_lodging(&self) -> Result<(), crate::SaveError> {
        use crate::economy::AccountId;
        for stay in self.saved_stays() {
            if let Some(id) = stay.guest
                && !self
                    .economy
                    .accounts
                    .balances
                    .contains_key(&AccountId::for_agent(id))
            {
                return Err(crate::SaveError::InvalidHotelStay(stay.stay()));
            }
        }
        self.validate_bed_owner()
    }

    /// An issued room key fits one exact suite edge, approached from the hall.
    pub fn hotel_key_opens(&self, suite: StoreyPosition, from: Point) -> bool {
        if self.held_town_key_opens(suite, from) {
            return true;
        }
        self.hotel_stays()
            .find(|stay| stay.suite == suite)
            .and_then(|stay| self.booked_property(stay.hotel))
            .and_then(|plan| self.bookable_suite(plan, suite))
            .is_some_and(|room| room.outside == from)
    }

    pub(super) fn unlock_hotel_suite(&mut self, suite: StoreyPosition) -> bool {
        if !self.hotel_key_opens(suite, self.player()) {
            return false;
        }
        self.changed_door_locks.insert(suite);
        true
    }
}
