//! Observe a real print request, timed press and pickup through the normal game input.
use super::{Position, player};
use crate::Expedition;
use sandbox_world::{
    Sandbox, WorldSource,
    library_print::{LibraryPrintAction, LibraryPrintStatus},
};
use serde::Deserialize;
use serde_json::{Value, json};
use worldgen::{Point, regional::PrintFixtureKind};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    RequestQueued,
    PressStarted,
    GuideDeposited,
}

impl Action {
    fn fixture(self) -> PrintFixtureKind {
        match self {
            Self::RequestQueued => PrintFixtureKind::Intake,
            Self::PressStarted => PrintFixtureKind::Press,
            Self::GuideDeposited => PrintFixtureKind::Output,
        }
    }

    fn expected(self) -> LibraryPrintAction {
        match self {
            Self::RequestQueued => LibraryPrintAction::RequestQueued,
            Self::PressStarted => LibraryPrintAction::PressStarted,
            Self::GuideDeposited => LibraryPrintAction::GuideDeposited,
        }
    }

    fn waiting(self, status: LibraryPrintStatus) -> bool {
        matches!(self, Self::GuideDeposited)
            && status.press.is_some_and(|press| press.ready_in_ticks > 0)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    fixture: Position,
    action: Action,
}

impl Watch {
    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        let WorldSource::Region(region) = world.worldgen() else {
            return false;
        };
        at.level == 0
            && self.fixture.level == 0
            && region
                .library_print_room(self.site)
                .and_then(|room| room.fixture(self.action.fixture()))
                .is_some_and(|fixture| {
                    fixture.at == self.fixture.point && fixture.approach == at.point
                })
    }

    pub(super) fn observe(
        self,
        expedition: &mut Expedition,
        seconds: f32,
    ) -> Result<Option<Value>, String> {
        if seconds > 24. {
            return Err(format!("print room checkpoint timed out for {self:?}"));
        }
        let world = &expedition.world;
        if !self.valid_at(world, player(world)) {
            return Err("player left the signed print-room contact".into());
        }
        let before = world
            .library_print_status(self.site)
            .ok_or("missing print room status")?;
        if expedition.step_cooldown > 0. || self.action.waiting(before) {
            return Ok(None);
        }
        let expect = self.action.expected();
        if crate::library_print::interact(expedition) != Some(expect) {
            return Err(format!("print-room input did not produce {expect:?}"));
        }
        let world = &expedition.world;
        let status = world
            .library_print_status(self.site)
            .ok_or("missing updated print room")?;
        if status.supplies + u16::from(matches!(self.action, Action::PressStarted))
            != before.supplies
            || status.output
                != before.output + u16::from(matches!(self.action, Action::GuideDeposited))
        {
            return Err("print supplies or output changed outside their signed action".into());
        }
        let contents = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&contents)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != contents
            || restored.library_print_status(self.site) != Some(status)
        {
            return Err("library print custody changed on exact save restore".into());
        }
        Ok(Some(json!({
            "site": self.site,
            "fixture": self.fixture,
            "action": expect,
            "before": before,
            "status": status,
            "tick": world.inhabitant_tick(),
            "round_trip_exact": true,
        })))
    }
}
