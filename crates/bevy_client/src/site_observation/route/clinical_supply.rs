//! Wait for custody of a real supply and exact quantities at its two fitted fixtures.
use super::{Position, Sandbox, Value, json};
use sandbox_world::stock::ItemKind;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Carrying,
    Delivered,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct SupplyWatch {
    source: Position,
    counter: Position,
    item: ItemKind,
    phase: Phase,
    deliveries: u32,
    source_units: u16,
    counter_units: u16,
}

impl SupplyWatch {
    pub(super) fn valid_at(self, at: Position) -> bool {
        self.source != self.counter
            && self.source.level == at.level
            && self.counter.level == at.level
            && self.source.point.in_bounds()
            && self.counter.point.in_bounds()
            && matches!(self.item, ItemKind::Bandage | ItemKind::Antiseptic)
    }

    pub(super) fn sample(self, world: &Sandbox) -> Option<(bool, Value)> {
        let aide = world
            .inhabitants()
            .into_iter()
            .find(|r| r.clinical_counter == Some(self.counter))?;
        let bins = world.stock_on_floor(self.counter.level);
        let count = |position| {
            let bin = bins.iter().find(|b| b.at == position)?;
            Some(
                bin.stacks
                    .iter()
                    .find(|stack| stack.item == self.item)
                    .map_or(0, |s| s.quantity),
            )
        };
        let source = count(self.source)?;
        let counter = count(self.counter)?;
        let custody = match self.phase {
            Phase::Carrying => {
                aide.carrying == Some(self.item) && aide.clinical_source == Some(self.source)
            }
            Phase::Delivered => aide.carrying.is_none() && aide.clinical_source.is_none(),
        };
        let matched = custody
            && aide.deliveries == self.deliveries
            && source == self.source_units
            && counter == self.counter_units;
        let record = json!({"id":aide.id,"at":aide.at,"facing":aide.facing,"activity":aide.activity,
            "carrying":aide.carrying,"carried_from":aide.clinical_source,"deliveries":aide.deliveries,
            "source":self.source,"counter":self.counter,"item":self.item,"source_units":source,"counter_units":counter});
        Some((matched, record))
    }
}
