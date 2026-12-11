//! Occupied grade presentation for a produce shop below independently owned flats.
use std::collections::BTreeSet;

use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    BuildingPlan, Point, RoomKind,
    regional::GROCERY_HANDLING_REGION_GENERATOR_VERSION,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan},
};

const OPERATING_FILL: f32 = 0.65;

fn applies(version: u32, level: i8) -> bool {
    version >= GROCERY_HANDLING_REGION_GENERATOR_VERSION && level == 0
}

#[derive(Clone, Copy)]
pub(crate) struct Section {
    owner: Point,
    first_level: i8,
}

impl Section {
    fn fit(grade: &FloorPlan, upper: &BuildingStoreys) -> Option<Self> {
        let first_level = upper
            .floors
            .iter()
            .filter(|floor| {
                floor.level > grade.level
                    && grade.cells.iter().any(|cell| {
                        cell.kind.walkable()
                            && floor
                                .cell(cell.point)
                                .is_some_and(|kind| kind != FloorCellKind::Opening)
                    })
            })
            .map(|floor| floor.level)
            .min()?;
        Some(Self {
            owner: upper.id,
            first_level,
        })
    }

    pub(crate) fn hides(self, owner: Point, level: i8) -> bool {
        owner == self.owner && level >= self.first_level
    }
}

#[derive(Default)]
pub(crate) struct Selection {
    grade: Option<(u64, u32, Point)>,
    section: Option<Section>,
}

impl Selection {
    pub(crate) fn update(&mut self, world: &Sandbox, active: Option<Point>) -> Option<Section> {
        let version = world.generation_version();
        let grade = active
            .filter(|_| applies(version, world.player_level()))
            .map(|building| (world.seed(), version, building));
        if self.grade != grade {
            self.grade = grade;
            self.section = grade.and_then(|(_, _, building)| {
                let plan = world
                    .active_building_plan()
                    .filter(|plan| plan.id == building)?;
                super::compound_grocery::fit(world, plan)?;
                let floor = plan.resolved_storeys.as_deref()?.floor(0)?;
                let WorldSource::Region(region) = world.worldgen() else {
                    return None;
                };
                let lobby = region.compound_for_building(building)?.lobby;
                let projected = region
                    .buildings_in_chunk(lobby.chunk())
                    .into_iter()
                    .find(|plan| plan.id == lobby)?;
                Section::fit(floor, projected.resolved_storeys.as_deref()?)
            });
        }
        self.section
    }
}

pub(super) fn public_sales(
    world: &Sandbox,
    plan: &BuildingPlan,
    floor: &FloorPlan,
) -> Option<BTreeSet<Point>> {
    if !applies(world.generation_version(), floor.level) {
        return None;
    }
    let fit = super::compound_grocery::fit(world, plan)?;
    Some(public_room(floor, fit.sales.stand))
}

fn public_room(floor: &FloorPlan, stand: Point) -> BTreeSet<Point> {
    floor.room_region(stand, |point| {
        floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Retail))
    })
}

pub(super) fn lamp_gain(visibly_connected: bool, operating_public_room: bool) -> f32 {
    if visibly_connected {
        1.
    } else if operating_public_room {
        OPERATING_FILL
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{
        COMPOUND_GROCERY_REGION_GENERATOR_VERSION, CompoundGroceryKind, RegionalWorld,
    };

    #[test]
    fn occupied_grocery_cuts_the_actual_raised_owner_in_both_mirror_layouts() {
        let world =
            RegionalWorld::with_version(42, GROCERY_HANDLING_REGION_GENERATOR_VERSION).unwrap();
        let mut directions = [None; 2];
        let mut compact_visit = None;
        for (i, (door, kind)) in [
            (Point::new(31220, 293553), CompoundGroceryKind::Compact),
            (Point::new(-27694, 220411), CompoundGroceryKind::Extended),
        ]
        .into_iter()
        .enumerate()
        {
            let compound = world.compound_for_building(door).unwrap();
            directions[i] = Some(compound.forward);
            let plan = world
                .buildings_in_chunk(door.chunk())
                .into_iter()
                .find(|plan| plan.id == door)
                .unwrap();
            let grade = plan.resolved_storeys.as_deref().unwrap().floor(0).unwrap();
            let grocery = world.compound_grocery(&plan, grade).unwrap();
            assert_eq!(grocery.kind, kind);
            if kind == CompoundGroceryKind::Compact {
                compact_visit = Some((
                    door,
                    compound.lobby,
                    grocery.rear_door,
                    grocery.receiving_route.clone(),
                ));
            }
            let upper = world
                .buildings_in_chunk(compound.lobby.chunk())
                .into_iter()
                .find(|plan| plan.id == compound.lobby)
                .unwrap();
            let upper = upper.resolved_storeys.as_deref().unwrap();
            let cut = Section::fit(grade, upper).unwrap();
            assert!(!cut.hides(compound.lobby, 0));
            for level in [1, 2, 3] {
                assert!(cut.hides(compound.lobby, level));
                assert!(!cut.hides(compound.stationery.entrance, level));
                assert!(!cut.hides(door, level));
            }
            for work in [
                grocery.receiving,
                grocery.reserve,
                grocery.sales,
                grocery.checkout,
            ] {
                assert_eq!(
                    world.tract_compound_owner_on(work.stand, 1),
                    Some(compound.lobby)
                );
            }
            let retail = public_room(grade, grocery.sales.stand);
            assert!(retail.contains(&grocery.sales.stand));
            assert!(retail.contains(&grocery.checkout.stand));
            assert!(!retail.contains(&grocery.receiving.stand));
            assert!(!retail.contains(&grocery.reserve.stand));
            assert!(!retail.contains(&grocery.sales_door));
            assert!(
                retail
                    .iter()
                    .all(|&point| grade.cell(point) == Some(FloorCellKind::Room(RoomKind::Retail)))
            );
        }
        assert_eq!(directions, [Some([0, -1]), Some([0, 1])]);

        let (shop, lobby, rear, route) = compact_visit.unwrap();
        let mut world = Sandbox::from_region_at(world, route[0]).unwrap();
        let mut selection = Selection::default();
        assert!(world.active_interior().is_none());
        assert!(selection.update(&world, None).is_none());
        for next in route.iter().skip(1) {
            if *next == rear && !world.door_open(rear) {
                world.interact(rear);
                assert!(world.door_open(rear));
            }
            assert!(world.step(next.x - world.player().x, next.y - world.player().y));
        }
        let active = world.active_interior().map(|plan| plan.id);
        assert_eq!(active, Some(shop));
        assert!(selection.update(&world, active).unwrap().hides(lobby, 1));
        for next in route.iter().rev().skip(1) {
            assert!(world.step(next.x - world.player().x, next.y - world.player().y));
        }
        assert!(world.active_interior().is_none());
        assert!(selection.update(&world, None).is_none());
    }

    #[test]
    fn section_version_and_dimmed_sales_lights_leave_other_visibility_intact() {
        assert!(!applies(COMPOUND_GROCERY_REGION_GENERATOR_VERSION, 0));
        assert!(applies(GROCERY_HANDLING_REGION_GENERATOR_VERSION, 0));
        assert!(!applies(GROCERY_HANDLING_REGION_GENERATOR_VERSION, 1));
        assert_eq!(lamp_gain(true, true), 1.);
        assert_eq!(lamp_gain(true, false), 1.);
        assert_eq!(lamp_gain(false, false), 0.);
        assert!(lamp_gain(false, true) > 0. && lamp_gain(false, true) < 1.);
    }
}
