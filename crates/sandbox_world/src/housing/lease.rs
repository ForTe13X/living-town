//! A pantry address identifies a dwelling, not every room within it.
//! Keep one floor per unit unless there is a private route upstairs.
//! The survey owns the signed walkable cells and their sleeping places.
use super::rest::Place;
use super::{
    BuildingKind, BuildingPlan, FloorCellKind, HOUSEHOLD_CAPACITY, HomeFloor, NonGridBuildingRole,
    NonGridInteriorFixtures, Point, StoreyPosition,
};
use rustc_hash::FxHashSet;
use std::sync::Arc;
use worldgen::{
    furnishing::service::{ServiceFloor, WorkingSide},
    storeys::{BuildingStoreys, FloorPlan},
};

#[derive(Clone, Debug)]
pub(crate) struct HomeLease(Arc<[HomeFloor]>);

impl From<HomeFloor> for HomeLease {
    fn from(entry: HomeFloor) -> Self {
        Self(Arc::new([entry]))
    }
}

impl HomeLease {
    pub(crate) fn entry(&self) -> &HomeFloor {
        &self.0[0]
    }

    /// Only floors reached by the private stair belong to the entry lease.
    /// Another flat above the same door has its own roster and address.
    pub(crate) fn additional_sites(
        &self,
        building: Point,
    ) -> impl Iterator<Item = crate::inhabitants::Address> + '_ {
        self.0
            .iter()
            .skip(1)
            .map(move |floor| crate::inhabitants::Address::dwelling(building, floor.level, None))
    }

    pub(crate) fn contains(&self, at: StoreyPosition) -> bool {
        self.0.iter().any(|f| f.contains(at))
    }

    pub(crate) fn positions(&self) -> impl Iterator<Item = StoreyPosition> + '_ {
        self.0.iter().flat_map(HomeFloor::positions)
    }

    pub(super) fn capacity(&self) -> usize {
        self.0
            .iter()
            .map(|f| f.rest.len())
            .sum::<usize>()
            .min(HOUSEHOLD_CAPACITY)
    }

    /// All places proven usable together, in the order in which the
    /// household takes them. Keep the other places for a later arrival
    /// if a member is using a spare or has borrowed a bed.
    pub(crate) fn rest_places(&self) -> impl Iterator<Item = StoreyPosition> + '_ {
        self.0.iter().rev().flat_map(|floor| {
            floor.rest.iter().map(|&point| StoreyPosition {
                point,
                level: floor.level,
            })
        })
    }

    pub(crate) fn rest_for(&self, member: usize) -> Option<StoreyPosition> {
        // Prefer bedrooms away from the front hall. Each floor was checked
        // with all its sleepers in place, including an exit for each one.
        let mut index = member;
        for floor in self.0.iter().rev() {
            if index < floor.rest.len() {
                return floor.rest_for(index);
            }
            index -= floor.rest.len();
        }
        // Older saves can have more residents than the current survey permits.
        self.entry().rest_for(self.entry().rest.len() + index)
    }

    pub(crate) fn extension(&self, at: StoreyPosition) -> Option<StoreyPosition> {
        let floor = self.0.iter().find(|f| f.level == at.level)?;
        let &(_, point) = floor.extensions.iter().find(|(a, _)| *a == at.point)?;
        Some(StoreyPosition { point, ..at })
    }

    pub(super) fn town(
        b: &worldgen::regional::NonGridBuilding,
        fx: &NonGridInteriorFixtures,
        level: i8,
    ) -> Self {
        let mut floors = vec![HomeFloor::town(b, fx, level)];
        if fx.role == NonGridBuildingRole::ResidentialHouse {
            for next in level.saturating_add(1)..fx.storey_count as i8 {
                if !fx.walkable(next - 1, fx.stair_tile) || !fx.walkable(next, fx.stair_tile) {
                    break;
                }
                floors.push(HomeFloor::town(b, fx, next));
            }
        }
        Self(floors.into())
    }

    pub(super) fn grid(
        world: &crate::Sandbox,
        b: &BuildingPlan,
        storeys: &BuildingStoreys,
        entry: HomeFloor,
    ) -> Self {
        if b.kind != BuildingKind::House
            || b.dwellings.len() > 1
            || entry.level != 0
            || storeys.stairs.is_empty()
        {
            return entry.into();
        }
        // Walk from the front door. A disconnected landing or a repeated
        // footprint on an unconnected level cannot extend this lease.
        let mut levels = vec![entry];
        let mut start = StoreyPosition {
            point: b.door,
            level: 0,
        };
        while let Some(floor) = storeys.floor(start.level) {
            let access = ServiceFloor::new(b, storeys, floor);
            if !access.can_traverse(start.point) {
                break;
            }
            let mut reached = FxHashSet::default();
            reached.insert(start.point);
            let mut queue = vec![start.point];
            while let Some(at) = queue.pop() {
                for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
                    let p = Point::new(at.x + dx, at.y + dy);
                    if !reached.contains(&p)
                        && access.can_traverse(p)
                        && storeys.connected_on(floor, at, p)
                    {
                        reached.insert(p);
                        queue.push(p);
                    }
                }
            }
            if start.level != 0 {
                let points = reached
                    .iter()
                    .copied()
                    .filter(|&p| access.can_stand(p) && !access.landing(p))
                    .collect();
                levels.push(HomeFloor::grid(
                    b,
                    storeys,
                    floor,
                    &access.bed_places(world.seed(), world.generation_version()),
                    world.floor_pots(b, floor),
                    points,
                ));
            }
            let Some(next) = storeys
                .stairs
                .iter()
                .filter(|s| {
                    s.lower.level == start.level
                        && s.upper.level > start.level
                        && reached.contains(&s.lower.point)
                })
                .map(|s| s.upper)
                .min_by_key(|p| (p.level, p.point))
            else {
                break;
            };
            start = next;
        }
        Self(levels.into())
    }
}

impl HomeFloor {
    pub(super) fn grid(
        b: &BuildingPlan,
        storeys: &BuildingStoreys,
        floor: &FloorPlan,
        beds: &[WorkingSide],
        floor_pots: Arc<[Point]>,
        points: Vec<Point>,
    ) -> Self {
        let level = floor.level;
        let mut home = HomeFloor::from_points(level, points);
        home.floor_pots = floor_pots;
        home.with_rest(
            |p| {
                if level == 0 && crate::cardinal_neighbors(b.door, p)
                    || storeys.stairs.iter().any(|s| {
                        [s.upper, s.lower]
                            .iter()
                            .any(|at| at.level == level && crate::cardinal_neighbors(at.point, p))
                    })
                    || floor.edges.iter().any(|e| {
                        (e.a == p || e.b == p)
                            && matches!(e.kind, worldgen::storeys::FloorEdgeKind::Door { .. })
                    })
                    || [(0, 1), (0, -1), (1, 0), (-1, 0)]
                        .into_iter()
                        .any(|(dx, dy)| {
                            floor.cell(Point::new(p.x + dx, p.y + dy)) == Some(FloorCellKind::Door)
                        })
                {
                    return None;
                }
                match floor.cell(p)? {
                    FloorCellKind::Room(_) if beds.iter().any(|s| s.approach == p) => {
                        Some(Place::Control)
                    }
                    FloorCellKind::Room(room) => Place::in_room(room),
                    _ => Some(Place::Other),
                }
            },
            |a, b| storeys.connected_on(floor, a, b),
        )
    }
}
