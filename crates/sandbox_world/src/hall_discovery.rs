use crate::{Sandbox, SaveError, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::HALL_HOTEL_REGION_GENERATOR_VERSION, storeys::StoreyPosition};

mod sight;
pub(crate) use sight::grid_sightline;

#[cfg(test)]
mod tests;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeenHallRooms {
    pub entrance: Point,
    pub level: i8,
    pub mask: u32,
}

impl Sandbox {
    /// Rooms discovered in this particular world. The guest room of suite i
    /// uses bit 2*i and its attached bathroom uses bit 2*i+1.
    pub fn known_hall_rooms(&self, entrance: Point, level: i8) -> u32 {
        self.seen_hall_rooms
            .get(&StoreyPosition {
                point: entrance,
                level,
            })
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn restore_hall_rooms(&mut self, record: SeenHallRooms) -> Result<(), SaveError> {
        let SeenHallRooms {
            entrance,
            level,
            mask,
        } = record;
        let site = StoreyPosition {
            point: entrance,
            level,
        };
        let invalid = || SaveError::InvalidHallRoomDiscovery { site, mask };
        if mask == 0 || !entrance.in_bounds() || !(0..=2).contains(&level) {
            return Err(invalid());
        }
        if self.seen_hall_rooms.contains_key(&site) {
            return Err(SaveError::DuplicateHallRoomDiscovery(site));
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return Err(invalid());
        };
        if region.version() < HALL_HOTEL_REGION_GENERATOR_VERSION {
            return Err(invalid());
        }
        let building = region
            .hall_hotel_building_on(entrance, 0)
            .filter(|building| building.site.entrance == entrance)
            .ok_or_else(invalid)?;
        // Grade suite IDs have gaps wherever the program puts a service room.
        let legal = building
            .site
            .guest_rooms(region.seed(), level)
            .iter()
            .fold(0u32, |bits, room| {
                bits | (3u32 << (2 * u32::from(room.index)))
            });
        if mask & !legal != 0 {
            return Err(invalid());
        }
        self.seen_hall_rooms.insert(site, mask);
        Ok(())
    }
}
