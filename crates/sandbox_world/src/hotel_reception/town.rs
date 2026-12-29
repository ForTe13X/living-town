//! Fitted reception terminals issue the same kind of signed room key
//! as a hotel clerk. The bed, room opening and ledger all use the
//! generated entrance. A free room can be inspected before renting it.
use super::{HotelStay, Sandbox, SavedStay, StoreyPosition};
use crate::agents::AgentId;
use worldgen::{
    NonGridBuildingRole as Role, Point,
    regional::{NonGridInteriorFixtures, town_interior::TownSuite},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RoomOffer {
    pub room: TownSuite,
    pub charge: i64,
    pub returning: bool,
}

impl Sandbox {
    pub(super) fn town_thresholds(&self, stay: HotelStay) -> Option<Vec<(Point, Point)>> {
        let (b, fx) = self.resolve_non_grid_at(stay.hotel)?;
        if fx.door != stay.hotel || fx.hotel_desks().next().is_none() {
            return None;
        }
        fx.suite_thresholds(&b, stay.suite)
    }

    pub(super) fn held_town_key_opens(&self, suite: StoreyPosition, from: Point) -> bool {
        self.hotel_register
            .entrances
            .get(&(suite.level, from, suite.point))
            == Some(&(self.protagonist_economy_id(), suite))
    }

    pub fn booked_town_suite(&self, hotel: Point) -> Option<TownSuite> {
        let stay = self.hotel_stay(hotel)?;
        let (_, fx) = self.resolve_non_grid_at(hotel)?;
        fx.guest_suite(stay.suite)
    }

    /// A key reserved at a different address or on an identical floor
    /// cannot authorize this bed. A unit may have multiple beds.
    pub(crate) fn can_use_town_bed(
        &self,
        agent: AgentId,
        fx: &NonGridInteriorFixtures,
        at: StoreyPosition,
    ) -> bool {
        // A shop or bar on the street can have private flats above it.
        if matches!(
            fx.role.use_on_floor(at.level),
            Role::ResidentialHouse | Role::ApartmentBlock
        ) {
            return self.may_rest_at_home(agent, fx.door, at);
        }
        if fx.role != Role::HotelLodging {
            return true;
        }
        let guest = self.economy_agent_id(agent);
        self.stay_for(fx.door, guest).is_some_and(|stay| {
            fx.suite_for_bed(at)
                .is_some_and(|s| s.entrance() == stay.suite)
        })
    }

    /// Check the room, including all oblique edges that pass through
    /// its opening. Always allow people already inside to leave.
    pub(crate) fn guest_may_cross(
        &self,
        agent: Option<AgentId>,
        from: Point,
        to: Point,
        level: i8,
    ) -> bool {
        self.hotel_register
            .entrances
            .get(&(level, from, to))
            .is_none_or(|&(owner, _)| agent.is_some_and(|id| self.economy_agent_id(id) == owner))
    }

    pub(crate) fn reception_offer(
        &self,
        agent: AgentId,
        hotel: Point,
    ) -> Result<RoomOffer, &'static str> {
        let (_, fx) = self.resolve_non_grid_at(hotel).ok_or("Missing hotel")?;
        if fx.door != hotel || fx.hotel_desks().next().is_none() {
            return Err("Missing reception");
        }
        let guest = self.economy_agent_id(agent);
        if let Some(stay) = self.stay_for(hotel, guest) {
            return Ok(RoomOffer {
                room: fx.guest_suite(stay.suite).ok_or("Room no longer exists")?,
                charge: 0,
                returning: true,
            });
        }
        let mut reason = "No available rooms";
        for level in 0..fx.storey_count as i8 {
            for room in fx.guest_suites(level) {
                let key = room.entrance();
                if self.hotel_register.stays.values().any(|&held| held == key) {
                    continue;
                }
                match self.room_rate(hotel, room.beds) {
                    Ok(charge) => {
                        return Ok(RoomOffer {
                            room,
                            charge,
                            returning: false,
                        });
                    }
                    Err(message) => reason = message,
                }
            }
        }
        Err(reason)
    }

    /// Revalidate the price, room and actor after the prompt. Busy
    /// desks and unreachable working sides are checked by fixture use.
    pub(crate) fn sign_register(
        &mut self,
        agent: AgentId,
        hotel: Point,
        offer: RoomOffer,
    ) -> Result<String, &'static str> {
        if self.reception_offer(agent, hotel)? != offer {
            return Err("Room offer changed");
        }
        let guest = self.economy_agent_id(agent);
        let room = offer.room;
        if offer.returning {
            self.hotel_register.release(hotel, guest);
            return Ok(format!("Checked out of room {}", room.number));
        }
        let stay = SavedStay {
            hotel,
            suite: room.entrance(),
            guest: Some(guest),
        };
        let edges = self
            .town_thresholds(stay.stay())
            .ok_or("Suite entrance unavailable")?;
        self.post_room_bill(hotel, guest, room.beds, offer.charge)?;
        self.hotel_register.issue(stay, edges);
        Ok(format!(
            "Room {} key issued, floor {}. Return here to check out.",
            room.number, room.level
        ))
    }
}
