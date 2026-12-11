use super::{Expedition, Position, Value, json};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    pub wall: Position,
    pub closed: bool,
    #[serde(default)]
    pub toggle: bool,
}

impl Watch {
    pub(super) fn valid_at(self, stand: Position) -> bool {
        self.wall.point.in_bounds() && self.wall.level > 0 && self.wall.level == stand.level
    }

    pub(super) fn sample(self, exp: &mut Expedition, sent: &mut bool) -> Option<(bool, Value)> {
        let rooms = exp
            .world
            .active_interior()?
            .upper_home
            .get(&self.wall.level)?;
        let bay = rooms
            .iter()
            .flat_map(|r| r.frontage.as_deref().unwrap_or_default())
            .find(|b| b.wall == self.wall)
            .copied()?;
        let reachable = exp.world.upper_curtain_in_reach_at(bay.wall.point) == Some(bay);
        if self.toggle && !*sent && reachable {
            *sent = crate::operate_curtain(exp, Some(bay.wall.point)).is_some();
        }
        let closed = exp.world.curtain_closed(bay.wall);
        Some((
            closed == self.closed && (!self.toggle || *sent),
            json!({"wall":bay.wall, "inside":bay.inside,"outward":bay.outward,
                "closed":closed, "reachable":reachable,"input":*sent,"view_through_window":exp.world.can_see_through_upper_window(bay)}),
        ))
    }
}
