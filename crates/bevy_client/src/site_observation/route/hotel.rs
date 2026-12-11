//! Read the issued room key and verify entry through its actual signed door.
use super::{Point, Position, Value, json};
use crate::{Expedition, hotel_reception};
use sandbox_world::{
    ActionResult,
    hotel_reception::{CheckIn, HotelStay},
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Assign,
    Held,
    Entered,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    hotel: Point,
    suite: Position,
    action: Action,
}

impl Watch {
    pub(super) fn valid_at(self, at: Position) -> bool {
        self.hotel.in_bounds()
            && self.suite.point.in_bounds()
            && self.suite.level > 0
            && match self.action {
                Action::Assign => at.level == 0,
                Action::Held => true,
                Action::Entered => at == self.suite,
            }
    }

    pub(super) fn sample(
        self,
        exp: &mut Expedition,
        from: Option<Position>,
        opened_with_key: bool,
    ) -> Result<(bool, Value), String> {
        let expected = HotelStay {
            hotel: self.hotel,
            suite: self.suite,
        };
        let held = exp.world.hotel_stay(self.hotel);
        match self.action {
            Action::Assign => {
                if held.is_some() {
                    return Err("the assignment stop starts with an existing room key".into());
                }
                if exp.world.active_building_plan().map(|p| p.id) != Some(self.hotel) {
                    return Err(format!("expected reception at {:?}", self.hotel));
                }
                match hotel_reception::interact(exp) {
                    Some(ActionResult::HotelCheckIn(CheckIn::ClerkAway)) => Ok((
                        false,
                        json!({"action":"assign","result":"clerk_away","hotel":self.hotel}),
                    )),
                    Some(ActionResult::HotelCheckIn(CheckIn::Assigned(stay))) => {
                        if stay != expected || exp.world.hotel_stay(self.hotel) != Some(expected) {
                            return Err(format!("assigned {stay:?}, expected {expected:?}"));
                        }
                        if !exp.world.door_locked_at(self.suite) {
                            return Err("the suite latch was already unlocked at assignment".into());
                        }
                        Ok((
                            true,
                            json!({"action":"assign","result":"assigned","stay":stay,"door_locked":true}),
                        ))
                    }
                    actual => Err(format!(
                        "expected a check-in at the visitor square, got {actual:?}"
                    )),
                }
            }
            Action::Held | Action::Entered if held != Some(expected) => {
                Err(format!("held {held:?}, expected {expected:?}"))
            }
            Action::Held => Ok((
                true,
                json!({"action":"held","stay":expected,"door_locked":exp.world.door_locked_at(self.suite)}),
            )),
            Action::Entered => {
                let hall = from.filter(|from| {
                    from.level == self.suite.level
                        && exp.world.hotel_key_opens(self.suite, from.point)
                });
                if !exp.world.door_open_at(self.suite) || hall.is_none() {
                    return Err(
                        "the player did not cross the open suite door from the signed hall side"
                            .into(),
                    );
                }
                Ok((
                    true,
                    json!({"action":"entered","stay":expected,"from":hall,"door_open":true,"opened_with_key":opened_with_key}),
                ))
            }
        }
    }
}
