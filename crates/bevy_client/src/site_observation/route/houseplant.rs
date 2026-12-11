use super::{Expedition, Position, Value, json};
use crate::houseplants::Action;
use sandbox_world::houseplants::PlantId;
use serde::Deserialize;
use worldgen::furnishing::houseplants::PlantMount;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    origin: PlantId,
    at: Position,
    action: Option<Action>,
    held: bool,
}

impl Watch {
    pub(super) fn valid_at(self, stand: Position) -> bool {
        self.origin.building.in_bounds()
            && self.origin.at.point.in_bounds()
            && self.at.point.in_bounds()
            && (self.action.is_none()
                || (self.at.level == stand.level
                    && stand.point.x.abs_diff(self.at.point.x) <= 1
                    && stand.point.y.abs_diff(self.at.point.y) <= 1))
    }

    pub(super) fn sample(self, exp: &mut Expedition, sent: &mut bool) -> Option<(bool, Value)> {
        if !*sent && let Some(action) = self.action {
            let correct = match action {
                Action::Place => exp
                    .world
                    .carried_plant()
                    .is_some_and(|p| p.origin == self.origin),
                Action::Lift => exp
                    .world
                    .houseplants_on_floor(self.at.level)
                    .iter()
                    .any(|p| p.origin == self.origin && p.plant.anchor == self.at.point),
            };
            if correct {
                *sent = action.apply(exp, self.at);
            }
        }
        let held = exp.world.carried_plant();
        let floor = exp.world.houseplants_on_floor(self.at.level);
        let placed = floor.iter().find(|p| p.origin == self.origin);
        let state = if self.held { held.as_ref() } else { placed };
        let matched = state.is_some_and(|p| p.origin == self.origin)
            && if self.held {
                placed.is_none()
            } else {
                held.is_none() && placed.is_some_and(|p| p.plant.anchor == self.at.point)
            }
            && (self.action.is_none() || *sent);
        let details=state.map(|s|{
            let p=s.plant;
            json!({"origin":s.origin,"building":p.building,"level":p.level,"anchor":p.anchor,
                "species":p.species,"inventory_weight":s.inventory_weight(),"mount":match p.mount {PlantMount::Floor=>"floor",PlantMount::Surface(_)=>"surface"},
                "window_facing":p.window_facing})
        });
        Some((
            matched,
            json!({"at":self.at,"held":held.map(|p|p.origin),"specimen":details,
            "visible_on_floor":placed.is_some(),"input":*sent}),
        ))
    }
}
