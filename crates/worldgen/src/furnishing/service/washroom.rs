//! Contact geometry for plumbed furniture. A walkable patch of tile
//! cannot provide water. Both ends of a bath belong to one installation.
mod public;

use super::{Cell, ServiceFloor, WorkingSide};
use crate::{
    FixtureKind, FixtureSlot, Point, PropRole, RoomKind,
    furnishing::domestic::{DomesticFixture, DomesticRole},
};
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WashFitting {
    Toilet,
    Basin,
    Shower,
    Tub {
        other: Point,
    },
    /// A small basin and WC on one plumbing wall, used in turns.
    Combined,
    /// Overhead arm anchored behind the washstand with an inlaid drain
    /// on its existing approach.
    RinseRail,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WashStation {
    pub side: WorkingSide,
    pub fitting: WashFitting,
}

impl WashStation {
    pub(super) fn support(self) -> Option<Point> {
        match self.fitting {
            WashFitting::Tub { other } => Some(other),
            WashFitting::Combined => Some(self.side.at.point),
            WashFitting::RinseRail => Some(self.side.approach),
            _ => None,
        }
    }

    pub(super) fn services(self) -> &'static [FixtureKind] {
        use FixtureKind::{Shower, Toilet, Vanity};
        match self.fitting {
            WashFitting::Toilet => &[Toilet],
            WashFitting::Basin => &[Vanity],
            WashFitting::Shower | WashFitting::Tub { .. } | WashFitting::RinseRail => &[Shower],
            WashFitting::Combined => &[Toilet, Vanity],
        }
    }

    pub(super) fn fixtures(self) -> impl Iterator<Item = FixtureSlot> {
        self.services().iter().map(move |&kind| FixtureSlot {
            kind,
            point: self.side.at.point,
            facing: self.side.facing,
            room: RoomKind::Bath,
        })
    }
}

