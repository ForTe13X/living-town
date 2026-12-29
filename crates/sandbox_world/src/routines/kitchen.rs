//! Food moves from a leased pantry to a person's hands, then through an
//! appliance to the plate. The quote fixes the ingredient. The final tick
//! checks custody again and exchanges one unit, without an early meal,
//! a temporary stock debit, or a refund to a different inventory.
use super::atomic::AtomicSpec;
use super::*;
use crate::needs::{NeedDeltas, NeedsPacked};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MealTask {
    Collect(ItemKind),
    Cook(ItemKind),
    Toast,
    Brew,
    Eat(ItemKind),
}

const HOT: &[ItemKind] = &ItemKind::STOVE_INPUTS;
const READY: &[ItemKind] = &ItemKind::READY_MEALS;

impl MealTask {
    pub fn ingredient(self) -> ItemKind {
        match self {
            Self::Collect(item) | Self::Cook(item) | Self::Eat(item) => item,
            Self::Toast => ItemKind::Bread,
            Self::Brew => ItemKind::CoffeeGrounds,
        }
    }
    pub fn output(self) -> Option<ItemKind> {
        match self {
            Self::Collect(item) => Some(item),
            Self::Cook(_) | Self::Toast => Some(ItemKind::PreparedBreakfast),
            Self::Brew => Some(ItemKind::BrewedCoffee),
            Self::Eat(_) => None,
        }
    }
    pub fn service(self) -> AffordanceKind {
        match self {
            Self::Collect(_) => AffordanceKind::Fridge,
            Self::Cook(_) => AffordanceKind::Stove,
            Self::Toast => AffordanceKind::Toaster,
            Self::Brew => AffordanceKind::CoffeeMachine,
            Self::Eat(_) => AffordanceKind::DiningChair,
        }
    }
    pub fn code(self) -> u8 {
        match self {
            Self::Collect(_) => atomic_code::COLLECT_INGREDIENT,
            Self::Cook(_) | Self::Toast => atomic_code::PREPARE_MEAL,
            Self::Brew => atomic_code::MAKE_COFFEE,
            Self::Eat(_) => atomic_code::EAT_MEAL,
        }
    }
    pub(super) fn spec(self) -> AtomicSpec {
        AtomicSpec {
            kind: AtomicKind::Kitchen(self),
            duration_ticks: match self {
                Self::Collect(_) => 3,
                Self::Cook(_) | Self::Eat(_) => 8,
                Self::Brew | Self::Toast => 4,
            },
            required_affordance: Some(self.service()),
            requires_power: !matches!(self, Self::Eat(_)),
            requires_water: matches!(self, Self::Brew | Self::Cook(ItemKind::PastaPack)),
            // Food stays in the original, spoilage-tracked inventory until
            // service succeeds. Only settle_meal_task can make the output.
            item_inputs: SmallVec::new(),
            item_outputs: SmallVec::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: matches!(self, Self::Eat(_)),
        }
    }

    pub(super) fn prompt(self) -> &'static str {
        match self {
            Self::Cook(ItemKind::Egg) => "Fry egg",
            Self::Cook(ItemKind::FishFillet) => "Pan-fry fish",
            Self::Cook(ItemKind::Meat) => "Sear meat",
            Self::Cook(ItemKind::Bacon) => "Fry bacon",
            Self::Cook(ItemKind::Ham) => "Grill ham",
            Self::Cook(ItemKind::Mushrooms) => "Sauté mushrooms",
            Self::Cook(ItemKind::PastaPack) => "Boil pasta",
            Self::Cook(ItemKind::Beans) => "Heat beans",
            Self::Cook(ItemKind::Bread) => "Pan-toast bread",
            Self::Toast => "Toast bread",
            Self::Brew => "Brew coffee",
            _ => self.ingredient().label(),
        }
    }
}

#[cfg(test)]
mod tests;

