//! Decide which supply to walk to before interrupting work. This is
//! a quote for the current decision, never a reservation. Cooking,
//! settlement and the water service still check custody on arrival.
use super::*;
use crate::needs::NeedsPacked;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Supply {
    Portion(StoreyPosition, Point),
    Diner(Point),
    Grocer(Point),
    Drink(StoreyPosition, Option<Point>),
}

impl Supply {
    pub(super) fn destination(self) -> (AiGoal, StoreyPosition, Option<Point>) {
        let street = |point| StoreyPosition { point, level: 0 };
        match self {
            Self::Portion(at, site) => (AiGoal::EatMeal, at, Some(site)),
            Self::Diner(site) => (AiGoal::DineOut, street(site), Some(site)),
            Self::Grocer(site) => (AiGoal::ShopGroceries, street(site), Some(site)),
            Self::Drink(at, site) => (AiGoal::DrinkWater, at, site),
        }
    }

    /// Keep an active trip to water. When both needs are acute, compare
    /// the time until they damage health. At equal urgency a drink is
    /// quicker than starting a recipe. An empty pantry cannot win.
    pub(super) fn choose(
        needs: NeedsPacked,
        previous: AiGoal,
        meal: Option<Self>,
        drink: Option<(StoreyPosition, Option<Point>)>,
    ) -> Option<Self> {
        let Some((at, site)) = drink else { return meal };
        if meal.is_none()
            || previous == AiGoal::DrinkWater
            || (needs.thirst >= 80 && needs.thirst_deadline() <= needs.hunger_deadline())
        {
            Some(Self::Drink(at, site))
        } else {
            meal
        }
    }

    /// A distant toilet can be selected early to allow for the walk
    /// back. Keep a nearer drink when that detour would cross the harm
    /// threshold. A shared bathroom can still serve the toilet first.
    pub(super) fn drink_first(
        self,
        needs: NeedsPacked,
        drives: CharacterDrivesPacked,
        here: StoreyPosition,
        restroom: StoreyPosition,
    ) -> bool {
        let Self::Drink(source, _) = self else {
            return false;
        };
        if needs.thirst < 80 || drives.bladder < 40 || source == restroom {
            return false;
        }
        let water = approach::fixture_ticks(here, source);
        let relief = approach::fixture_ticks(here, restroom);
        if water >= relief {
            return false;
        }
        let via_restroom = u64::from(relief)
            + u64::from(atomic_spec(AtomicKind::UseToilet).fixture_ticks())
            + u64::from(approach::fixture_ticks(restroom, source));
        let deadline = needs.thirst_deadline();
        deadline <= via_restroom
            && (deadline < drives.bladder_deadline() || deadline == 0 && water == 0)
    }

    pub(super) fn interrupts(self, needs: NeedsPacked, action: Option<AtomicKind>) -> bool {
        if matches!(
            action,
            Some(AtomicKind::UseToilet | AtomicKind::EatMeal | AtomicKind::DrinkWater)
        ) {
            return false;
        }
        let pressure = if matches!(self, Self::Drink(..)) {
            needs.thirst
        } else {
            needs.hunger
        };
        pressure >= 80
            && (action != Some(AtomicKind::Sleep) || needs.fatigue < 92 || pressure >= 88)
    }
}

pub(super) struct MealRequest<'a> {
    pub here: StoreyPosition,
    pub indoors: bool,
    pub home: Point,
    pub circuit: &'a AgentCircadianCircuit,
    pub at_home: bool,
    pub return_ticks: u32,
    pub packed: bool,
    pub supplied: bool,
    /// Remaining ticks on a dispatched order large enough for the family.
    pub arrival: Option<u32>,
    pub blocked: &'a [Point],
}

