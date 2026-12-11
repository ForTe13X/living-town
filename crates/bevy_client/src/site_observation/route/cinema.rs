//! Observe the active cinema's actual reel and saved screening clock.
use super::{Value, json};
use sandbox_world::{Sandbox, stock::ItemKind};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    screen: Point,
    film_loaded: bool,
    playing: bool,
}

impl Watch {
    pub(super) fn valid(self) -> bool {
        self.screen.in_bounds() && (!self.playing || self.film_loaded)
    }

    pub(super) fn sample(self, world: &Sandbox) -> Option<(bool, Value)> {
        let show = world.cinema_show(self.screen)?;
        let bin = world
            .stock_on_floor(show.projector.level)
            .into_iter()
            .find(|bin| bin.at == show.projector)?;
        let film_loaded = bin.stacks.iter().any(|item| item.item == ItemKind::FilmCan);
        Some((
            film_loaded == self.film_loaded && show.playing == self.playing,
            json!({"screen": self.screen, "projector": show.projector, "film_loaded": film_loaded,
                "playing": show.playing, "elapsed_ticks": show.elapsed_ticks, "program": show.program}),
        ))
    }
}
