//! Check-in uses a signed reception and the ordinary private suite latch.
use crate::{Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::btree_map::Entry;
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
        let suite = *self.hotel_stays.get(&hotel)?;
        Some(HotelStay { hotel, suite })
    }

    pub fn hotel_stays(&self) -> impl Iterator<Item = HotelStay> + '_ {
        self.hotel_stays
            .iter()
            .map(|(&hotel, &suite)| HotelStay { hotel, suite })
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
        self.hotel_stays.insert(hotel, suite);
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

    pub(super) fn restore_hotel_stay(&mut self, stay: HotelStay) -> bool {
        if self
            .booked_property(stay.hotel)
            .and_then(|plan| self.bookable_suite(plan, stay.suite))
            .is_none()
        {
            return false;
        }
        let Entry::Vacant(room) = self.hotel_stays.entry(stay.hotel) else {
            return false;
        };
        room.insert(stay.suite);
        true
    }

    /// An issued room key fits one exact suite edge, approached from the hall.
    pub fn hotel_key_opens(&self, suite: StoreyPosition, from: Point) -> bool {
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