impl Sandbox {
    /// A service anywhere in this particular lease may be useful. A
    /// matching appliance across a partition or on another floor cannot
    /// turn a raw delivery into a serving.
    pub(crate) fn can_prepare_delivery(&self, id: AgentId, item: ItemKind) -> bool {
        if item.ready_to_eat() {
            return true;
        }
        let Some(hh) = self.household_of(id) else {
            return false;
        };
        ItemKind::STOVE_INPUTS.contains(&item)
            && self.building_has_power(hh.building)
            && (item != ItemKind::PastaPack || self.building_has_water(hh.building))
            && [
                AffordanceKind::Fridge,
                AffordanceKind::Stove,
                AffordanceKind::DiningChair,
            ]
            .into_iter()
            .all(|kind| self.home_services(id, kind).next().is_some())
    }

    pub(super) fn making_meal(&self, id: AgentId) -> bool {
        self.agent_routine(id)
            .and_then(|r| r.active_procedure.as_ref())
            .is_some_and(|p| {
                !p.completed
                    && matches!(
                        p.steps.last(),
                        Some(ProcedureStep::RunAtomic(AtomicKind::Kitchen(
                            MealTask::Eat(_)
                        )))
                    )
            })
    }

    /// Build a meal from the available services of this unit. Each
    /// step must still walk there, win the claim and supply the item.
    pub(super) fn plan_household_meal(&self, id: AgentId) -> Option<RoutineProcedure> {
        let hh = self.household_of(id)?;
        let available = |kind| {
            self.procedure_service(id, kind, self.inhabitant_tick())
                .is_some_and(|a| {
                    (!a.requires_power || self.building_has_power(a.building))
                        && (!a.requires_water || self.building_has_water(a.building))
                })
        };
        if !available(AffordanceKind::DiningChair) {
            return None;
        }
        let mut steps = Vec::with_capacity(6);
        let mut plan = |task: MealTask| {
            steps.push(ProcedureStep::MoveToAffordance {
                kind: task.service(),
                max_wait_ticks: 8,
            });
            steps.push(ProcedureStep::RunAtomic(AtomicKind::Kitchen(task)));
        };
        let carrying = |i| self.agent_bag_item_count(id, i) > 0;
        let fridge = available(AffordanceKind::Fridge);
        let stocked = |i| fridge && self.economy.spoilage.site_qty(hh.home.point, i) > 0;
        let stove = available(AffordanceKind::Stove);
        let toaster = available(AffordanceKind::Toaster);
        let prepared = ItemKind::PreparedBreakfast;
        let can_heat = |i| {
            (stove && (i != ItemKind::PastaPack || self.building_has_water(hh.building)))
                || (i == ItemKind::Bread && toaster)
        };

        if carrying(prepared) {
            plan(MealTask::Eat(prepared));
        } else if let Some(food) = HOT
            .iter()
            .copied()
            .find(|&i| can_heat(i) && (carrying(i) || stocked(i)))
        {
            if !carrying(food) {
                plan(MealTask::Collect(food));
            }
            plan(if food == ItemKind::Bread && toaster {
                MealTask::Toast
            } else {
                MealTask::Cook(food)
            });
            plan(MealTask::Eat(prepared));
        } else {
            let food = READY.iter().copied().find(|&i| carrying(i) || stocked(i))?;
            if !carrying(food) {
                plan(MealTask::Collect(food));
            }
            plan(MealTask::Eat(food));
        }
        Some(RoutineProcedure::new("household_meal", steps))
    }

    fn accessible_pantry(
        &self,
        id: AgentId,
        from: StoreyPosition,
        site: Point,
        at: StoreyPosition,
    ) -> Option<Point> {
        let hh = self.household_of(id)?;
        if hh.building != site || from.level != at.level {
            return None;
        }
        // Historical kitchens can advertise a solid refrigerator. Its
        // working tile must still be inside the actor's own dwelling.
        (self.resident_at_home(id, from)
            && (self.resident_at_home(id, at) || self.touches_service(from, at, site)))
        .then_some(hh.home.point)
    }

