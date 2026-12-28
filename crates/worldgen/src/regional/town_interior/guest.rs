//! A room is let as a unit. A twin room has one key. Reused floor
//! templates receive distinct addresses on every physical level.
use super::{
    NonGridBuildingRole as Role, NonGridFixtureKind as F, NonGridInteriorFixtures, RoomOpening,
    TownDepartment as D,
};
use crate::{Point, geom::cardinal_step, regional::NonGridBuilding, storeys::StoreyPosition};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TownSuite {
    pub level: i8,
    pub opening: RoomOpening,
    pub number: u16,
    /// First usable bedside, for wayfinding after check-in.
    pub bedside: Point,
    pub beds: usize,
}

impl TownSuite {
    pub fn entrance(self) -> StoreyPosition {
        StoreyPosition {
            level: self.level,
            point: self.opening.inside,
        }
    }
}

impl NonGridInteriorFixtures {
    pub fn hotel_desks(&self) -> impl Iterator<Item = Point> + '_ {
        self.floor(0).into_iter().flat_map(move |f| {
            f.fixtures.iter().filter_map(move |a| {
                (self.role == Role::HotelLodging
                    && a.kind == F::Workstation
                    && f.department(self.role, a.room) == Some(D::FrontDesk))
                .then_some(a.point)
            })
        })
    }

    pub fn guest_suites(&self, level: i8) -> impl Iterator<Item = TownSuite> + '_ {
        self.floor(level)
            .into_iter()
            .flat_map(move |floor| {
                floor.openings.iter().filter_map(move |&opening| {
                    if self.role != Role::HotelLodging
                        || floor.department(self.role, opening.room) != Some(D::GuestRoom)
                        || !self.allows_step(level, opening.outside, opening.inside)
                    {
                        return None;
                    }
                    let mut beds = floor
                        .fixtures
                        .iter()
                        .filter(|f| f.room == opening.room && f.kind == F::Bed);
                    let bedside = beds.next()?.point;
                    Some((opening, bedside, 1 + beds.count()))
                })
            })
            .enumerate()
            .map(move |(i, (opening, bedside, beds))| TownSuite {
                level,
                opening,
                number: (level as u16 + 1) * 100 + i as u16 + 1,
                bedside,
                beds,
            })
    }

    pub fn guest_suite(&self, entrance: StoreyPosition) -> Option<TownSuite> {
        self.guest_suites(entrance.level)
            .find(|suite| suite.entrance() == entrance)
    }

    pub fn suite_for_bed(&self, bedside: StoreyPosition) -> Option<TownSuite> {
        let fitting = self.floor(bedside.level)?.fitting_at(bedside.point)?;
        if fitting.kind != F::Bed {
            return None;
        }
        self.guest_suites(bedside.level)
            .find(|s| s.opening.room == fitting.room)
    }

    /// A wide or rotated opening can cross several cardinal grid edges.
    /// Emit every inward edge of the room. A key never restricts egress.
    pub fn suite_thresholds(
        &self,
        building: &NonGridBuilding,
        key: StoreyPosition,
    ) -> Option<Vec<(Point, Point)>> {
        if building.id != self.building_id {
            return None;
        }
        let opening = self.guest_suite(key)?.opening;
        let room = self.floor(key.level)?.rooms[opening.room];
        let inside = |p| room.contains(building.interior_point_mm(p));
        let mut entries = Vec::new();
        for to in self.reachable_tiles(key.level).filter(|&p| inside(p)) {
            for dir in 0..4 {
                let from = cardinal_step(to, dir);
                if self.allows_step(key.level, from, to) && !inside(from) {
                    entries.push((from, to));
                }
            }
        }
        entries
            .contains(&(opening.outside, opening.inside))
            .then_some(entries)
    }
}
