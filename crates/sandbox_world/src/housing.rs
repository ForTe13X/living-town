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

mod lease;
pub(crate) use lease::HomeLease;
mod rest;
pub(crate) use rest::town_bed_sides;
mod vacancies;
pub(crate) use vacancies::{HousingMarket, Listing, UnitIndex};
const HOUSEHOLD_CAPACITY: usize = 5;

/// Private standing positions and unobstructed rest places on one floor.
#[derive(Clone, Debug, Default)]
pub(crate) struct HomeFloor {
    level: i8,
    points: std::sync::Arc<[Point]>,
    rest: std::sync::Arc<[Point]>,
    extensions: std::sync::Arc<[(Point, Point)]>,
    passages: std::sync::Arc<[Point]>,
    // A pot can share a passage with a walker but cannot share a stopping place.
    floor_pots: std::sync::Arc<[Point]>,
}

impl HomeFloor {
    pub(crate) fn from_points(level: i8, mut points: Vec<Point>) -> Self {
        points.sort_unstable();
        points.dedup();
        Self {
            level,
            points: points.into(),
            rest: Default::default(),
            extensions: Default::default(),
            passages: Default::default(),
            floor_pots: Default::default(),
        }
    }

    pub(crate) fn contains(&self, at: StoreyPosition) -> bool {
        self.level == at.level && self.points.binary_search(&at.point).is_ok()
    }

    pub(crate) fn stops(&self) -> impl Iterator<Item = StoreyPosition> + '_ {
        self.positions()
            .filter(|p| !self.floor_pots.contains(&p.point) && !self.passages.contains(&p.point))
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
    pub lease: HomeLease,
    site: Option<crate::inhabitants::Address>,
}

impl DwellingLot {
    pub(super) fn has_local_household(&self, world: &Sandbox) -> bool {
        self.site.is_some_and(|entry| {
            std::iter::once(entry)
                .chain(self.lease.additional_sites(self.building))
                .any(|address| world.life.has_occupants(address))
        })
    }

    pub(super) fn fits(&self, members: usize) -> bool {
        self.slots.len() >= members && self.lease.capacity() >= members
    }

    /// Count a deterministic household only when the whole party fits.
    pub(super) fn planned_population(&self, seed: u64) -> Option<usize> {
        let n = households::planned_members(seed, self.home, self.beds);
        self.fits(n).then_some(n)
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

fn private_floor(fx: &NonGridInteriorFixtures, level: i8) -> bool {
    use NonGridBuildingRole::{ApartmentBlock, ResidentialHouse};
    matches!(
        fx.role.use_on_floor(level),
        ApartmentBlock | ResidentialHouse
    )
}

impl HousingStock {
    fn offer(
        &mut self,
        building: Point,
        district: Point,
        site: Option<crate::inhabitants::Address>,
        beds: u8,
        lease: impl Into<HomeLease>,
        points: impl IntoIterator<Item = Point>,
    ) {
        let lease = lease.into();
        let floor = lease.entry();
        let level = floor.level;
        let mut candidates = points
            .into_iter()
            .map(|point| StoreyPosition { point, level })
            .filter(|&pos| {
                pos.point != building
                    && floor.contains(pos)
                    && floor.passages.binary_search(&pos.point).is_err()
                    && !self.occupied.contains(&pos)
            });
        let mut slots = Vec::with_capacity(HOUSEHOLD_CAPACITY);
        for pos in candidates.by_ref() {
            if slots.contains(&pos)
                || slots.is_empty() && self.pantry_addresses.contains(&pos.point)
            {
                continue;
            }
            slots.push(pos);
            if slots.len() == HOUSEHOLD_CAPACITY {
                break;
            }
        }
        if slots.len() < HOUSEHOLD_CAPACITY {
            return;
        }
        // The first eligible address seeds the family and owns its pantry.
        // Move only the members who need a different patch of floor.
        let home = slots[0];
        for i in 0..slots.len() {
            if floor.floor_pots.contains(&slots[i].point) {
                let Some(free) =
                    candidates.find(|p| !floor.floor_pots.contains(&p.point) && !slots.contains(p))
                else {
                    return;
                };
                slots[i] = free;
            }
        }
        self.occupied.extend(slots.iter().copied());
        self.pantry_addresses.insert(home.point);
        self.units.push(DwellingLot {
            building,
            home,
            slots,
            district,
            beds,
            lease,
            site,
        });
    }

    pub fn survey_town(
        &mut self,
        district: Point,
        b: &worldgen::regional::NonGridBuilding,
        fx: &NonGridInteriorFixtures,
    ) {
        use NonGridBuildingRole::ResidentialHouse;
        for level in 0..fx.storey_count as i8 {
            let role = fx.role.use_on_floor(level);
            if !private_floor(fx, level) {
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
                None,
                beds.min(4) as u8,
                HomeLease::town(b, fx, level),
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
            None,
            1,
            HomeFloor::from_points(0, standing.clone()).with_rest(
                |p| {
                    if crate::cardinal_neighbors(b.door, p) {
                        return None;
                    }
                    let (_, room) = b.room_tiles.iter().find(|(q, _)| *q == p)?;
                    rest::Place::in_room(*room)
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
        let mut access = rustc_hash::FxHashMap::default();
        let mut collect = |level: i8, unit: Option<&worldgen::storeys::DwellingPlan>| {
            let Some(floor) = storeys.floor(level) else {
                return;
            };
            if level < 0 || (level > 0 && !storeys.stairs.iter().any(|s| s.upper.level == level)) {
                return;
            }
            let (access, beds, floor_pots) = access.entry(level).or_insert_with(|| {
                let access = worldgen::furnishing::service::ServiceFloor::new(b, storeys, floor);
                let beds = access.bed_places(world.seed(), world.generation_version());
                (access, beds, world.floor_pots(b, floor))
            });
            let mut options = Vec::new();
            let mut rest = 0usize;
            for cell in &floor.cells {
                let FloorCellKind::Room(room) = cell.kind else {
                    continue;
                };
                let point = cell.point;
                if unit.is_some_and(|u| u.cells.binary_search(&point).is_err()) {
                    continue;
                }
                if room == RoomKind::Rest {
                    rest += 1;
                }
                if !access.can_stand(point) || access.landing(point) {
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
                Some(crate::inhabitants::Address::dwelling(
                    b.id,
                    level,
                    unit.map(|u| u.entrance.point),
                )),
                bedrooms,
                HomeLease::grid(
                    world,
                    b,
                    storeys,
                    HomeFloor::grid(
                        b,
                        storeys,
                        floor,
                        beds,
                        floor_pots.clone(),
                        options.iter().map(|&(_, y, x)| Point::new(x, y)).collect(),
                    ),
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
                collect(unit.entrance.level, Some(unit));
            }
        }
    }
}

#[cfg(test)]
mod tests;
