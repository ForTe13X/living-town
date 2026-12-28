//! Housing is an inventory of usable units in the active world. Each unit
//! offers real, distinct positions for the largest supported household. A
//! proposed building, an unused roof or a guessed offset is never an address.
use crate::{Sandbox, households};
use rustc_hash::FxHashSet;
use worldgen::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    regional::{NonGridBuildingRole, NonGridInteriorFixtures},
    storeys::{FloorCellKind, StoreyPosition, plan_building},
};

mod rest;
mod vacancies;
pub(crate) use vacancies::{Listing, UnitIndex};
const HOUSEHOLD_CAPACITY: usize = 5;

/// Private standing positions in one unit, independent of occupancy and
/// workplace. The same set determines spawn slots and resident services.
#[derive(Clone, Debug, Default)]
pub(crate) struct HomeFloor {
    level: i8,
    points: std::sync::Arc<[Point]>,
    rest: std::sync::Arc<[Point]>,
    passages: std::sync::Arc<[Point]>,
}

impl HomeFloor {
    pub(crate) fn from_points(level: i8, mut points: Vec<Point>) -> Self {
        points.sort_unstable();
        points.dedup();
        Self {
            level,
            points: points.into(),
            rest: Default::default(),
            passages: Default::default(),
        }
    }

    pub(crate) fn contains(&self, at: StoreyPosition) -> bool {
        self.level == at.level && self.points.binary_search(&at.point).is_ok()
    }

