//! Observe a keeper's actual saved stock contact without driving the NPC.
use super::{Position, Value, json};
use sandbox_world::{Sandbox, inhabitants::WarehouseEvent, stock::ItemKind};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    resident: u64,
    event: WarehouseEvent,
    carrying: Option<ItemKind>,
}

impl Watch {
    pub(super) fn valid_at(self, player: Position) -> bool {
        let fixture = self.event.contact.fixture;
        let stand = self.event.contact.stand;
        self.resident != 0
            && player.level == 0
            && fixture.level == player.level
            && stand.level == fixture.level
            && fixture.point.in_bounds()
            && stand.point.in_bounds()
            && fixture.point.x.abs_diff(stand.point.x) + fixture.point.y.abs_diff(stand.point.y)
                == 1
    }

    pub(super) fn sample(self, world: &Sandbox) -> Option<(bool, Value)> {
        let resident = world
            .inhabitants()
            .into_iter()
            .find(|r| r.id == self.resident)?;
        let work = resident.warehouse_work?;
        let matched = work.last_event == Some(self.event) && resident.carrying == self.carrying;
        Some((
            matched,
            json!({
                "resident": resident.id, "name": resident.name, "at": resident.at,
                "activity": resident.activity, "carrying": resident.carrying, "work": work,
                "jobs": resident.jobs, "meals": resident.meals,
            }),
        ))
    }
}
