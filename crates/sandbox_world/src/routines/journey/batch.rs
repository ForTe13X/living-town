//! Use the same minute on a landing as in a corridor. Plan a short
//! prefix only. A refused edge cuts off the entire remaining prefix.
use super::*;
use crate::tiers::RouteMinute;

pub(super) fn waypoint(leg: FloorLeg) -> Point {
    match leg {
        FloorLeg::Walk(p) | FloorLeg::Stairs { landing: p, .. } => p,
    }
}

impl Sandbox {
    pub(super) fn continue_journey(
        &mut self,
        id: AgentId,
        trip: Trip,
        path: &Journey,
        first: StoreyPosition,
        arrived: &impl Fn(&Self, StoreyPosition) -> bool,
    ) {
        let minutes = trip.ticks.min(15) as u8;
        let budget = minutes.saturating_sub(1) as usize;
        if budget == 0 {
            return;
        }
        if arrived(self, first) {
            self.tiers.follow_route(id, SmallVec::new(), minutes);
            return;
        }
        let mut planned = SmallVec::new();
        // Reuse the cached leg up to its last edge. A new landing
        // needs a new path, even for vertically aligned flights.
        let mut current =
            (first.level == path.origin.level).then(|| (path.leg, &path.steps[path.cursor + 1..]));
        let mut at = first;
        'travel: loop {
            let next_floor;
            let (leg, steps) = if let Some((leg, steps)) = current.take() {
                (leg, steps)
            } else {
                // Back at grade the next decision may require a vehicle
                // or a street route. Do not anticipate that transfer.
                if at.level == 0 {
                    break;
                }
                let Some(leg) = self.floor_leg(at, trip.goal) else {
                    break;
                };
                let target = waypoint(leg);
                next_floor = if at.point == target {
                    SmallVec::new()
                } else {
                    self.route_on_floor(id, at, target, &[])
                };
                (leg, next_floor.as_slice())
            };
            for &point in steps {
                at.point = point;
                planned.push(RouteMinute {
                    to: at,
                    toward: waypoint(leg),
                });
                if planned.len() >= budget || arrived(self, at) {
                    break 'travel;
                }
            }
            let FloorLeg::Stairs { landing, ascending } = leg else {
                break;
            };
            if at.point != landing || !self.actor_activity_of(id).can_interact_with_world() {
                break;
            }
            let Some(landing) = self.stair_destination_at(at, ascending) else {
                break;
            };
            planned.push(RouteMinute {
                to: landing,
                toward: landing.point,
            });
            at = landing;
            if planned.len() >= budget || arrived(self, at) {
                break;
            }
        }
        self.tiers.follow_route(id, planned, minutes);
    }
}
