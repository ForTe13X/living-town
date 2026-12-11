//! Exercise a signed interior door with ordinary adjacent interaction.
use super::{
    ActionResult, Expedition, FloorEdgeKind, Point, Position, Value, interact, json, manhattan,
};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    across: Point,
    #[serde(default)]
    toggle: bool,
    open: bool,
}

impl Watch {
    pub(super) fn valid_at(self, at: Position) -> bool {
        self.across.in_bounds() && manhattan(at.point, self.across) == 1
    }

    pub(super) fn sample(
        self,
        expedition: &mut Expedition,
        here: Position,
        elapsed: f32,
        acted: &mut bool,
    ) -> Result<Option<Value>, &'static str> {
        let Some(FloorEdgeKind::Door { anchor }) = expedition
            .world
            .active_interior()
            .and_then(|storeys| storeys.floor(here.level))
            .and_then(|floor| floor.edge_between(here.point, self.across))
            .map(|edge| edge.kind)
        else {
            return Err("no signed door between the two squares");
        };
        if self.toggle && !*acted {
            let wanted = if self.open {
                ActionResult::DoorOpened
            } else {
                ActionResult::DoorClosed
            };
            if expedition
                .world
                .edge_door_open(here.point, self.across, here.level)
                == self.open
                || interact(expedition, self.across) != wanted
            {
                return Err("adjacent interaction did not perform the expected toggle");
            }
            *acted = true;
        }
        let open = expedition
            .world
            .edge_door_open(here.point, self.across, here.level);
        let can_cross = expedition.world.can_step_between(here.point, self.across);
        if open != self.open || (!open && can_cross) {
            return Err("door state and passage do not match the planned checkpoint");
        }
        if elapsed < 0.38 {
            return Ok(None);
        }
        Ok(Some(json!({
            "at": here, "across": self.across, "anchor": anchor, "open": open,
            "toggle_accepted": *acted, "can_cross": can_cross,
        })))
    }
}
