//! Shared desk and visitor/staff approaches for a hotel with fitted waiting furniture.

use crate::{
    BuildingPlan, Point, PropRole, PropSlot,
    hall_hotel::{HallHotelProgram, HallHotelSpace},
    hotel::HotelSpace,
    regional::RegionalWorld,
    storeys::FloorCellKind,
};

use super::public_waiting;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HotelReceptionKind {
    MixedUse,
    DiningHall,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HotelReception {
    pub counter: PropSlot,
    /// The grade square directly in front of the counter.
    pub visitor: Point,
    /// The grade square directly behind the counter.
    pub staff: Point,
    pub kind: HotelReceptionKind,
}

/// Choose the reception desk next to the signed grade-level waiting group.
pub fn reception(world: &RegionalWorld, plan: &BuildingPlan) -> Option<HotelReception> {
    let waiting = public_waiting(plan)?;
    let [_, right] = waiting.seats.as_slice() else {
        return None;
    };
    let arrival = step(*right, waiting.facing);
    let grade = plan.resolved_storeys.as_deref()?.floor(0)?;
    let city = world
        .hotel_building_at(plan.id)
        .filter(|hotel| hotel.site.entrance == plan.id);
    let dining = world.hall_hotel_building_on(plan.id, 0).filter(|hotel| {
        hotel.site.entrance == plan.id && hotel.site.program == HallHotelProgram::Dining34
    });
    let supports = |counter: Point, contact| {
        grade.cell(contact).is_some_and(FloorCellKind::walkable)
            && grade.edge_between(counter, contact).is_none()
            && grade.props.iter().all(|s| s.point != contact)
    };
    grade
        .props
        .iter()
        .copied()
        .filter(|slot| slot.role == PropRole::Counter)
        .filter_map(|counter| {
            let visitor = step(counter.point, counter.facing);
            let staff = step(counter.point, (counter.facing + 2) % 4);
            if !supports(counter.point, visitor) || !supports(counter.point, staff) {
                return None;
            }
            let kind = if city.is_some_and(|hotel| {
                hotel.site.space_at(world.seed(), counter.point, 0) == Some(HotelSpace::Lobby)
            }) {
                HotelReceptionKind::MixedUse
            } else if dining.is_some_and(|hotel| {
                hotel.site.space_at(world.seed(), counter.point, 0) == Some(HallHotelSpace::Hall)
            }) {
                HotelReceptionKind::DiningHall
            } else {
                return None;
            };
            Some(HotelReception {
                counter,
                visitor,
                staff,
                kind,
            })
        })
        .min_by_key(|desk| {
            (
                desk.visitor.x.abs_diff(arrival.x) + desk.visitor.y.abs_diff(arrival.y),
                desk.counter.point,
            )
        })
}

fn step(point: Point, facing: u8) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(point.x + x, point.y + y)
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::regional::{
        HOTEL_LIGHTING_REGION_GENERATOR_VERSION, HOTEL_PUBLIC_FIT_REGION_GENERATOR_VERSION,
    };

    fn check_contacts(plan: &BuildingPlan, desk: HotelReception) {
        let grade = plan.resolved_storeys.as_deref().unwrap().floor(0).unwrap();
        assert!(grade.props.contains(&desk.counter));
        assert_eq!(desk.visitor, step(desk.counter.point, desk.counter.facing));
        assert_eq!(
            desk.staff,
            step(desk.counter.point, (desk.counter.facing + 2) % 4)
        );
        for contact in [desk.visitor, desk.staff] {
            assert!(grade.cell(contact).is_some_and(FloorCellKind::walkable));
            assert!(grade.edge_between(desk.counter.point, contact).is_none());
            assert!(grade.props.iter().all(|p| p.point != contact));
        }
    }

    #[test]
    fn reception_preserves_both_archived_plaques_and_fits_another_site() {
        let mixed = Point::new(63728, -214184);
        let dining = Point::new(-3614, -261056);
        for version in [
            HOTEL_PUBLIC_FIT_REGION_GENERATOR_VERSION,
            HOTEL_LIGHTING_REGION_GENERATOR_VERSION,
        ] {
            let world = RegionalWorld::with_version(42, version).unwrap();
            let city = world.hotel_building_at(mixed).unwrap().plan();
            let lowrise = world.hall_hotel_building_on(dining, 0).unwrap().plan();
            for (plan, kind, counter, visitor, staff) in [
                (
                    city,
                    HotelReceptionKind::MixedUse,
                    Point::new(63715, -214170),
                    Point::new(63716, -214170),
                    Point::new(63714, -214170),
                ),
                (
                    lowrise,
                    HotelReceptionKind::DiningHall,
                    Point::new(-3609, -261057),
                    Point::new(-3610, -261057),
                    Point::new(-3608, -261057),
                ),
            ] {
                let desk = reception(&world, plan).unwrap();
                assert_eq!(
                    (desk.kind, desk.counter.point, desk.visitor, desk.staff),
                    (kind, counter, visitor, staff)
                );
                check_contacts(plan, desk);
            }
        }

        let holdout =
            RegionalWorld::with_version(731, HOTEL_LIGHTING_REGION_GENERATOR_VERSION).unwrap();
        let city = holdout
            .hotel_building_at(Point::new(-114442, 292065))
            .unwrap();
        let dining = holdout
            .hall_hotel_building_on(Point::new(-55491, 136112), 0)
            .unwrap();
        let compact = holdout
            .first_hall_hotel(HallHotelProgram::Compact32)
            .unwrap();
        assert!(reception(&holdout, compact.plan()).is_none());
        for plan in [city.plan(), dining.plan()] {
            let desk = reception(&holdout, plan).unwrap();
            check_contacts(plan, desk);
            println!("holdout hotel {:?}: {desk:?}", plan.id);
        }
    }
}
