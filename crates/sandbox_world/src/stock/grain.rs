//! Finite farm custody and shared world-clock transfers through a grain elevator.
use super::*;
use crate::WorldSource;
use worldgen::regional::GrainElevator;

const TRUCK_CAPACITY: u16 = 4;
const LOCAL_METRES_PER_TICK: u64 = 2;
const RELOAD_INTERVAL: u64 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrainShipment {
    pub quantity: u16,
    pub departed: u64,
    /// The first tick at the signed elevator route.
    pub onsite: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GrainElevatorStock {
    pub site: Point,
    pub field_remaining: u16,
    pub shipment: Option<GrainShipment>,
    pub intake: u16,
    pub loadout: u16,
    pub truck: Option<Point>,
    /// Empty truck custody after unloading until it exits the signed drive.
    pub returning: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GrainLedger {
    pub site: Point,
    field_remaining: u16,
    shipment: Option<GrainShipment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unloaded: Option<u64>,
    intake: u16,
    /// Cumulative units released to the signed stock fixture. Its sparse stock
    /// edits own the difference between staged and currently present units.
    pub staged: u16,
}

impl GrainShipment {
    fn new(site: &GrainElevator, quantity: u16, departed: u64) -> Self {
        let road = site
            .truck_route
            .first()
            .copied()
            .unwrap_or(site.intake.stand);
        let onsite = departed.saturating_add(super::freight::transit(site.farm.access, road));
        let metres = intake_on_route(site) as u64;
        let due = onsite.saturating_add(2 + metres.div_ceil(LOCAL_METRES_PER_TICK));
        Self {
            quantity,
            departed,
            onsite,
            due,
        }
    }

    fn position(self, site: &GrainElevator, clock: u64) -> Option<Point> {
        let travelled = clock
            .checked_sub(self.onsite)?
            .saturating_mul(LOCAL_METRES_PER_TICK);
        let index = usize::try_from(travelled)
            .unwrap_or(usize::MAX)
            .min(intake_on_route(site));
        site.truck_route.get(index).copied()
    }
}

fn drive_out(site: &GrainElevator, unload: u64) -> u64 {
    let remaining = site
        .truck_route
        .len()
        .saturating_sub(intake_on_route(site) + 1) as u64;
    unload.saturating_add(1 + remaining.div_ceil(LOCAL_METRES_PER_TICK))
}

fn intake_on_route(site: &GrainElevator) -> usize {
    site.truck_route
        .iter()
        .enumerate()
        .min_by_key(|(_, point)| {
            point.x.abs_diff(site.intake.point.x) + point.y.abs_diff(site.intake.point.y)
        })
        .map_or(0, |(index, _)| index)
}

impl GrainLedger {
    pub(super) fn new(site: &GrainElevator) -> Self {
        Self {
            site: site.id,
            field_remaining: site.field_capacity,
            shipment: None,
            unloaded: None,
            intake: 0,
            staged: 0,
        }
    }

    pub(super) fn valid(self, site: &GrainElevator, clock: u64) -> bool {
        let carried = self.shipment.map_or(0, |load| load.quantity);
        let total = [self.field_remaining, carried, self.intake, self.staged]
            .into_iter()
            .map(u32::from)
            .sum::<u32>();
        clock > 0
            && total == u32::from(site.field_capacity)
            && self != Self::new(site)
            && self.intake <= site.intake.capacity
            && self.unloaded.is_none_or(|unloaded| {
                self.shipment.is_none()
                    && unloaded > 0
                    && unloaded <= clock
                    && clock < drive_out(site, unloaded)
            })
            && self.shipment.is_none_or(|load| {
                load.quantity > 0
                    && load.quantity <= TRUCK_CAPACITY
                    && self.intake.saturating_add(load.quantity) <= site.intake.capacity
                    && load.departed > 0
                    && load.departed <= clock
                    && clock < load.due
                    && load == GrainShipment::new(site, load.quantity, load.departed)
            })
    }

    pub(super) fn step_one(&mut self, site: &GrainElevator, delta: i16, tick: u64) -> Option<u64> {
        let mut output = self
            .staged
            .checked_add_signed(delta)
            .expect("validated grain stock");
        if self
            .unloaded
            .is_some_and(|unloaded| drive_out(site, unloaded) <= tick)
        {
            self.unloaded = None;
        }
        if tick.is_multiple_of(RELOAD_INTERVAL) && self.intake > 0 && output < site.loadout.capacity
        {
            self.intake -= 1;
            self.staged += 1;
            output += 1;
        }
        if let Some(load) = self.shipment.filter(|load| load.due <= tick) {
            self.intake += load.quantity;
            self.shipment = None;
            self.unloaded = Some(tick);
        }
        let quantity = self
            .field_remaining
            .min(TRUCK_CAPACITY)
            .min(site.intake.capacity - self.intake);
        if quantity > 0 && self.shipment.is_none() && self.unloaded.is_none() {
            self.field_remaining -= quantity;
            self.shipment = Some(GrainShipment::new(site, quantity, tick));
        }
        self.event_after(site, output, tick)
    }

    fn advance(&mut self, site: &GrainElevator, delta: i16, mut tick: u64, clock: u64) {
        while tick <= clock {
            let Some(next) = self.step_one(site, delta, tick) else {
                break;
            };
            tick = next;
        }
    }

    pub(super) fn event_after(self, site: &GrainElevator, loadout: u16, tick: u64) -> Option<u64> {
        let transfer = (self.intake > 0 && loadout < site.loadout.capacity)
            .then(|| tick.checked_add(RELOAD_INTERVAL - tick % RELOAD_INTERVAL))
            .flatten();
        let arrival = self.shipment.map(|load| load.due);
        let exit = self.unloaded.map(|tick| drive_out(site, tick));
        transfer
            .into_iter()
            .chain(arrival)
            .chain(exit)
            .min()
            .filter(|next| *next > tick)
    }
}

impl Sandbox {
    pub(super) fn grain_elevator_site(&self, id: Point) -> Option<&GrainElevator> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.grain_elevator(id)
    }

    pub fn grain_elevator_stock(&self, id: Point) -> Option<GrainElevatorStock> {
        let site = self.grain_elevator_site(id)?;
        let state = self
            .stock
            .grain
            .get(&id)
            .copied()
            .unwrap_or_else(|| GrainLedger::new(site));
        let delta = self.stock.grain_delta(site);
        Some(GrainElevatorStock {
            site: id,
            field_remaining: state.field_remaining,
            shipment: state.shipment,
            intake: state.intake,
            loadout: state
                .staged
                .checked_add_signed(delta)
                .expect("validated grain stock"),
            truck: state
                .shipment
                .and_then(|load| load.position(site, self.inhabitant_tick()))
                .or_else(|| {
                    let steps = self
                        .inhabitant_tick()
                        .checked_sub(state.unloaded?)?
                        .saturating_mul(LOCAL_METRES_PER_TICK);
                    let index = intake_on_route(site)
                        .saturating_add(usize::try_from(steps).unwrap_or(usize::MAX))
                        .min(site.truck_route.len().saturating_sub(1));
                    site.truck_route.get(index).copied()
                }),
            returning: state.unloaded.is_some(),
        })
    }

    pub(super) fn valid_grain_stock(&self, stock: &Stock, clock: u64) -> bool {
        if !stock.recipe.has_farm_supply() {
            return stock.grain.is_empty();
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return stock.grain.is_empty();
        };
        region.grain_elevators().iter().all(|site| {
            let state = stock.grain.get(&site.id);
            (clock == 0 || state.is_some())
                && state
                    .map_or(0, |s| s.staged)
                    .checked_add_signed(stock.grain_delta(site))
                    .is_some_and(|units| units <= site.loadout.capacity)
        })
    }

    pub(super) fn advance_grain_since(&mut self, first: u64, clock: u64) {
        if !self.stock.recipe.has_farm_supply() {
            return;
        }
        let WorldSource::Region(region) = self.generator.as_ref() else {
            return;
        };
        for site in region.grain_elevators() {
            let before = self
                .stock
                .grain
                .get(&site.id)
                .copied()
                .unwrap_or_else(|| GrainLedger::new(site));
            let mut state = before;
            state.advance(site, self.stock.grain_delta(site), first, clock);
            if state != before {
                if state.staged != before.staged {
                    self.stock.revision = self.stock.revision.wrapping_add(1);
                }
                self.stock.grain.insert(site.id, state);
            }
        }
    }
}

impl Stock {
    pub(super) fn grain_loadout(&self, site: &GrainElevator) -> u16 {
        self.grain
            .get(&site.id)
            .map_or(0, |state| state.staged)
            .checked_add_signed(self.grain_delta(site))
            .expect("validated grain stock")
    }

    pub(super) fn grain_delta(&self, site: &GrainElevator) -> i16 {
        let fixture = StoreyPosition {
            point: site.loadout.point,
            level: 0,
        };
        self.changes
            .get(&(site.id, fixture))
            .and_then(|changes| changes.get(&ItemKind::CornGrain))
            .copied()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SaveError, WORLD_TICK};

    #[test]
    fn signed_corn_freight_stalls_and_resumes_without_creating_units() {
        let region = worldgen::regional::RegionalWorld::with_version(
            42,
            worldgen::regional::GRAIN_ELEVATOR_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let stand = region
            .grain_elevators()
            .iter()
            .find(|site| site.field_capacity > site.intake.capacity + site.loadout.capacity)
            .map(|site| site.loadout.stand)
            .expect("a signed farm with more grain than elevator storage");
        let mut world = Sandbox::from_region_at(region, stand).unwrap();
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("regional test")
        };
        let site = region.grain_elevator_at(world.player()).unwrap().0.clone();
        let elevator = |world: &Sandbox| world.grain_elevator_stock(site.id).unwrap();
        let units_held = |world: &Sandbox| {
            world
                .inventory()
                .iter()
                .filter(|stack| stack.item == ItemKind::CornGrain)
                .map(|stack| stack.quantity)
                .sum::<u16>()
        };
        let conserve = |world: &Sandbox| {
            let state = elevator(world);
            assert_eq!(
                state.field_remaining
                    + state.shipment.map_or(0, |s| s.quantity)
                    + state.intake
                    + state.loadout
                    + units_held(world),
                site.field_capacity
            );
        };
        assert_eq!(elevator(&world).field_remaining, site.field_capacity);
        assert_eq!(world.nearby_stock().unwrap().at.point, site.loadout.point);
        assert!(world.nearby_stock().unwrap().stacks.is_empty());
        assert!(!world.to_json().unwrap().contains("\"grain\""));
        world.advance_time(WORLD_TICK);
        let shipment = elevator(&world).shipment.unwrap();
        assert_eq!(shipment.departed, 1);
        assert_eq!(
            elevator(&world).field_remaining + shipment.quantity,
            site.field_capacity
        );
        assert_eq!(elevator(&world).intake, 0);
        conserve(&world);

        let truck_save = world.to_json().unwrap();
        let mut resumed = world.restore_json(&truck_save).unwrap();
        assert_eq!(resumed.to_json().unwrap(), truck_save);
        let steps = u32::try_from(shipment.onsite - 1).unwrap();
        world.advance_time(WORLD_TICK * steps);
        for _ in 0..steps {
            resumed.advance_time(WORLD_TICK);
        }
        assert_eq!(elevator(&world).truck, site.truck_route.first().copied());
        assert_eq!(elevator(&world), elevator(&resumed));
        assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());

        world.advance_time(WORLD_TICK * u32::try_from(shipment.due - shipment.onsite).unwrap());
        assert_eq!(elevator(&world).intake, shipment.quantity);
        assert_eq!(elevator(&world).loadout, 0);
        assert_eq!(elevator(&world).shipment, None);
        assert!(elevator(&world).returning);
        let exit = drive_out(&site, shipment.due);
        let return_save = world.to_json().unwrap();
        let return_resumed = world.restore_json(&return_save).unwrap();
        assert_eq!(return_resumed.to_json().unwrap(), return_save);
        assert_eq!(elevator(&world), elevator(&return_resumed));
        world.advance_time(WORLD_TICK * u32::try_from(exit - shipment.due - 1).unwrap());
        assert_eq!(elevator(&world).truck, site.truck_route.last().copied());
        assert!(elevator(&world).returning);
        world.advance_time(WORLD_TICK);
        assert!(!elevator(&world).returning);
        assert_eq!(elevator(&world).shipment.unwrap().departed, exit);
        conserve(&world);
        let slow_trip = drive_out(&site, GrainShipment::new(&site, 1, 0).due) + RELOAD_INTERVAL;
        let stall_ticks = u32::try_from(u64::from(site.field_capacity) * slow_trip).unwrap();
        world.advance_time(WORLD_TICK * stall_ticks);
        let stalled = elevator(&world);
        assert_eq!(stalled.intake, site.intake.capacity);
        assert_eq!(stalled.loadout, site.loadout.capacity);
        assert!(stalled.field_remaining > 0);
        assert!(stalled.shipment.is_none());
        world.advance_time(WORLD_TICK * 1000);
        assert_eq!(elevator(&world), stalled);
        conserve(&world);

        let position = world.nearby_stock().unwrap().at;
        assert!(!world.take_item(position, ItemKind::Wrench));
        assert!(world.take_item(position, ItemKind::CornGrain));
        assert_eq!(units_held(&world), 1);
        assert_eq!(elevator(&world).loadout + 1, stalled.loadout);
        conserve(&world);
        let held = world.to_json().unwrap();
        let mut held_restored = world.restore_json(&held).unwrap();
        assert_eq!(held_restored.to_json().unwrap(), held);
        assert!(held_restored.put_item(position, ItemKind::CornGrain));
        assert_eq!(units_held(&held_restored), 0);
        assert_eq!(elevator(&held_restored), stalled);
        conserve(&held_restored);
        world.advance_time(WORLD_TICK * 4);
        assert_eq!(elevator(&world).loadout, stalled.loadout);
        assert!(elevator(&world).shipment.is_some());
        assert!(!world.put_item(position, ItemKind::CornGrain));
        conserve(&world);
        let watched = world.to_json().unwrap();
        assert_eq!(
            world.restore_json(&watched).unwrap().to_json().unwrap(),
            watched
        );

        let mut forged: serde_json::Value = serde_json::from_str(&watched).unwrap();
        let ledger = forged["stock"]["grain"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|ledger| {
                serde_json::from_value::<Point>(ledger["site"].clone()).unwrap() == site.id
            })
            .unwrap();
        ledger["field_remaining"] = serde_json::json!(site.field_capacity);
        assert!(matches!(
            world.restore_json(&forged.to_string()),
            Err(SaveError::InvalidStock)
        ));
    }
}
