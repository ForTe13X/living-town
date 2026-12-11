//! Observe station progress, named workers, and real workshop stock in the native client.
use super::{Expedition, Position, Value, json};
use sandbox_world::{
    WorldSource,
    pottery::{PotteryOperator, PotteryStage as Stage},
    stock::ItemKind,
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Station {
    #[default]
    Wheel,
    Kiln,
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operator {
    None,
    Player,
    Resident,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Input {
    Start,
    Collect,
    Cancel,
    TakeMug,
    ReturnMug,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    #[serde(default)]
    station: Station,
    #[serde(default)]
    wheel: usize,
    stage: Option<Stage>,
    operator: Option<Operator>,
    remaining: Option<u16>,
    formed: Option<u32>,
    fired: Option<u32>,
    carrying: Option<ItemKind>,
    display_units: Option<u16>,
    rack_units: Option<u16>,
    inventory_mugs: Option<u16>,
    inventory_unfired: Option<u16>,
    action: Option<Input>,
    #[serde(default)]
    input_delay_ms: u16,
}

impl Watch {
    pub(super) fn valid(self) -> bool {
        self.wheel < 16
            && (matches!(self.station, Station::Wheel) || self.wheel == 0)
            && (self.action.is_some() || self.input_delay_ms == 0)
            && (self.stage.is_some()
                || self.formed.is_some()
                || self.fired.is_some()
                || self.carrying.is_some()
                || self.display_units.is_some()
                || self.rack_units.is_some()
                || self.inventory_mugs.is_some()
                || self.inventory_unfired.is_some()
                || self.action.is_some())
    }
    pub(super) fn input_due(self, elapsed: f32) -> bool {
        elapsed * 1000. >= f32::from(self.input_delay_ms)
    }
    pub(super) fn sample(self, exp: &mut Expedition, sent: &mut bool) -> Option<(bool, Value)> {
        let s = exp.world.pottery_workshop()?;
        let picked = match self.station {
            Station::Wheel => *s.wheels.get(self.wheel)?,
            Station::Kiln => s.kiln?,
        };
        let WorldSource::Region(region) = exp.world.worldgen() else {
            return None;
        };
        let shop = region.pottery_shop(s.building);
        let has_shop = shop.is_some();
        let display = shop.map(|shop| Position {
            point: shop.display.point,
            level: 0,
        });
        let rack = shop.map(|shop| Position {
            point: shop.rack.point,
            level: shop.level,
        });
        let mut input = false;
        if !*sent && let Some(action) = self.action {
            input = match action {
                Input::Cancel => {
                    exp.world.pottery_station_in_reach() == Some(picked.at)
                        && super::super::super::pottery::cancel(exp)
                }
                Input::TakeMug => {
                    display.is_some_and(|at| exp.world.take_item(at, ItemKind::StonewareMug))
                }
                Input::ReturnMug => {
                    display.is_some_and(|at| exp.world.put_item(at, ItemKind::StonewareMug))
                }
                Input::Start | Input::Collect => {
                    let ready = match action {
                        Input::Start => picked.stage == Stage::Idle,
                        Input::Collect => {
                            matches!(picked.stage, Stage::WheelReady | Stage::KilnReady)
                                && picked.operator == Some(PotteryOperator::Player)
                        }
                        _ => false,
                    };
                    ready
                        && exp.world.pottery_station_in_reach() == Some(picked.at)
                        && super::super::super::pottery::interact(exp) == Some(true)
                }
            };
            *sent = input;
        }
        let world = &exp.world;
        let m = world.pottery_machine(picked.at)?;
        let after = world.pottery_workshop()?;
        let owner = match m.operator {
            Some(PotteryOperator::Player) => Operator::Player,
            Some(PotteryOperator::Resident(_)) => Operator::Resident,
            None => Operator::None,
        };
        let units = |rows: &[sandbox_world::stock::ItemStack], item| {
            rows.iter()
                .find(|s| s.item == item)
                .map_or(0, |s| s.quantity)
        };
        let stock = |at: Position, item| {
            world
                .stock_on_floor(at.level)
                .iter()
                .find(|b| b.at == at)
                .map(|b| units(&b.stacks, item))
        };
        let display_units = display.and_then(|at| stock(at, ItemKind::StonewareMug));
        let rack_units = rack.and_then(|at| stock(at, ItemKind::UnfiredMug));
        if has_shop && (display_units.is_none() || rack_units.is_none()) {
            return None;
        }
        let bag = world.inventory();
        let inventory_mugs = units(&bag, ItemKind::StonewareMug);
        let inventory_unfired = units(&bag, ItemKind::UnfiredMug);
        let people = world.inhabitants();
        let worker = people.iter().find(|r| r.occupation == "Potter");
        let matched = (self.action.is_none() || *sent)
            && self.stage.is_none_or(|v| v == m.stage)
            && self.operator.is_none_or(|v| v == owner)
            && self.remaining.is_none_or(|v| v == m.remaining)
            && self.formed.is_none_or(|v| v == after.formed)
            && self.fired.is_none_or(|v| v == after.fired)
            && self
                .carrying
                .is_none_or(|v| worker.is_some_and(|r| r.carrying == Some(v)))
            && self.display_units.is_none_or(|v| Some(v) == display_units)
            && self.rack_units.is_none_or(|v| Some(v) == rack_units)
            && self.inventory_mugs.is_none_or(|v| v == inventory_mugs)
            && self
                .inventory_unfired
                .is_none_or(|v| v == inventory_unfired);
        let mut snapshot = json!({"machine":m,"input":input,"formed":after.formed,"fired":after.fired,"display":display,"display_units":display_units,
            "rack":rack,"rack_units":rack_units,"inventory":bag,"player":super::player(world),"inventory_mugs":inventory_mugs,
            "potter":worker.map(|r|json!({"id":r.id,"name":r.name,"at":r.at,"carrying":r.carrying,"activity":r.activity,"facing":r.facing}))});
        if !has_shop {
            snapshot["inventory_unfired"] = json!(inventory_unfired);
        }
        Some((matched, snapshot))
    }
}
