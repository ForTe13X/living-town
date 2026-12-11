use super::{Position, player};
use crate::Expedition;
use sandbox_world::{
    Sandbox, WorldSource,
    laundry::{LaundryAction, LaundryStatus},
    stock::ItemKind,
};
use serde::Deserialize;
use serde_json::{Value, json};
use worldgen::{
    Point,
    hall_hotel::{LaundryFixtureKind, LaundryPlan},
};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    SoiledCollected,
    WashStarted,
    WetCollected,
    DryStarted,
    DryCollected,
    Folded,
}

impl Action {
    fn fixture(self) -> LaundryFixtureKind {
        use LaundryFixtureKind::*;
        match self {
            Self::SoiledCollected => SoiledCart,
            Self::WashStarted | Self::WetCollected => Washer,
            Self::DryStarted | Self::DryCollected => Dryer,
            Self::Folded => FoldTable,
        }
    }

    fn expected(self) -> LaundryAction {
        match self {
            Self::SoiledCollected => LaundryAction::SoiledCollected,
            Self::WashStarted => LaundryAction::WashStarted,
            Self::WetCollected => LaundryAction::WetCollected,
            Self::DryStarted => LaundryAction::DryStarted,
            Self::DryCollected => LaundryAction::DryCollected,
            Self::Folded => LaundryAction::Folded,
        }
    }

    fn waiting(self, status: LaundryStatus) -> bool {
        match self {
            Self::WetCollected => status.washer.is_some_and(|load| load.ready_in_ticks > 0),
            Self::DryCollected => status.dryer.is_some_and(|load| load.ready_in_ticks > 0),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    fixture: Position,
    action: Action,
}

fn clean_stock(world: &Sandbox, at: Position) -> Option<u16> {
    let bin = world
        .stock_on_floor(at.level)
        .into_iter()
        .find(|bin| bin.at == at)?;
    Some(
        bin.stacks
            .into_iter()
            .find(|stack| stack.item == ItemKind::Cloth)
            .map_or(0, |stack| stack.quantity),
    )
}

impl Watch {
    fn plan(self, world: &Sandbox) -> Option<&LaundryPlan> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        region
            .hall_hotel_building_on(self.site, 0)?
            .laundry()
            .filter(|plan| plan.site == self.site)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        self.plan(world)
            .and_then(|plan| plan.fixture(self.action.fixture()))
            .is_some_and(|fixture| fixture.at == self.fixture && fixture.approach == at)
    }

    pub(super) fn observe(
        self,
        expedition: &mut Expedition,
        seconds: f32,
    ) -> Result<Option<Value>, String> {
        if seconds > 24.0 {
            return Err(format!("laundry checkpoint timed out for {self:?}"));
        }
        let world = &expedition.world;
        if !self.valid_at(world, player(world)) {
            return Err("player left the signed laundry contact".into());
        }
        let before = world
            .laundry_status(self.site)
            .ok_or("missing linen custody")?;
        if expedition.step_cooldown > 0.0 || self.action.waiting(before) {
            return Ok(None);
        }
        let output = self
            .plan(world)
            .and_then(|plan| plan.fixture(LaundryFixtureKind::FoldTable))
            .ok_or("missing folding station")?
            .at;
        let before_stock = clean_stock(world, output).ok_or("folding stock container is absent")?;
        let expect = self.action.expected();
        let actual = crate::laundry::interact(expedition);
        if actual != Some(expect) {
            return Err(format!("laundry input {actual:?} did not match {expect:?}"));
        }
        let world = &expedition.world;
        let status = world
            .laundry_status(self.site)
            .ok_or("linen custody disappeared")?;
        let after_stock =
            clean_stock(world, output).ok_or("folding stock container disappeared")?;
        if after_stock != before_stock + u16::from(matches!(self.action, Action::Folded)) {
            return Err(format!(
                "folding stock changed from {before_stock} to {after_stock}"
            ));
        }
        let snapshot = world.to_json().map_err(|err| err.to_string())?;
        let restored = world
            .restore_json(&snapshot)
            .map_err(|err| err.to_string())?;
        if restored.to_json().map_err(|err| err.to_string())? != snapshot
            || restored.laundry_status(self.site) != Some(status)
            || restored.carried_laundry_load() != world.carried_laundry_load()
            || clean_stock(&restored, output) != Some(after_stock)
        {
            return Err("laundry checkpoint changed on exact save restore".into());
        }
        Ok(Some(json!({
            "site": self.site,
            "fixture": self.fixture,
            "action": expect,
            "before": before,
            "status": status,
            "tick": world.inhabitant_tick(),
            "clean_stock_before": before_stock,
            "clean_stock_after": after_stock,
            "round_trip_exact": true,
        })))
    }
}
