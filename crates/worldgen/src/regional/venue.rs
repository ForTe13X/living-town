//! Public programs fitted to existing serviced, road-connected parcels.
mod cinema_site;
pub mod neighborhood;
mod public_plan;
pub mod twin;
use super::{RegionalWorld, TractParcel, TractParcelKind};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample, storeys::FloorCellKind,
};
pub use cinema_site::TwinCinemaAccess;
pub use public_plan::{
    CinemaConcession, CinemaProgramWall, CinemaPublicPlan, CinemaPublicZone, CinemaRowAccess,
    CinemaScreenApproach,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CivicVenue {
    Bank,
    Cinema,
}

/// The projection fittings of either supported multi-storey cinema plan.
pub fn auditoriums(plan: &BuildingPlan) -> Option<Vec<twin::Auditorium>> {
    twin::screens(plan)
        .map(Vec::from)
        .or_else(|| neighborhood::auditorium(plan).map(|hall| vec![hall]))
}

impl BuildingPlan {
    pub fn civic_venue(&self) -> Option<CivicVenue> {
        if self.kind != BuildingKind::Civic {
            return None;
        }
        self.props.iter().find_map(|s| match s.role {
            PropRole::DepositBox => Some(CivicVenue::Bank),
            PropRole::CinemaScreen => Some(CivicVenue::Cinema),
            _ => None,
        })
    }
}

impl RegionalWorld {
    pub fn public_venues(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.settlement_tracts()
            .iter()
            .flat_map(|d| &d.parcels)
            .chain(self.urban_districts().iter().flat_map(|d| &d.parcels))
            .filter_map(TractParcel::plan_ref)
            .filter(|b| b.civic_venue().is_some())
    }
    pub(super) fn fit_public_venues(&mut self) {
        let seed = self.seed;
        let mut sites: Vec<_> = self
            .settlement_tracts()
            .iter()
            .flat_map(|d| &d.parcels)
            .chain(self.urban_districts().iter().flat_map(|d| &d.parcels))
            .filter(|p| {
                p.kind == TractParcelKind::Service
                    && p.plan_ref().is_some_and(|b| b.kind == BuildingKind::Civic)
            })
            .map(|p| (sample(seed, 0x9ad3_4cc8, p.id.x, p.id.y), p.id))
            .collect();
        sites.sort_unstable();
        // Retain ordinary public offices alongside the new venues.
        let selected: std::collections::BTreeMap<_, _> = sites
            .iter()
            .take(sites.len() * 2 / 3)
            .enumerate()
            .map(|(i, &(_, id))| {
                (
                    id,
                    if i % 2 == 0 {
                        CivicVenue::Bank
                    } else {
                        CivicVenue::Cinema
                    },
                )
            })
            .collect();
        for p in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if let Some(&kind) = selected.get(&p.id) {
                let forward = p.forward;
                if let Some(plan) = p.plan.as_mut() {
                    fit(
                        plan,
                        forward,
                        kind,
                        super::fitted_public_washrooms(self.version),
                    );
                }
            }
        }
    }
}

fn fit(plan: &mut BuildingPlan, [dx, dy]: [i32; 2], venue: CivicVenue, washrooms: bool) {
    use FloorCellKind::{Door, Room, Wall};
    use PropRole::{Chair, CinemaScreen, Counter, DepositBox, Shelf, Table};
    use RoomKind::{Bath, Meeting, Reading, Service, Staff, Storage};
    let origin = plan.door;
    let local = |p: Point| {
        (
            (p.x - origin.x) * dy - (p.y - origin.y) * dx,
            (p.x - origin.x) * dx + (p.y - origin.y) * dy,
        )
    };
    let world = |x: i32, y: i32| Point::new(origin.x + x * dy + y * dx, origin.y - x * dx + y * dy);
    let Some(floor) = plan
        .resolved_storeys
        .as_mut()
        .and_then(|storeys| storeys.floor_mut(0))
    else {
        return;
    };
    let Some(left) = floor.cells.iter().map(|c| local(c.point).0).min() else {
        return;
    };
    let Some(right) = floor.cells.iter().map(|c| local(c.point).0).max() else {
        return;
    };
    let Some(back) = floor.cells.iter().map(|c| local(c.point).1).max() else {
        return;
    };
    // The bank has a public teller lobby, a private office and a lockbox room.
    // The auditorium has a continuous central aisle and a separate ticket lobby and WC.
    let divider = match venue {
        CivicVenue::Bank => back - 4,
        CivicVenue::Cinema => 3,
    };
    for c in &mut floor.cells {
        let (x, y) = local(c.point);
        c.kind = if c.point == origin {
            Door
        } else if x == left || x == right || y == 0 || y == back {
            Wall
        } else if y == divider {
            if (venue == CivicVenue::Cinema && x == 0)
                || (venue == CivicVenue::Bank && (x == -3 || x == 3))
            {
                Door
            } else {
                Wall
            }
        } else if venue == CivicVenue::Bank {
            if y < divider {
                Room(Service)
            } else if x == 0 {
                Wall
            } else if x < 0 {
                if washrooms && x == -1 && (y == divider + 1 || y == divider + 2) && left < -1 {
                    Room(Bath)
                } else {
                    Room(Staff)
                }
            } else {
                Room(Storage)
            }
        } else if y > divider {
            Room(Meeting)
        } else if x == left + 4 {
            if y == 2 { Door } else { Wall }
        } else if x < left + 4 {
            Room(Bath)
        } else {
            Room(Reading)
        };
    }
    floor.props.clear();
    let mut add = |x, y, role, fx, fy| {
        let a = world(x, y);
        let b = world(x + fx, y + fy);
        let facing = crate::geom::facing_between(a, b).unwrap_or(0);
        floor.props.push(PropSlot {
            point: a,
            role,
            facing,
        });
    };
    match venue {
        CivicVenue::Bank => {
            for x in [-2, -1, 1, 2] {
                add(x, divider - 1, Counter, 0, -1);
            }
            add(left + 1, 2, Chair, 1, 0);
            add(right - 1, 2, Chair, -1, 0);
            add(left + 1, back - 1, Table, 0, -1);
            add(-2, back - 1, Chair, 0, -1);
            add(left + 1, back - 2, Shelf, 1, 0);
            if washrooms && left < -1 {
                add(-1, divider + 1, Counter, -1, 0);
                add(-1, divider + 2, Shelf, -1, 0);
            }
            for x in 2..right - 1 {
                add(x, back - 1, DepositBox, 0, -1);
            }
        }
        CivicVenue::Cinema => {
            add(left + 1, 1, Counter, 0, 1);
            if washrooms {
                add(left + 2, 1, Shelf, 0, 1);
            }
            add(right - 1, 1, Table, 0, 1);
            add(right - 1, 2, Shelf, -1, 0);
            add(right - 1, divider + 1, Table, -1, 0);
            for y in (divider + 2..back - 1).step_by(2) {
                for x in left + 2..=right - 2 {
                    if x.abs() > 1 {
                        add(x, y, Chair, 0, 1);
                    }
                }
            }
            add(0, back - 1, CinemaScreen, 0, -1);
        }
    }
    floor.props.sort_unstable_by_key(|p| p.point);
    plan.props = floor.props.clone();
    plan.room_tiles = floor
        .cells
        .iter()
        .filter_map(|c| match c.kind {
            Room(k) => Some((c.point, k)),
            Door => Some((c.point, RoomKind::Circulation)),
            _ => None,
        })
        .collect();
    plan.room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
}
