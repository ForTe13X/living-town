//! Parcel custody from intake through the fitted branch's collection cart.

use crate::{Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{PostalCollection, PostalFixture, PostalFixtureKind, RegionalWorld},
};

const INTAKE_CAPACITY: u8 = 3;
const SORT_TICKS: u64 = 3;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PostalParcelStage {
    Unsorted,
    Sorted,
    Outgoing,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PostalParcel {
    pub branch: Point,
    /// Numbered within the branch's intake batch, starting at one.
    pub serial: u8,
    pub stage: PostalParcelStage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PostalSortStatus {
    pub serial: u8,
    pub ready_in_ticks: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PostalStatus {
    pub intake: u8,
    pub at_sort: Option<PostalSortStatus>,
    pub dispatched: u8,
    #[serde(skip_serializing_if = "empty_count")]
    pub loaded: u8,
    pub carried: Option<PostalParcel>,
}

impl PostalStatus {
    pub fn waiting_for_collection(self) -> u8 {
        self.dispatched
            - self.loaded
            - u8::from(
                self.carried
                    .is_some_and(|p| p.stage == PostalParcelStage::Outgoing),
            )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PostalAction {
    IntakeCollected,
    SortDeposited,
    SortPending { ready_in_ticks: u64 },
    SortCollected,
    Dispatched,
    DispatchCollected,
    DispatchReturned,
    CollectionLoaded,
    NeedsDispatch,
    Lockers,
    NotAtFixture,
    WrongBranch,
    CarryFull,
    IntakeEmpty,
    SortOccupied,
    NoParcel,
    NeedsSort,
    AlreadySorted,
}

#[derive(Clone, Copy, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct BranchEdits {
    dispatched: u8,
    #[serde(default, skip_serializing_if = "empty_count")]
    loaded: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sort_started: Option<u64>,
}

#[derive(Default)]
pub(super) struct PostalState {
    branches: BTreeMap<Point, BranchEdits>,
    pub(crate) carried: Option<PostalParcel>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PostalSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    branches: Vec<(Point, BranchEdits)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    carried: Option<PostalParcel>,
}

impl PostalSnapshot {
    pub(super) fn is_empty(&self) -> bool {
        self.branches.is_empty() && self.carried.is_none()
    }
}

fn sorting_remaining(now: u64, started: u64) -> u64 {
    SORT_TICKS.saturating_sub(now.saturating_sub(started))
}

fn empty_count(value: &u8) -> bool {
    *value == 0
}

impl PostalState {
    pub(super) fn snapshot(&self) -> PostalSnapshot {
        PostalSnapshot {
            branches: self
                .branches
                .iter()
                .map(|(&id, &edit)| (id, edit))
                .collect(),
            carried: self.carried,
        }
    }

    fn restore(
        snapshot: PostalSnapshot,
        now: u64,
        collection_at: impl Fn(Point) -> Option<bool>,
    ) -> Option<Self> {
        let mut branches = BTreeMap::new();
        for (id, edit) in snapshot.branches {
            let has_collection = collection_at(id)?;
            if edit == BranchEdits::default()
                || edit.dispatched > INTAKE_CAPACITY
                || edit.loaded > edit.dispatched
                || (edit.loaded > 0 && !has_collection)
                || edit
                    .sort_started
                    .is_some_and(|started| edit.dispatched == INTAKE_CAPACITY || started > now)
                || branches.insert(id, edit).is_some()
            {
                return None;
            }
        }
        if let Some(parcel) = snapshot.carried {
            let edit = branches.get(&parcel.branch).copied().unwrap_or_default();
            let has_collection = collection_at(parcel.branch)?;
            let valid = if parcel.stage == PostalParcelStage::Outgoing {
                has_collection
                    && parcel.serial == edit.loaded + 1
                    && parcel.serial <= edit.dispatched
            } else {
                edit.sort_started.is_none()
                    && edit.dispatched < INTAKE_CAPACITY
                    && parcel.serial == edit.dispatched + 1
            };
            if !valid {
                return None;
            }
        }
        Some(Self {
            branches,
            carried: snapshot.carried,
        })
    }

    fn status(&self, branch: Point, now: u64) -> PostalStatus {
        let edit = self.branches.get(&branch).copied().unwrap_or_default();
        let carried = self.carried.filter(|parcel| parcel.branch == branch);
        let at_sort = edit.sort_started.map(|started| PostalSortStatus {
            serial: edit.dispatched + 1,
            ready_in_ticks: sorting_remaining(now, started),
        });
        let processing = carried.is_some_and(|p| p.stage != PostalParcelStage::Outgoing);
        PostalStatus {
            intake: INTAKE_CAPACITY - edit.dispatched - u8::from(processing || at_sort.is_some()),
            at_sort,
            dispatched: edit.dispatched,
            loaded: edit.loaded,
            carried,
        }
    }

    fn operate(
        &mut self,
        branch: Point,
        kind: PostalFixtureKind,
        now: u64,
        has_collection: bool,
    ) -> PostalAction {
        let mut edit = self.branches.get(&branch).copied().unwrap_or_default();
        let action = match kind {
            PostalFixtureKind::Lockers => return PostalAction::Lockers,
            _ if self.carried.is_some_and(|parcel| parcel.branch != branch) => {
                return PostalAction::WrongBranch;
            }
            PostalFixtureKind::Intake => {
                if self.carried.is_some() {
                    return PostalAction::CarryFull;
                }
                if edit.sort_started.is_some() {
                    return PostalAction::SortOccupied;
                }
                if edit.dispatched == INTAKE_CAPACITY {
                    return PostalAction::IntakeEmpty;
                }
                self.carried = Some(PostalParcel {
                    branch,
                    serial: edit.dispatched + 1,
                    stage: PostalParcelStage::Unsorted,
                });
                PostalAction::IntakeCollected
            }
            PostalFixtureKind::Sort => {
                if let Some(parcel) = self.carried {
                    if parcel.stage != PostalParcelStage::Unsorted {
                        return PostalAction::AlreadySorted;
                    }
                    self.carried = None;
                    edit.sort_started = Some(now);
                    PostalAction::SortDeposited
                } else {
                    let Some(started) = edit.sort_started else {
                        return PostalAction::NoParcel;
                    };
                    let ready_in_ticks = sorting_remaining(now, started);
                    if ready_in_ticks > 0 {
                        return PostalAction::SortPending { ready_in_ticks };
                    }
                    self.carried = Some(PostalParcel {
                        branch,
                        serial: edit.dispatched + 1,
                        stage: PostalParcelStage::Sorted,
                    });
                    edit.sort_started = None;
                    PostalAction::SortCollected
                }
            }
            PostalFixtureKind::Dispatch => match self.carried.map(|p| p.stage) {
                None if has_collection && edit.loaded < edit.dispatched => {
                    self.carried = Some(PostalParcel {
                        branch,
                        serial: edit.loaded + 1,
                        stage: PostalParcelStage::Outgoing,
                    });
                    PostalAction::DispatchCollected
                }
                None => return PostalAction::NoParcel,
                Some(PostalParcelStage::Unsorted) => return PostalAction::NeedsSort,
                Some(PostalParcelStage::Sorted) => {
                    self.carried = None;
                    edit.dispatched += 1;
                    PostalAction::Dispatched
                }
                Some(PostalParcelStage::Outgoing) => {
                    self.carried = None;
                    PostalAction::DispatchReturned
                }
            },
        };
        if edit == BranchEdits::default() {
            self.branches.remove(&branch);
        } else {
            self.branches.insert(branch, edit);
        }
        action
    }

    fn load_collection(&mut self, branch: Point) -> PostalAction {
        let Some(parcel) = self.carried else {
            return PostalAction::NoParcel;
        };
        if parcel.branch != branch {
            return PostalAction::WrongBranch;
        }
        let Some(edit) = self.branches.get_mut(&branch) else {
            return PostalAction::NeedsDispatch;
        };
        if parcel.stage != PostalParcelStage::Outgoing
            || parcel.serial != edit.loaded + 1
            || parcel.serial > edit.dispatched
        {
            return PostalAction::NeedsDispatch;
        }
        edit.loaded += 1;
        self.carried = None;
        PostalAction::CollectionLoaded
    }
}

impl Sandbox {
    fn postal_region(&self) -> Option<&RegionalWorld> {
        match self.worldgen() {
            WorldSource::Region(region) => Some(region),
            WorldSource::Expedition(_) => None,
        }
    }

    /// Return the fixture facing the player's exact ground-floor approach.
    pub fn nearby_postal_fixture(&self) -> Option<(Point, &PostalFixture)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        self.postal_region()?.postal_branches().find_map(|branch| {
            branch
                .fixtures
                .iter()
                .find(|fixture| fixture.approach == self.player())
                .map(|fixture| (branch.id, fixture))
        })
    }

    /// Take or hand off a parcel at the given branch's signed fixture contact.
    pub fn operate_postal(&mut self, branch: Point, fixture: Point) -> PostalAction {
        let Some((id, contact)) = self.nearby_postal_fixture() else {
            return PostalAction::NotAtFixture;
        };
        if id != branch {
            return PostalAction::WrongBranch;
        }
        if contact.at != fixture {
            return PostalAction::NotAtFixture;
        }
        let kind = contact.kind;
        let has_collection = self
            .postal_region()
            .and_then(|region| region.postal_branch(branch))
            .is_some_and(|branch| branch.collection.is_some());
        self.postal
            .operate(branch, kind, self.inhabitant_tick(), has_collection)
    }

    pub fn nearby_postal_collection(&self) -> Option<(Point, &PostalCollection)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        self.postal_region()?.postal_branches().find_map(|branch| {
            let collection = branch.collection.as_ref()?;
            (collection.approach == self.player()).then_some((branch.id, collection))
        })
    }

    pub fn operate_postal_collection(&mut self, branch: Point, cart: Point) -> PostalAction {
        let Some((id, collection)) = self.nearby_postal_collection() else {
            return PostalAction::NotAtFixture;
        };
        if id != branch {
            return PostalAction::WrongBranch;
        }
        if collection.cart != cart {
            return PostalAction::NotAtFixture;
        }
        self.postal.load_collection(branch)
    }

    /// Unified postal operation for both active protagonist and autonomous NPCs.
    pub fn operate_postal_for(
        &mut self,
        agent: crate::agents::AgentId,
        branch: Point,
        fixture: Point,
    ) -> PostalAction {
        if self.is_active_protagonist(agent) {
            return self.operate_postal(branch, fixture);
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return PostalAction::NotAtFixture;
        };
        if k.level != 0 {
            return PostalAction::NotAtFixture;
        }
        let stand = Point::new(k.pos_x, k.pos_y);
        let Some(region) = self.postal_region() else {
            return PostalAction::WrongBranch;
        };
        let Some(b) = region.postal_branch(branch) else {
            return PostalAction::WrongBranch;
        };
        let Some(contact) = b
            .fixtures
            .iter()
            .find(|f| f.at == fixture && f.approach == stand)
        else {
            return PostalAction::NotAtFixture;
        };
        let kind = contact.kind;
        let has_collection = b.collection.is_some();
        let now = self.inhabitant_tick();
        let prev = self.postal.carried;
        self.postal.carried = self.npc_custody.postal_carried.remove(&agent);
        let action = self.postal.operate(branch, kind, now, has_collection);
        if let Some(updated) = self.postal.carried.take() {
            self.npc_custody.postal_carried.insert(agent, updated);
        }
        self.postal.carried = prev;
        action
    }

    /// The conserved intake, sorting bench, dispatch and carried parcel for one fitted branch.
    pub fn postal_status(&self, branch: Point) -> Option<PostalStatus> {
        self.postal_region()?.postal_branch(branch)?;
        Some(self.postal.status(branch, self.inhabitant_tick()))
    }

    pub fn carried_postal_parcel(&self) -> Option<PostalParcel> {
        self.postal.carried
    }

    pub(super) fn restore_postal(&mut self, snapshot: PostalSnapshot) -> bool {
        let Some(postal) = PostalState::restore(snapshot, self.inhabitant_tick(), |branch| {
            self.postal_region()
                .and_then(|region| region.postal_branch(branch))
                .map(|branch| branch.collection.is_some())
        }) else {
            return false;
        };
        self.postal = postal;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PostalFixtureKind::{Dispatch, Intake, Sort};

    const BRANCH: Point = Point::new(4, 8);
    const OTHER: Point = Point::new(8, 4);

    fn round_trip(state: &mut PostalState, clock: u64) {
        let saved = serde_json::to_string(&state.snapshot()).unwrap();
        *state = PostalState::restore(serde_json::from_str(&saved).unwrap(), clock, |id| {
            (id == BRANCH || id == OTHER).then_some(true)
        })
        .unwrap();
        assert_eq!(saved, serde_json::to_string(&state.snapshot()).unwrap());
    }

    #[test]
    fn a_finite_batch_keeps_each_serial_and_stage_across_checkpoints() {
        let mut state = PostalState::default();
        for serial in 1..=INTAKE_CAPACITY {
            let start = u64::from(serial) * 10;
            assert_eq!(
                state.operate(BRANCH, Intake, start, false),
                PostalAction::IntakeCollected
            );
            let unsorted = PostalParcel {
                branch: BRANCH,
                serial,
                stage: PostalParcelStage::Unsorted,
            };
            round_trip(&mut state, start);
            assert_eq!(state.carried, Some(unsorted));
            assert_eq!(
                state.operate(BRANCH, Dispatch, start, false),
                PostalAction::NeedsSort
            );

            assert_eq!(
                state.operate(BRANCH, Sort, start, false),
                PostalAction::SortDeposited
            );
            round_trip(&mut state, start + 1);
            assert_eq!(state.carried, None);
            let status = state.status(BRANCH, start + 1);
            let at_sort = status.at_sort.unwrap();
            assert_eq!(at_sort.serial, serial);
            assert_eq!(status.intake + status.dispatched + 1, INTAKE_CAPACITY);
            assert_eq!(
                state.operate(BRANCH, Sort, start + 1, false),
                PostalAction::SortPending {
                    ready_in_ticks: SORT_TICKS - 1
                },
            );
            assert_eq!(
                state.operate(BRANCH, Intake, start + 1, false),
                PostalAction::SortOccupied
            );
            let ready = start + SORT_TICKS;
            assert_eq!(
                state.operate(BRANCH, Sort, ready, false),
                PostalAction::SortCollected
            );
            round_trip(&mut state, ready);
            assert_eq!(
                state.carried,
                Some(PostalParcel {
                    stage: PostalParcelStage::Sorted,
                    ..unsorted
                })
            );
            assert_eq!(
                state.operate(BRANCH, Dispatch, ready, false),
                PostalAction::Dispatched
            );
            assert_eq!(state.status(BRANCH, ready).dispatched, serial);
        }
        assert_eq!(
            state.operate(BRANCH, Intake, 100, false),
            PostalAction::IntakeEmpty
        );
        assert_eq!(
            state.operate(BRANCH, Dispatch, 100, false),
            PostalAction::NoParcel
        );
    }

    #[test]
    fn the_player_has_one_carry_and_only_the_assigned_branch_can_process_it() {
        let mut state = PostalState::default();
        assert_eq!(
            state.operate(BRANCH, Intake, 0, false),
            PostalAction::IntakeCollected
        );
        assert_eq!(
            state.operate(BRANCH, Intake, 0, false),
            PostalAction::CarryFull
        );
        for fixture in [Intake, Sort, Dispatch] {
            assert_eq!(
                state.operate(OTHER, fixture, 0, false),
                PostalAction::WrongBranch
            );
        }
        assert_eq!(
            state.operate(BRANCH, Sort, 0, false),
            PostalAction::SortDeposited
        );
        assert_eq!(
            state.operate(OTHER, Intake, 1, false),
            PostalAction::IntakeCollected
        );
        round_trip(&mut state, SORT_TICKS);
        assert_eq!(
            state.operate(BRANCH, Sort, SORT_TICKS, false),
            PostalAction::WrongBranch
        );
        assert_eq!(
            state
                .status(BRANCH, SORT_TICKS)
                .at_sort
                .unwrap()
                .ready_in_ticks,
            0
        );
        assert_eq!(state.carried.unwrap().branch, OTHER);
    }

    #[test]
    fn collection_transfers_oldest_serial_after_a_saved_carry_to_the_cart() {
        let mut state = PostalState::default();
        for serial in 1..=INTAKE_CAPACITY {
            let start = u64::from(serial) * 10;
            assert_eq!(
                state.operate(BRANCH, Intake, start, true),
                PostalAction::IntakeCollected
            );
            assert_eq!(state.load_collection(BRANCH), PostalAction::NeedsDispatch);
            assert_eq!(
                state.operate(BRANCH, Sort, start, true),
                PostalAction::SortDeposited
            );
            let now = start + SORT_TICKS;
            assert_eq!(
                state.operate(BRANCH, Sort, now, true),
                PostalAction::SortCollected
            );
            assert_eq!(state.load_collection(BRANCH), PostalAction::NeedsDispatch);
            assert_eq!(
                state.operate(BRANCH, Dispatch, now, true),
                PostalAction::Dispatched
            );
        }
        assert_eq!(
            state.operate(BRANCH, Dispatch, 40, true),
            PostalAction::DispatchCollected
        );
        assert_eq!(
            state.operate(BRANCH, Dispatch, 40, true),
            PostalAction::DispatchReturned
        );
        assert_eq!(
            state.status(BRANCH, 40).waiting_for_collection(),
            INTAKE_CAPACITY
        );
        for serial in 1..=INTAKE_CAPACITY {
            assert_eq!(
                state.operate(BRANCH, Dispatch, 40, true),
                PostalAction::DispatchCollected
            );
            assert_eq!(state.carried.unwrap().serial, serial);
            assert_eq!(state.status(BRANCH, 40).intake, 0);
            assert_eq!(
                state.status(BRANCH, 40).waiting_for_collection(),
                INTAKE_CAPACITY - serial
            );
            assert!(PostalState::restore(state.snapshot(), 40, |_| Some(false)).is_none());
            round_trip(&mut state, 40);
            assert_eq!(state.load_collection(OTHER), PostalAction::WrongBranch);
            assert_eq!(
                state.load_collection(BRANCH),
                PostalAction::CollectionLoaded
            );
            assert_eq!(state.status(BRANCH, 40).loaded, serial);
            assert_eq!(state.load_collection(BRANCH), PostalAction::NoParcel);
            round_trip(&mut state, 40);
        }
        assert_eq!(
            state.operate(BRANCH, Dispatch, 40, true),
            PostalAction::NoParcel
        );
    }

    #[test]
    fn restore_rejects_unfitted_duplicate_and_impossible_custody() {
        let exists = |id| (id == BRANCH).then_some(false);
        let sorting = BranchEdits {
            dispatched: 0,
            sort_started: Some(9),
            ..Default::default()
        };
        let carried = PostalParcel {
            branch: BRANCH,
            serial: 1,
            stage: PostalParcelStage::Unsorted,
        };
        for snapshot in [
            PostalSnapshot {
                branches: vec![(OTHER, sorting)],
                carried: None,
            },
            PostalSnapshot {
                branches: vec![(BRANCH, sorting), (BRANCH, sorting)],
                carried: None,
            },
            PostalSnapshot {
                branches: vec![(BRANCH, sorting)],
                carried: Some(carried),
            },
            PostalSnapshot {
                branches: vec![],
                carried: Some(PostalParcel {
                    serial: 2,
                    ..carried
                }),
            },
            PostalSnapshot {
                branches: vec![(
                    BRANCH,
                    BranchEdits {
                        dispatched: INTAKE_CAPACITY,
                        ..sorting
                    },
                )],
                carried: None,
            },
        ] {
            assert!(PostalState::restore(snapshot, 9, exists).is_none());
        }
        assert!(
            PostalState::restore(
                PostalSnapshot {
                    branches: vec![(BRANCH, sorting)],
                    carried: None
                },
                8,
                exists
            )
            .is_none()
        );
    }
}
