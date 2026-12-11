use super::*;

/// The shell renders the current observation and the room knowledge saved by the simulation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct HallSight {
    visible: u32,
    seen: u32,
}
impl HallSight {
    pub(crate) fn at(w: &Sandbox, entrance: Point) -> Self {
        let (visible, seen) = w.hall_room_sight(entrance, w.player_level());
        Self { visible, seen }
    }
    pub(crate) fn state(self, s: HotelSpace) -> (bool, bool) {
        let bit = match s {
            HotelSpace::Guest { index } => 2 * u32::from(index),
            HotelSpace::Bath { index } => 2 * u32::from(index) + 1,
            _ => return (true, true),
        };
        let mask = 1u32.checked_shl(bit).unwrap_or(0);
        (self.visible & mask != 0, self.seen & mask != 0)
    }
}