    pub(crate) fn positions(&self) -> impl Iterator<Item = StoreyPosition> + '_ {
        self.points.iter().map(move |&point| StoreyPosition {
            point,
            level: self.level,
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct DwellingLot {
    pub building: Point,
    pub home: StoreyPosition,
    pub slots: Vec<StoreyPosition>,
    pub district: Point,
    pub beds: u8,
    pub floor: HomeFloor,
}

impl DwellingLot {
    pub(super) fn fits(&self, members: usize) -> bool {
        self.slots.len() >= members && self.floor.rest.len() >= members
    }
}

#[derive(Default)]
pub(super) struct HousingStock {
    pub units: Vec<DwellingLot>,
    // Pantry and toiletry accounts are currently keyed by planar address.
    // A second flat must never take the first household's store of food.
    pantry_addresses: FxHashSet<Point>,
    occupied: FxHashSet<StoreyPosition>,
}

impl HousingStock {
    fn offer(
        &mut self,
        building: Point,
        district: Point,
        level: i8,
        beds: u8,
        floor: HomeFloor,
        points: impl IntoIterator<Item = Point>,
    ) {
        let mut slots = Vec::with_capacity(HOUSEHOLD_CAPACITY);
        for point in points {
            let pos = StoreyPosition { point, level };
            if point == building
                || !floor.contains(pos)
                || floor.passages.binary_search(&point).is_ok()
                || self.occupied.contains(&pos)
                || slots.contains(&pos)
            {
                continue;
            }
            if slots.is_empty() && self.pantry_addresses.contains(&point) {
                continue;
            }
            slots.push(pos);
            if slots.len() == HOUSEHOLD_CAPACITY {
                let home = slots[0];
                self.occupied.extend(slots.iter().copied());
                self.pantry_addresses.insert(home.point);
                self.units.push(DwellingLot {
                    building,
                    home,
                    slots,
                    district,
                    beds,
                    floor,
                });
                break;
            }
        }
    }

    pub fn survey_town(&mut self, district: Point, fx: &NonGridInteriorFixtures) {
        use NonGridBuildingRole::{ApartmentBlock, ResidentialHouse};
        for level in 0..fx.storey_count as i8 {
            let role = fx.role.use_on_floor(level);
            if !matches!(role, ApartmentBlock | ResidentialHouse) {
                continue;
            }
            let beds = fx.beds.iter().filter(|a| a.level == level).count();
            if beds == 0 {
                continue;
            }
            let before = self.units.len();
            let domestic = fx
                .beds
                .iter()
                .chain(&fx.dining_seats)
                .chain(&fx.kitchens)
                .filter(|a| a.level == level)
                .map(|a| a.point);
            self.offer(
                fx.door,
                district,
                level,
                beds.min(4) as u8,
                HomeFloor::from_points(
                    level,
                    fx.reachable_tiles(level)
                        .filter(|&p| p != fx.stair_tile && p != fx.entry && p != fx.door)
                        .collect(),
                )
                .with_rest(
                    |p| {
                        let floor = fx.floor(level)?;
                        if floor
                            .openings
                            .iter()
                            .any(|o| p == o.inside || p == o.outside)
                            || crate::cardinal_neighbors(fx.landing(level), p)
                        {
                            return None;
                        }
                        if fx.beds.iter().any(|a| a.point == p && a.level == level) {
                            Some(0)
                        } else if floor.fitting_at(p).is_some() {
                            None
                        } else {
                            Some(1)
                        }
                    },
                    |a, b| fx.allows_step(level, a, b),
                ),
                domestic
                    .chain(fx.reachable_tiles(level))
                    .filter(|&p| p != fx.stair_tile && p != fx.entry && fx.walkable(level, p)),
            );
            // A private house is one home even when it has an upper bedroom.
            if role == ResidentialHouse && self.units.len() != before {
                return;
            }
        }
    }

    pub fn survey_outpost(&mut self, world: &Sandbox, district: Point, b: &BuildingPlan) {
        if !matches!(b.kind, BuildingKind::Outpost(_)) {
            return;
        }
        let mut cells: Vec<_> = b
            .room_tiles
            .iter()
            .filter_map(|&(p, r)| {
                (matches!(r, RoomKind::Rest | RoomKind::Circulation)
                    && p != b.door
                    && p != b.supply
                    && !b.props.iter().any(|prop| prop.point == p)
                    && world.effective_building_id_at(p) == Some(b.id)
                    && world.ground_is_walkable(p))
                .then_some((r != RoomKind::Rest, p))
            })
            .collect();
        cells.sort_unstable();
        let standing: Vec<_> = cells.into_iter().map(|(_, p)| p).collect();
        self.offer(
            b.id,
            district,
            0,
            1,
            HomeFloor::from_points(0, standing.clone()).with_rest(
                |p| {
                    (!crate::cardinal_neighbors(b.door, p)).then(|| {
                        u8::from(
                            !b.room_tiles
                                .iter()
                                .any(|&(q, r)| q == p && r == RoomKind::Rest),
                        )
                    })
                },
                |_, _| true,
            ),
            standing,
        );
    }

    pub fn survey_grid(&mut self, world: &Sandbox, district: Point, b: &BuildingPlan) {
        if b.dwellings.is_empty() && !households::is_residential_kind(b.kind) {
            return;
        }
        let owned;
        let storeys = if let Some(plan) = &b.resolved_storeys {
            plan.as_ref()
        } else {
            owned = plan_building(b);
            &owned
        };
        let mut collect = |level: i8, unit: Option<&[Point]>| {
            let Some(floor) = storeys.floor(level) else {
                return;
            };
            if level < 0 || (level > 0 && !storeys.stairs.iter().any(|s| s.upper.level == level)) {
                return;
            }
            let mut options = Vec::new();
            let mut rest = 0usize;
            for cell in &floor.cells {
                let FloorCellKind::Room(room) = cell.kind else {
                    continue;
                };
                let point = cell.point;
                if unit.is_some_and(|cells| cells.binary_search(&point).is_err()) {
                    continue;
                }
                if room == RoomKind::Rest {
                    rest += 1;
                }
                if floor.props.iter().any(|p| p.point == point)
                    || (level == 0 && b.props.iter().any(|p| p.point == point))
                    || storeys.domestic_blocks_at(level, point)
                    || b.domestic_blocks_at(level, point)
                    || storeys
                        .stairs
                        .iter()
                        .any(|s| s.upper.point == point || s.lower.point == point)
                {
                    continue;
                }
                options.push((households::room_slot_priority(room), point.y, point.x));
            }
            options.sort_unstable();
            let bedrooms = if unit.is_some() {
                (rest / 8).clamp(1, 4) as u8
            } else {
                households::estimate_bedrooms_in_plan(b)
            };
            self.offer(
                b.id,
                district,
                level,
                bedrooms,
                HomeFloor::from_points(
                    level,
                    options.iter().map(|&(_, y, x)| Point::new(x, y)).collect(),
                )
                .with_rest(
                    |p| {
                        if crate::cardinal_neighbors(b.door, p)
                            || storeys.stairs.iter().any(|s| {
                                [s.upper, s.lower].iter().any(|at| {
                                    at.level == level && crate::cardinal_neighbors(at.point, p)
                                })
                            })
                            || floor.edges.iter().any(|e| {
                                (e.a == p || e.b == p)
                                    && matches!(
                                        e.kind,
                                        worldgen::storeys::FloorEdgeKind::Door { .. }
                                    )
                            })
                            || [(0, 1), (0, -1), (1, 0), (-1, 0)]
                                .into_iter()
                                .any(|(dx, dy)| {
                                    floor.cell(Point::new(p.x + dx, p.y + dy))
                                        == Some(FloorCellKind::Door)
                                })
                        {
                            return None;
                        }
                        match floor.cell(p)? {
                            FloorCellKind::Room(RoomKind::Rest) => Some(0),
                            FloorCellKind::Room(RoomKind::Living) => Some(1),
                            FloorCellKind::Room(RoomKind::Bath) => None,
                            _ => Some(2),
                        }
                    },
                    |a, b| {
                        floor.edge_between(a, b).is_none_or(|e| {
                            matches!(e.kind, worldgen::storeys::FloorEdgeKind::Door { .. })
                        })
                    },
                ),
                options
                    .into_iter()
                    .map(|(_, y, x)| Point::new(x, y))
                    .filter(|&p| {
                        level != 0
                            || world.effective_building_id_at(p) == Some(b.id)
                                && world.ground_is_walkable(p)
                    }),
            );
        };
        if b.dwellings.is_empty() {
            // Earlier simple houses have one undivided residential plan.
            let count = if b.kind == BuildingKind::Apartment {
                b.storeys
            } else {
                1
            };
            for level in 0..count as i8 {
                collect(level, None);
            }
        } else {
            for unit in &b.dwellings {
                collect(unit.entrance.level, Some(&unit.cells));
            }
        }
    }
}

#[cfg(test)]
mod tests;
