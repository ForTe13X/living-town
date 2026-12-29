//! Estimate the walk back to a meal without running a pathfinder for every
//! resident every minute. Resolve the fixed indoor part with the same stair
//! legs used for movement. A move to a different home rebuilds the circuit.
use crate::{Sandbox, storey::FloorLeg};
use worldgen::{Point, storeys::StoreyPosition};

/// Estimate a short fixture trip on either floor plan. The return to a
/// known kitchen can use the measured entrance and stair route below.
pub(super) fn fixture_ticks(from: StoreyPosition, to: StoreyPosition) -> u32 {
    walk(from.point, to.point).saturating_add(u32::from(from.level.abs_diff(to.level)) * 15)
}

fn walk(a: Point, b: Point) -> u32 {
    let d = a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y));
    d.saturating_add(d / 2)
}

#[derive(Debug, Clone, Copy)]
pub struct HomeApproach {
    entrance: Point,
    indoor_ticks: u32,
}

impl HomeApproach {
    pub(super) fn ground(at: Point) -> Self {
        Self {
            entrance: at,
            indoor_ticks: 0,
        }
    }

    pub(super) fn survey(world: &Sandbox, kitchen: StoreyPosition, building: Point) -> Self {
        if kitchen.level == 0 {
            return Self::ground(kitchen.point);
        }
        let goal = StoreyPosition {
            point: building,
            level: 0,
        };
        let mut at = kitchen;
        let mut ticks = 0;
        for _ in 0..kitchen.level.unsigned_abs() {
            let Some(FloorLeg::Stairs { landing, ascending }) = world.floor_leg(at, goal) else {
                break;
            };
            ticks += walk(at.point, landing) + 1;
            let landing = StoreyPosition {
                point: landing,
                ..at
            };
            at = world
                .with_floor_plan(landing, |plan| plan.stair_at(landing, ascending))
                .unwrap_or(StoreyPosition {
                    level: at.level - at.level.signum(),
                    ..landing
                });
            if at.level == 0 {
                break;
            }
        }
        if let Some((_, fx)) = world.resolve_non_grid_at(kitchen.point) {
            ticks += walk(at.point, fx.entry) + 1;
            Self {
                entrance: fx.door,
                indoor_ticks: ticks,
            }
        } else {
            Self {
                entrance: at.point,
                indoor_ticks: ticks,
            }
        }
    }

    pub(super) fn return_ticks(
        self,
        here: StoreyPosition,
        kitchen: StoreyPosition,
        at_home: bool,
    ) -> u32 {
        if at_home {
            return walk(here.point, kitchen.point);
        }
        // For a different building the initial descent is additional.
        walk(here.point, self.entrance) + self.indoor_ticks + u32::from(here.level.unsigned_abs())
    }

    pub(super) fn outbound_ticks(self, here: StoreyPosition, site: Point, at_home: bool) -> u32 {
        if at_home {
            self.indoor_ticks + walk(self.entrance, site) + 16
        } else {
            Self::service_ticks(here, site)
        }
    }

    /// Include the trip through the dining room and placing the order.
    pub(super) fn service_ticks(from: StoreyPosition, site: Point) -> u32 {
        walk(from.point, site) + 16 + u32::from(from.level.unsigned_abs())
    }

    /// Hunger increases once per fifteen minutes. Allow one short delay
    /// (e.g. waiting for a bathroom) before the emergency threshold.
    /// The start of the rest period is a soft deadline for a diner
    /// already in the queue. Allow at most half an hour to finish the
    /// walk and service. This cannot initiate a new outing.
    pub(super) fn finish_before_rest(
        from: StoreyPosition,
        site: Point,
        minute: u16,
        bedtime: u16,
    ) -> bool {
        let late = (minute + 1440 - bedtime) % 1440;
        u32::from(late) + Self::service_ticks(from, site) <= 30
    }

    /// Discretionary visits need a return leg, including the indoor
    /// stairs. A venue can close before the resident needs to be home.
    pub(super) fn fits_evening(
        self,
        from: StoreyPosition,
        site: Point,
        minute: u16,
        bedtime: u16,
    ) -> bool {
        let remaining = u32::from((bedtime + 1440 - minute) % 1440);
        let home = walk(site, self.entrance) + self.indoor_ticks;
        Self::service_ticks(from, site) + home <= remaining
    }

    pub(super) fn meal_due(ticks: u32, hunger: u8, at_home: bool) -> bool {
        let projected = ticks
            .saturating_add(60)
            .div_ceil(crate::needs::NeedsPacked::HUNGER_TICKS as u32);
        hunger >= 50 && (u32::from(hunger) + projected >= 82 || (at_home && hunger >= 65))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldSource;

    #[test]
    fn an_evening_trip_includes_the_walk_home_and_cannot_restart_at_bedtime() {
        let home = Point::new(5, 7);
        let from = StoreyPosition {
            point: home,
            level: 0,
        };
        let porch = HomeApproach::ground(home);
        let flat = HomeApproach {
            indoor_ticks: 12,
            ..porch
        };
        let site = Point::new(15, 7);
        assert!(porch.fits_evening(from, site, 1410, 20));
        assert!(!flat.fits_evening(from, site, 1410, 20));
        assert!(!porch.fits_evening(from, site, 10, 20));
    }

    #[test]
    fn a_queue_near_bedtime_has_a_bounded_grace_period_across_midnight() {
        let counter = Point::new(81, -215);
        let near = StoreyPosition {
            point: Point::new(81, -218),
            level: 0,
        };
        assert!(HomeApproach::finish_before_rest(near, counter, 3, 1436));
        assert!(!HomeApproach::finish_before_rest(near, counter, 8, 1436));
        assert!(!HomeApproach::finish_before_rest(
            near,
            Point::new(60, -215),
            1437,
            1436
        ));
    }

    #[test]
    fn a_kitchen_above_the_street_includes_both_approaches_and_every_flight() {
        for seed in [42, 573114, 99173] {
            let w = Sandbox::new_region_version(seed, 400).expect("town world for the return trip");
            let WorldSource::Region(region) = w.worldgen() else {
                unreachable!()
            };
            let mut count = 0;
            for b in region
                .non_grid_towns()
                .iter()
                .flat_map(|t| &t.buildings)
                .filter(|b| b.storeys >= 5)
            {
                let Some(fx) = region.shared_town_interior(b.id) else {
                    continue;
                };
                let Some(k) = fx.stoves().find(|a| a.level >= 4) else {
                    continue;
                };
                let kitchen = StoreyPosition {
                    point: k.point,
                    level: k.level,
                };
                let path = HomeApproach::survey(&w, kitchen, fx.door);
                assert_eq!(path.entrance, fx.door);
                let street = StoreyPosition {
                    point: fx.approach,
                    level: 0,
                };
                assert_eq!(
                    path.return_ticks(street, kitchen, false),
                    walk(fx.approach, fx.door)
                        + 1
                        + walk(fx.entry, fx.stair_tile)
                        + k.level as u32
                        + walk(fx.stair_tile, k.point)
                );
                assert_eq!(path.return_ticks(kitchen, kitchen, true), 0);
                count += 1;
                if count >= 6 {
                    break;
                }
            }
            assert_eq!(count, 6);
        }
        assert!(!HomeApproach::meal_due(18, 61, false));
        assert!(HomeApproach::meal_due(303, 61, false));
    }
}