impl ServiceFloor<'_> {
    fn fixed_plumbing(&self, f: &DomesticFixture) -> Option<WashStation> {
        let side = f.footprint.iter().find_map(|&point| {
            self.facing_side(point, f.facing).filter(|s| {
                f.working.contains(&s.approach)
                    && self.floor.cell(s.approach) == Some(Cell::Room(RoomKind::Bath))
            })
        })?;
        let fitting = match f.role {
            DomesticRole::Toilet => WashFitting::Toilet,
            DomesticRole::Vanity => WashFitting::Basin,
            DomesticRole::Shower => WashFitting::Shower,
            DomesticRole::Tub => {
                let &[a, b] = f.footprint.as_slice() else {
                    return None;
                };
                let other = if side.at.point == a { b } else { a };
                if a.x.abs_diff(b.x) + a.y.abs_diff(b.y) != 1
                    || (a.x == b.x) == f.facing.is_multiple_of(2)
                    || self.floor.cell(other) != Some(Cell::Room(RoomKind::Bath))
                    || self.floor.edge_between(a, b).is_some()
                    || self.unit(a) != self.unit(b)
                {
                    return None;
                }
                WashFitting::Tub { other }
            }
            _ => return None,
        };
        Some(WashStation { side, fitting })
    }

    pub(super) fn wash_stations(&self) -> Vec<WashStation> {
        let level = self.floor.level;
        if !self.plan.residential_floor(level) {
            return self.public_stations(None);
        }
        let mut stations = Vec::new();
        let mut served = FxHashSet::default();
        for f in self
            .storeys
            .domestic_rooms(level)
            .iter()
            .flat_map(|r| &r.fixtures)
        {
            if f.footprint.is_empty()
                || self.floor.cell(f.point) != Some(Cell::Room(RoomKind::Bath))
            {
                continue;
            }
            // Keep the fitted suite together, including a reused cabinet.
            // A blocked fitting cannot be replaced by a loose prop nearby.
            if !served.contains(&f.point) {
                served.extend(self.room(f.point));
            }
            stations.extend(self.fixed_plumbing(f));
        }
        for prop in &self.floor.props {
            let p = prop.point;
            if self.floor.cell(p) != Some(Cell::Room(RoomKind::Bath)) || served.contains(&p) {
                continue;
            }
            let room = self.room(p);
            served.extend(room.iter().copied());
            let mut candidates: Vec<_> = self
                .floor
                .props
                .iter()
                .filter(|s| room.contains(&s.point))
                .filter_map(|s| {
                    let side = self.fit(*s, None)?;
                    room.contains(&side.approach).then_some((s.role, side))
                })
                .collect();
            candidates.sort_by_key(|(_, s)| s.at.point);
            let mut cabinetry = candidates
                .iter()
                .filter(|(role, _)| matches!(role, PropRole::Counter | PropRole::Shelf));
            if let Some(&(role, first)) = cabinetry.next() {
                if let Some(&(_, second)) = cabinetry.next() {
                    let (wc, basin) = if role == PropRole::Shelf {
                        (first, second)
                    } else {
                        (second, first)
                    };
                    stations.push(WashStation {
                        side: wc,
                        fitting: WashFitting::Toilet,
                    });
                    stations.push(WashStation {
                        side: basin,
                        fitting: WashFitting::Basin,
                    });
                } else {
                    stations.push(WashStation {
                        side: first,
                        fitting: WashFitting::Combined,
                    });
                }
            }
            if let Some(&(_, side)) = candidates.iter().find(|(role, _)| *role == PropRole::Chair) {
                stations.push(WashStation {
                    side,
                    fitting: WashFitting::Shower,
                });
            }
        }
        self.add_rinse_rails(&mut stations);
        stations
    }

    fn private_passage(&self, from: Point, next: Point) -> bool {
        if self.floor.cell(next) != Some(Cell::Room(RoomKind::Circulation)) {
            return false;
        }
        let Some(owner) = self.unit(from) else {
            return false;
        };
        self.unit(next) == Some(owner)
            && self
                .plan
                .dwellings
                .iter()
                .all(|unit| unit.entrance.level != self.floor.level || unit.entrance.point != next)
    }

    /// Reuse the plumbing wall only if there is room to step off the
    /// drained panel onto the bathroom floor or an open private passage.
    /// Never turn a public landing, a stair or the neighboring flat into
    /// the changing area. A dedicated bath or shower takes precedence.
    fn add_rinse_rails(&self, stations: &mut Vec<WashStation>) {
        let mut surveyed = FxHashSet::default();
        let mut basins: Vec<_> = stations
            .iter()
            .copied()
            .filter(|s| matches!(s.fitting, WashFitting::Basin | WashFitting::Combined))
            .collect();
        basins.sort_by_key(|s| (s.fitting == WashFitting::Combined, s.side.at.point));
        for basin in basins {
            let side = basin.side;
            if surveyed.contains(&side.at.point) {
                continue;
            }
            let room = self.room(side.at.point);
            if stations.iter().any(|s| {
                matches!(s.fitting, WashFitting::Shower | WashFitting::Tub { .. })
                    && room.contains(&s.side.at.point)
            }) {
                surveyed.extend(room);
                continue;
            }
            let clear = |point| {
                self.can_stand(point)
                    && !self.storeys.stairs.iter().any(|flight| {
                        [flight.lower, flight.upper]
                            .iter()
                            .any(|a| a.level == side.at.level && a.point == point)
                    })
            };
            let q = side.approach;
            if room.contains(&q)
                && clear(q)
                && super::SIDES.iter().any(|&(dx, dy)| {
                    let next = Point::new(q.x + dx, q.y + dy);
                    (room.contains(&next) || self.private_passage(q, next))
                        && clear(next)
                        && self.floor.edge_between(q, next).is_none()
                        && self.storeys.connected_on(self.floor, q, next)
                })
            {
                surveyed.extend(room);
                stations.push(WashStation {
                    side,
                    fitting: WashFitting::RinseRail,
                });
            }
        }
    }
}
