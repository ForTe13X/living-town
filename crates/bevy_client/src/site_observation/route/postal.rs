//! Record parcel custody through the same fixture interaction used in play.

use super::{Expedition, Position, Value, json, player};
use sandbox_world::{
    Sandbox, WorldSource,
    postal::{PostalAction, PostalParcelStage, PostalStatus},
};
use serde::Deserialize;
use worldgen::{Point, regional::PostalFixtureKind};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    IntakeCollected,
    SortDeposited,
    SortCollected,
    Dispatched,
    DispatchCollected,
    CollectionLoaded,
    Lockers,
}

impl Action {
    fn fixture(self) -> Option<PostalFixtureKind> {
        Some(match self {
            Self::IntakeCollected => PostalFixtureKind::Intake,
            Self::SortDeposited | Self::SortCollected => PostalFixtureKind::Sort,
            Self::Dispatched | Self::DispatchCollected => PostalFixtureKind::Dispatch,
            Self::CollectionLoaded => return None,
            Self::Lockers => PostalFixtureKind::Lockers,
        })
    }

    fn result(self) -> PostalAction {
        match self {
            Self::IntakeCollected => PostalAction::IntakeCollected,
            Self::SortDeposited => PostalAction::SortDeposited,
            Self::SortCollected => PostalAction::SortCollected,
            Self::Dispatched => PostalAction::Dispatched,
            Self::DispatchCollected => PostalAction::DispatchCollected,
            Self::CollectionLoaded => PostalAction::CollectionLoaded,
            Self::Lockers => PostalAction::Lockers,
        }
    }

    fn confirms(self, before: PostalStatus, after: PostalStatus) -> bool {
        let total = |status: PostalStatus| {
            u16::from(status.intake)
                + u16::from(status.dispatched)
                + u16::from(status.at_sort.is_some())
                + u16::from(
                    status
                        .carried
                        .is_some_and(|p| p.stage != PostalParcelStage::Outgoing),
                )
        };
        if total(before) != total(after) {
            return false;
        }
        match self {
            Self::IntakeCollected => {
                before.carried.is_none()
                    && after.carried.is_some_and(|parcel| {
                        parcel.stage == PostalParcelStage::Unsorted
                            && parcel.serial == before.dispatched + 1
                    })
            }
            Self::SortDeposited => before.carried.is_some_and(|parcel| {
                after.carried.is_none()
                    && parcel.stage == PostalParcelStage::Unsorted
                    && after
                        .at_sort
                        .is_some_and(|slot| slot.serial == parcel.serial)
            }),
            Self::SortCollected => before.at_sort.is_some_and(|slot| {
                slot.ready_in_ticks == 0
                    && after.at_sort.is_none()
                    && after.carried.is_some_and(|parcel| {
                        parcel.stage == PostalParcelStage::Sorted && parcel.serial == slot.serial
                    })
            }),
            Self::Dispatched => {
                before.carried.is_some_and(|parcel| {
                    parcel.stage == PostalParcelStage::Sorted && parcel.serial == after.dispatched
                }) && after.carried.is_none()
                    && after.dispatched == before.dispatched + 1
            }
            Self::DispatchCollected => {
                before.carried.is_none()
                    && after.carried.is_some_and(|p| {
                        p.stage == PostalParcelStage::Outgoing && p.serial == before.loaded + 1
                    })
                    && before.dispatched == after.dispatched
                    && before.loaded == after.loaded
                    && before.waiting_for_collection() == after.waiting_for_collection() + 1
            }
            Self::CollectionLoaded => {
                before.carried.is_some_and(|p| {
                    p.stage == PostalParcelStage::Outgoing && p.serial == after.loaded
                }) && after.carried.is_none()
                    && before.dispatched == after.dispatched
                    && after.loaded == before.loaded + 1
            }
            Self::Lockers => before == after,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    branch: Point,
    fixture: Point,
    action: Action,
}

impl Watch {
    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        let WorldSource::Region(region) = world.worldgen() else {
            return false;
        };
        at.level == 0
            && region.postal_branch(self.branch).is_some_and(|branch| {
                if let Some(kind) = self.action.fixture() {
                    branch.fixtures.iter().any(|fixture| {
                        fixture.at == self.fixture
                            && fixture.approach == at.point
                            && fixture.kind == kind
                    })
                } else {
                    branch
                        .collection
                        .as_ref()
                        .is_some_and(|fit| fit.cart == self.fixture && fit.approach == at.point)
                }
            })
    }

    pub(super) fn observe(
        self,
        expedition: &mut Expedition,
        seconds: f32,
    ) -> Result<Option<Value>, String> {
        if seconds > 12.0 {
            return Err(format!("postal checkpoint timed out for {self:?}"));
        }
        let world = &expedition.world;
        let here = player(world);
        if !self.valid_at(world, here) {
            return Err(format!(
                "player is outside the signed postal contact {here:?}"
            ));
        }
        let before = world
            .postal_status(self.branch)
            .ok_or("fitted branch has no parcel status")?;
        if expedition.step_cooldown > 0.0
            || (matches!(self.action, Action::SortCollected)
                && before.at_sort.is_some_and(|slot| slot.ready_in_ticks > 0))
        {
            return Ok(None);
        }

        let expected = self.action.result();
        let actual = crate::postal::interact(expedition);
        if matches!(self.action, Action::SortCollected)
            && matches!(actual, Some(PostalAction::SortPending { .. }))
        {
            return Ok(None);
        }
        if actual != Some(expected) {
            return Err(format!(
                "postal input {actual:?} did not match {expected:?} at {here:?}"
            ));
        }
        let world = &expedition.world;
        let status = world
            .postal_status(self.branch)
            .ok_or("parcel status disappeared after operating the fixture")?;
        if !self.action.confirms(before, status) {
            return Err(format!(
                "postal input did not preserve the expected parcel custody for {self:?}"
            ));
        }

        let bytes = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&bytes)
            .map_err(|error| error.to_string())?;
        let carried = world.carried_postal_parcel();
        let now = world.inhabitant_tick();
        if restored.to_json().map_err(|error| error.to_string())? != bytes
            || restored.postal_status(self.branch) != Some(status)
            || restored.carried_postal_parcel() != carried
            || restored.inhabitant_tick() != now
            || player(&restored) != here
        {
            return Err(format!(
                "postal checkpoint failed exact restore for {self:?}"
            ));
        }

        Ok(Some(json!({
            "branch": self.branch, "fixture": self.fixture, "action": expected,
            "before": before, "status": status, "carried": carried,
            "tick": now, "round_trip_exact": true,
        })))
    }
}