impl MealRequest<'_> {
    pub(super) fn find(&self, world: &Sandbox, id: AgentId, minute: u16) -> Option<Supply> {
        let from = self.here;
        let distance = |a: Point, b: Point| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        if self.packed && self.return_ticks > 48 && self.indoors {
            return Some(Supply::Portion(from, from.point));
        }
        let home = Supply::Portion(self.circuit.home_kitchen, self.home);
        if self.supplied && (self.packed || self.return_ticks <= 64) {
            return Some(home);
        }
        let diner = world.find_open_diner_near(from, minute, world.economy_agent_id(id), |d| {
            distance(d, self.home) <= 260 && !self.blocked.contains(&d)
        });
        if let Some(d) = diner
            && (!self.supplied
                || approach::HomeApproach::service_ticks(from, d) < self.return_ticks)
        {
            return Some(Supply::Diner(d));
        }
        if self.supplied {
            return Some(home);
        }
        let shop = world.find_stocked_grocery_near(id, minute, AiGoal::ShopGroceries, |site| {
            if distance(site, from.point) > GROCERY_WALK_RANGE
                || distance(site, self.home) > 280
                || self.blocked.contains(&site)
            {
                return false;
            }
            // A delivery is not edible until it arrives. Only go to
            // the counter if it can beat both the truck and our walk home.
            let outbound = self
                .circuit
                .home_approach
                .outbound_ticks(from, site, self.at_home);
            self.arrival
                .is_none_or(|eta| self.return_ticks.max(eta) > outbound)
        })?;
        Some(Supply::Grocer(shop))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_order_accounts_for_both_approaches_and_the_time_left_to_get_there() {
        let pos = |x, level| StoreyPosition {
            point: Point::new(x, 0),
            level,
        };
        let here = pos(0, 0);
        let first = |thirst, bladder, source, restroom| {
            let needs = NeedsPacked {
                thirst,
                ..Default::default()
            };
            let drives = CharacterDrivesPacked {
                bladder,
                ..Default::default()
            };
            Supply::Drink(source, None).drink_first(needs, drives, here, restroom)
        };
        assert!(first(90, 42, pos(35, 0), pos(-105, 1)));
        assert!(first(94, 60, here, pos(0, 2)));
        assert!(!first(80, 45, here, pos(5, 0)));
        assert!(!first(90, 42, pos(35, 0), pos(35, 0)));
        assert!(!first(90, 42, pos(35, 0), pos(6, 0)));
        assert!(!first(92, 84, pos(35, 0), pos(-105, 1)));
        assert!(!first(95, 85, pos(1, 0), pos(-30, 0)));
        assert!(first(95, 85, here, pos(-30, 0)));
    }

    #[test]
    fn an_available_supply_wins_a_conflict_before_an_action_is_abandoned() {
        let kitchen = StoreyPosition {
            point: Point::new(1, 9),
            level: 3,
        };
        let tap = StoreyPosition {
            point: Point::new(3, 8),
            level: 3,
        };
        let drink = (tap, Some(kitchen.point));
        let water = Supply::Drink(drink.0, drink.1);
        for meal in [
            Supply::Portion(kitchen, kitchen.point),
            Supply::Diner(Point::new(10, 2)),
            Supply::Grocer(Point::new(15, -2)),
        ] {
            let ask = |hunger, thirst, previous, food, water| {
                Supply::choose(
                    NeedsPacked {
                        hunger,
                        thirst,
                        ..Default::default()
                    },
                    previous,
                    food,
                    water,
                )
            };
            assert_eq!(
                ask(93, 82, AiGoal::Idle, Some(meal), Some(drink)),
                Some(meal)
            );
            assert_eq!(
                ask(90, 89, AiGoal::Idle, Some(meal), Some(drink)),
                Some(water)
            );
            assert_eq!(
                ask(100, 100, AiGoal::EatMeal, Some(meal), Some(drink)),
                Some(water)
            );
            assert_eq!(
                ask(100, 88, AiGoal::DrinkWater, Some(meal), Some(drink)),
                Some(water)
            );
            assert_eq!(
                ask(95, 99, AiGoal::DrinkWater, Some(meal), None),
                Some(meal)
            );
            assert_eq!(
                ask(100, 65, AiGoal::EatMeal, None, Some(drink)),
                Some(water)
            );
            assert_eq!(ask(99, 99, AiGoal::EatMeal, None, None), None);
        }
    }
}
