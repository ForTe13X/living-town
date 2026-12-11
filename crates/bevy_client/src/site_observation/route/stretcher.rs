use super::*;

#[derive(Deserialize)]
pub(super) struct Watch {
    pub(super) site: Point,
    pub(super) expected_step: u16,
    pub(super) inputs: Vec<Input>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Input {
    Grip,
    Release,
    Advance,
    Retreat,
    Open { at: Point },
    Walk { at: Point },
}

impl Watch {
    pub(super) fn valid(&self) -> bool {
        self.site.in_bounds()
            && (1..=512).contains(&self.inputs.len())
            && self.inputs.iter().all(|input| match *input {
                Input::Open { at } | Input::Walk { at } => at.in_bounds(),
                _ => true,
            })
    }
}

impl Input {
    pub(super) fn play(self, expedition: &mut Expedition, site: Point) -> bool {
        match self {
            Self::Grip => crate::stretcher::grip(expedition, site),
            Self::Release => crate::stretcher::release(expedition),
            Self::Advance | Self::Retreat => {
                matches!(
                    crate::stretcher::drive(expedition, matches!(self, Self::Advance)),
                    sandbox_world::StretcherMove::Moved(_)
                )
            }
            Self::Open { at } => interact(expedition, at) == ActionResult::DoorOpened,
            Self::Walk { at } => {
                let from = expedition.world.player();
                if manhattan(from, at) != 1 || !expedition.world.can_step_between(from, at) {
                    return false;
                }
                expedition.path.push_back(at);
                true
            }
        }
    }
}
