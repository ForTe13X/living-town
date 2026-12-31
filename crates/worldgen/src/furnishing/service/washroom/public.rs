//! Public programs describe services, not standing positions. Anchor
//! those services on the actual furniture of each connected washroom.
use super::{
    Cell, FixtureKind, FixtureSlot, PropRole, RoomKind, ServiceFloor, WashFitting, WashStation,
};
use crate::{
    BuildingPlan,
    furnishing::service::{FloorFixtures, reserve_approaches},
};
use std::collections::BTreeMap;

impl FixtureKind {
    pub(crate) fn plumbing(self) -> Option<WashFitting> {
        match self {
            FixtureKind::Toilet => Some(WashFitting::Toilet),
            FixtureKind::Vanity => Some(WashFitting::Basin),
            FixtureKind::Shower => Some(WashFitting::Shower),
            _ => None,
        }
    }
}

impl BuildingPlan {
    /// A separate facility can serve another parcel, such as a park.
    /// Its fittings provide services without creating jobs or dwellings.
    pub fn standalone_washroom(&self) -> bool {
        self.storeys == 1
            && !self.residential_floor(0)
            && self.room_tiles.iter().any(|&(_, r)| r == RoomKind::Bath)
            && self
                .room_tiles
                .iter()
                .all(|&(_, r)| matches!(r, RoomKind::Bath | RoomKind::Circulation))
    }

    /// A scheduled venue owns its program. Do not infer more activities
    /// from the proxy props it uses to reserve space.
    pub(crate) fn declared_services(&self, slots: &[FixtureSlot]) -> FloorFixtures {
        self.declared_services_at(0, slots)
    }

    pub(crate) fn declared_services_at(&self, level: i8, slots: &[FixtureSlot]) -> FloorFixtures {
        let mut result = FloorFixtures {
            slots: slots.to_vec(),
            ..Default::default()
        };
        if slots.iter().any(|s| s.kind.plumbing().is_some()) {
            result.washing = self.survey_services(level, |a| a.public_stations(Some(slots)));
            result.slots.retain_mut(|slot| {
                if slot.kind.plumbing().is_none() {
                    return true;
                }
                let Some(fitting) = result
                    .washing
                    .iter()
                    .find(|s| s.side.at.point == slot.point && s.services().contains(&slot.kind))
                else {
                    return false;
                };
                slot.facing = fitting.side.facing;
                true
            });
        }
        result
    }
}

impl ServiceFloor<'_> {
    pub(super) fn public_stations(&self, declared: Option<&[FixtureSlot]>) -> Vec<WashStation> {
        // Guest suites are already fitted and assigned by the lodging plan.
        // Their bathroom does not become public because the hotel has a lobby.
        let guest = self.storeys.lodging.get(&self.floor.level);
        let mut mounts = BTreeMap::new();
        for prop in &self.floor.props {
            let p = prop.point;
            if self.floor.cell(p) != Some(Cell::Room(RoomKind::Bath))
                || declared.is_none() && self.unit(p).is_some()
                || guest.is_some_and(|rooms| {
                    rooms
                        .iter()
                        .any(|r| r.bath.iter().any(|b| b.slot.point == p))
                })
            {
                continue;
            }
            let (fitting, facing) = match declared {
                Some(slots) => {
                    let Some(slot) = slots.iter().find(|s| s.point == p) else {
                        continue;
                    };
                    let Some(kind) = slot.kind.plumbing() else {
                        continue;
                    };
                    (kind, slot.facing)
                }
                None => (
                    match prop.role {
                        PropRole::Shelf => WashFitting::Toilet,
                        PropRole::Counter => WashFitting::Basin,
                        PropRole::Chair => WashFitting::Shower,
                        _ => continue,
                    },
                    prop.facing,
                ),
            };
            mounts.insert(p, (fitting, facing));
        }
        let mut stations = Vec::new();
        while let Some((&point, _)) = mounts.first_key_value() {
            let room = self.room(point);
            let mut fittings = Vec::new();
            let mut choices = Vec::new();
            for at in &room {
                let Some((fitting, facing)) = mounts.remove(at) else {
                    continue;
                };
                let sides: Vec<_> = [0, 1, 3, 2]
                    .into_iter()
                    .filter_map(|turn| self.facing_side(*at, (facing % 4 + turn) % 4))
                    .filter(|s| room.contains(&s.approach) && !self.landing(s.approach))
                    .collect();
                if !sides.is_empty() {
                    fittings.push(fitting);
                    choices.push(sides);
                }
            }
            if declared.is_none() {
                compact_suite(&mut fittings);
            }
            // Where frontage is scarce, two controls can take turns on
            // the same approach. The claims system reserves that square.
            let assigned = reserve_approaches(&choices, |s| s.approach, |_| true);
            for ((fitting, sides), selected) in fittings.into_iter().zip(choices).zip(assigned) {
                stations.push(WashStation {
                    fitting,
                    side: selected.unwrap_or(sides[0]),
                });
            }
        }
        stations
    }
}

// Generic counters and shelves are plumbing bays. Complete the basic
// pair within this room, never by assigning the missing service to a tile.
fn compact_suite(fittings: &mut [WashFitting]) {
    use WashFitting::{Basin, Combined, Shower, Toilet};
    if fittings.contains(&Toilet) && fittings.contains(&Basin) {
        return;
    }
    if let Some(bay) = fittings.iter_mut().find(|f| **f != Shower) {
        *bay = Combined;
    } else if let Some(only) = fittings.first_mut() {
        *only = Combined;
    }
}