    pub(super) fn meal_offer(
        &self,
        id: AgentId,
        from: StoreyPosition,
        site: Point,
        at: StoreyPosition,
        service: AffordanceKind,
    ) -> Result<MealTask, &'static str> {
        let carrying = |item: &ItemKind| self.agent_bag_item_count(id, *item) > 0;
        let task = match service {
            AffordanceKind::Fridge => {
                let home = self
                    .accessible_pantry(id, from, site, at)
                    .ok_or("Household fridge")?;
                HOT.iter()
                    .chain(READY)
                    .copied()
                    .find(|&i| self.economy.spoilage.site_qty(home, i) > 0)
                    .map(MealTask::Collect)
                    .ok_or("Empty pantry")?
            }
            AffordanceKind::Stove => HOT
                .iter()
                .copied()
                .find(carrying)
                .map(MealTask::Cook)
                .ok_or("Bring an ingredient")?,
            AffordanceKind::Toaster if carrying(&ItemKind::Bread) => MealTask::Toast,
            AffordanceKind::Toaster => return Err("Bread required"),
            AffordanceKind::CoffeeMachine
                if carrying(&ItemKind::CoffeeGrounds) && carrying(&ItemKind::StonewareMug) =>
            {
                MealTask::Brew
            }
            AffordanceKind::CoffeeMachine => return Err("Bring ground coffee and a mug"),
            AffordanceKind::DiningChair => READY
                .iter()
                .copied()
                .find(carrying)
                .map(MealTask::Eat)
                .ok_or("Bring a ready-to-eat meal")?,
            _ => return Err("No food service here"),
        };
        self.meal_supplied(id, from, site, at, task)
            .then_some(task)
            .ok_or("No room for the serving")
    }

    pub(super) fn meal_supplied(
        &self,
        id: AgentId,
        from: StoreyPosition,
        site: Point,
        at: StoreyPosition,
        task: MealTask,
    ) -> bool {
        if task
            .output()
            .is_some_and(|i| self.agent_bag_item_count(id, i) == u16::MAX)
        {
            return false;
        }
        if let MealTask::Collect(item) = task {
            return item.supplies_meal()
                && self
                    .accessible_pantry(id, from, site, at)
                    .is_some_and(|home| self.economy.spoilage.site_qty(home, item) > 0);
        }
        let eligible = match task {
            MealTask::Cook(i) => HOT.contains(&i),
            MealTask::Eat(i) => READY.contains(&i),
            MealTask::Brew => self.agent_bag_item_count(id, ItemKind::StonewareMug) > 0,
            MealTask::Toast => true,
            MealTask::Collect(_) => unreachable!(),
        };
        eligible && self.agent_bag_item_count(id, task.ingredient()) > 0
    }

    pub(super) fn settle_meal_task(
        &mut self,
        id: AgentId,
        task: MealTask,
        site: Point,
        at: StoreyPosition,
        needs: &mut NeedsPacked,
    ) -> Option<(InteractionVerb, ItemKind)> {
        let from = self.agent_position(id);
        if !self.meal_supplied(id, from, site, at, task) {
            return None;
        }
        let input = task.ingredient();
        let verb = if let MealTask::Collect(item) = task {
            let home = self.accessible_pantry(id, from, site, at)?;
            if self.economy.spoilage.consume_from_site(home, item, 1) != 1 {
                return None;
            }
            InteractionVerb::Pickup
        } else {
            if self.remove_agent_bag_item(id, input, 1) != 1 {
                return None;
            }
            if let MealTask::Eat(_) = task {
                let meal = atomic_spec(AtomicKind::EatMeal);
                for _ in 0..meal.duration_ticks {
                    needs.apply(meal.need_deltas_per_tick);
                }
                if let Some(w) = self.agents.get_warm_mut(id) {
                    w.meals = w.meals.saturating_add(1);
                }
                self.economy.waste.deposit_waste(at, site, 1);
                InteractionVerb::ConsumeEat
            } else {
                InteractionVerb::Cook
            }
        };
        if let Some(item) = task.output() {
            self.add_agent_bag_item(id, item, 1);
        }
        Some((verb, input))
    }
}
