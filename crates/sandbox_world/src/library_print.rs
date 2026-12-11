//! A fitted print room's finite paper, timed press and public output tray.

use crate::{Sandbox, WorldSource, stock::ItemKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{LibraryPrintRoom, PrintFixture, PrintFixtureKind},
    storeys::StoreyPosition,
};

pub const LIBRARY_PRINT_TICKS: u64 = 7;
pub const LIBRARY_PRINT_INITIAL_SHEETS: u16 = 4;
pub const LIBRARY_PRINT_SUPPLY_CAPACITY: u16 = 6;
pub const LIBRARY_PRINT_OUTPUT_CAPACITY: u16 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LibraryPressStatus {
    pub ready_in_ticks: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LibraryPrintStatus {
    pub queued: bool,
    pub press: Option<LibraryPressStatus>,
    pub supplies: u16,
    pub output: u16,
    pub completed: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryPrintAction {
    RequestQueued,
    RequestAlreadyQueued,
    PressStarted,
    PrintPending { ready_in_ticks: u64 },
    PrintReady,
    GuideDeposited,
    Supplies { sheets: u16 },
    NotAtFixture,
    WrongSite,
    NoRequest,
    JobInProgress,
    NoJob,
    OutOfPaper,
    OutputFull,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Job {
    Requested,
    Running { started_at: u64 },
}

#[derive(Clone, Copy, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RoomEdits {
    completed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    job: Option<Job>,
}

impl RoomEdits {
    fn press(self, now: u64) -> Option<LibraryPressStatus> {
        let Some(Job::Running { started_at }) = self.job else {
            return None;
        };
        Some(LibraryPressStatus {
            ready_in_ticks: LIBRARY_PRINT_TICKS.saturating_sub(now.saturating_sub(started_at)),
        })
    }
}

#[derive(Default)]
pub(super) struct LibraryPrintState(BTreeMap<Point, RoomEdits>);

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LibraryPrintSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rooms: Vec<(Point, RoomEdits)>,
}

impl LibraryPrintSnapshot {
    pub(super) fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }
}

impl LibraryPrintState {
    pub(super) fn snapshot(&self) -> LibraryPrintSnapshot {
        LibraryPrintSnapshot {
            rooms: self.0.iter().map(|(&room, &edit)| (room, edit)).collect(),
        }
    }

    fn restore(
        snapshot: LibraryPrintSnapshot,
        now: u64,
        fitted: impl Fn(Point) -> bool,
    ) -> Option<Self> {
        let mut rooms = BTreeMap::new();
        for (entrance, edit) in snapshot.rooms {
            let earliest = u64::from(edit.completed) * LIBRARY_PRINT_TICKS;
            if !fitted(entrance)
                || edit == RoomEdits::default()
                || now < earliest
                || matches!(edit.job, Some(Job::Running { started_at })
                    if started_at < earliest || started_at > now)
                || rooms.insert(entrance, edit).is_some()
            {
                return None;
            }
        }
        Some(Self(rooms))
    }

    fn edits(&self, entrance: Point) -> RoomEdits {
        self.0.get(&entrance).copied().unwrap_or_default()
    }

    /// Sheets already transformed or still in the press, and guides produced.
    pub(super) fn stock_accounting(&self) -> (i64, i64) {
        self.0.values().fold((0, 0), |(sheets, guides), edit| {
            let completed = i64::from(edit.completed);
            let on_press = i64::from(matches!(edit.job, Some(Job::Running { .. })));
            (sheets + completed + on_press, guides + completed)
        })
    }
}

pub(super) fn fitted_room(source: &WorldSource, entrance: Point) -> Option<&LibraryPrintRoom> {
    let WorldSource::Region(region) = source else {
        return None;
    };
    region.library_print_room(entrance)
}

pub(super) fn fitted_fixture(
    source: &WorldSource,
    entrance: Point,
    at: StoreyPosition,
) -> Option<&PrintFixture> {
    if at.level != 0 {
        return None;
    }
    fitted_room(source, entrance)?
        .fixtures
        .iter()
        .find(|fixture| fixture.at == at.point)
}

pub(super) fn accepts(
    source: &WorldSource,
    entrance: Point,
    at: StoreyPosition,
    item: ItemKind,
) -> bool {
    fitted_fixture(source, entrance, at).is_none_or(|fixture| match fixture.kind {
        PrintFixtureKind::Supply => item == ItemKind::BlankPaper,
        PrintFixtureKind::Output => item == ItemKind::ReadingGuide,
        PrintFixtureKind::Intake | PrintFixtureKind::Press => false,
    })
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

impl Sandbox {
    /// The current room and its fixture at the player's exact signed contact.
    pub fn nearby_library_print_fixture(&self) -> Option<(Point, &PrintFixture)> {
        if self.player_level() != 0 || !self.at_service_fixture() {
            return None;
        }
        let entrance = self.active_building_plan()?.id;
        let room = fitted_room(self.worldgen(), entrance)?;
        let fixture = room
            .fixtures
            .iter()
            .find(|fixture| fixture.approach == self.player())?;
        let floor = self.active_interior()?.floor(0)?;
        self.fixture_accessible(floor, fixture.at, grade(fixture.approach))
            .then_some((entrance, fixture))
    }

    pub fn library_print_status(&self, entrance: Point) -> Option<LibraryPrintStatus> {
        let room = fitted_room(self.worldgen(), entrance)?;
        let supply = room.fixture(PrintFixtureKind::Supply)?;
        let output = room.fixture(PrintFixtureKind::Output)?;
        let edit = self.library_print.edits(entrance);
        Some(LibraryPrintStatus {
            queued: edit.job == Some(Job::Requested),
            press: edit.press(self.inhabitant_tick()),
            supplies: self.stock_units(
                entrance,
                grade(supply.at),
                ItemKind::BlankPaper,
                LIBRARY_PRINT_INITIAL_SHEETS,
            ),
            output: self.stock_units(entrance, grade(output.at), ItemKind::ReadingGuide, 0),
            completed: edit.completed,
        })
    }

    /// Queue, start, or release a job from the signed side of the named fixture.
    pub fn operate_library_print(&mut self, entrance: Point, fixture: Point) -> LibraryPrintAction {
        use LibraryPrintAction::*;
        let Some((id, contact)) = self.nearby_library_print_fixture() else {
            return NotAtFixture;
        };
        if id != entrance {
            return WrongSite;
        }
        if contact.at != fixture {
            return NotAtFixture;
        }
        let kind = contact.kind;
        let approach = grade(contact.approach);
        let mut edit = self.library_print.edits(entrance);
        let now = self.inhabitant_tick();
        let action = match kind {
            PrintFixtureKind::Intake => {
                match edit.job {
                    Some(Job::Requested) => return RequestAlreadyQueued,
                    Some(Job::Running { .. }) => return JobInProgress,
                    None => edit.job = Some(Job::Requested),
                }
                RequestQueued
            }
            PrintFixtureKind::Press => {
                if let Some(press) = edit.press(now) {
                    return if press.ready_in_ticks == 0 {
                        PrintReady
                    } else {
                        PrintPending {
                            ready_in_ticks: press.ready_in_ticks,
                        }
                    };
                }
                if edit.job != Some(Job::Requested) {
                    return NoRequest;
                }
                let Some(supply) = fitted_room(self.worldgen(), entrance)
                    .and_then(|room| room.fixture(PrintFixtureKind::Supply))
                else {
                    return OutOfPaper;
                };
                let (paper_at, paper_contact) = (grade(supply.at), grade(supply.approach));
                // The press claims one real sheet from this room's supply when its feed starts.
                if !self.withdraw_stock(entrance, paper_at, paper_contact, ItemKind::BlankPaper) {
                    return OutOfPaper;
                }
                edit.job = Some(Job::Running { started_at: now });
                PressStarted
            }
            PrintFixtureKind::Output => {
                let Some(press) = edit.press(now) else {
                    return NoJob;
                };
                if press.ready_in_ticks > 0 {
                    return PrintPending {
                        ready_in_ticks: press.ready_in_ticks,
                    };
                }
                if !self.deposit_stock(entrance, grade(fixture), approach, ItemKind::ReadingGuide) {
                    return OutputFull;
                }
                edit.completed += 1;
                edit.job = None;
                GuideDeposited
            }
            PrintFixtureKind::Supply => {
                return Supplies {
                    sheets: self.stock_units(
                        entrance,
                        grade(fixture),
                        ItemKind::BlankPaper,
                        LIBRARY_PRINT_INITIAL_SHEETS,
                    ),
                };
            }
        };
        self.library_print.0.insert(entrance, edit);
        action
    }

    /// Unified library print operation for both player (`AgentId(0)`) and autonomous NPCs.
    pub fn operate_library_print_for(
        &mut self,
        agent: crate::agents::AgentId,
        entrance: Point,
        fixture: Point,
    ) -> LibraryPrintAction {
        if agent == crate::agents::AgentId(0) {
            return self.operate_library_print(entrance, fixture);
        }
        use LibraryPrintAction::*;
        let Some(k) = self.agents.get_kinematic(agent) else {
            return NotAtFixture;
        };
        if k.level != 0 {
            return NotAtFixture;
        }
        let stand = Point::new(k.pos_x, k.pos_y);
        let Some(room) = fitted_room(self.worldgen(), entrance) else {
            return WrongSite;
        };
        let Some(contact) = room
            .fixtures
            .iter()
            .find(|f| f.at == fixture && f.approach == stand)
        else {
            return NotAtFixture;
        };
        let kind = contact.kind;
        let approach = grade(contact.approach);
        let mut edit = self.library_print.edits(entrance);
        let now = self.inhabitant_tick();
        let action = match kind {
            PrintFixtureKind::Intake => {
                match edit.job {
                    Some(Job::Requested) => return RequestAlreadyQueued,
                    Some(Job::Running { .. }) => return JobInProgress,
                    None => edit.job = Some(Job::Requested),
                }
                RequestQueued
            }
            PrintFixtureKind::Press => {
                if let Some(press) = edit.press(now) {
                    return if press.ready_in_ticks == 0 {
                        PrintReady
                    } else {
                        PrintPending {
                            ready_in_ticks: press.ready_in_ticks,
                        }
                    };
                }
                if edit.job != Some(Job::Requested) {
                    return NoRequest;
                }
                let Some(supply) = room.fixture(PrintFixtureKind::Supply) else {
                    return OutOfPaper;
                };
                if !self.withdraw_stock(
                    entrance,
                    grade(supply.at),
                    grade(supply.approach),
                    ItemKind::BlankPaper,
                ) {
                    return OutOfPaper;
                }
                edit.job = Some(Job::Running { started_at: now });
                PressStarted
            }
            PrintFixtureKind::Output => {
                let Some(press) = edit.press(now) else {
                    return NoJob;
                };
                if press.ready_in_ticks > 0 {
                    return PrintPending {
                        ready_in_ticks: press.ready_in_ticks,
                    };
                }
                if !self.deposit_stock(entrance, grade(fixture), approach, ItemKind::ReadingGuide) {
                    return OutputFull;
                }
                edit.completed += 1;
                edit.job = None;
                GuideDeposited
            }
            PrintFixtureKind::Supply => {
                return Supplies {
                    sheets: self.stock_units(
                        entrance,
                        grade(fixture),
                        ItemKind::BlankPaper,
                        LIBRARY_PRINT_INITIAL_SHEETS,
                    ),
                };
            }
        };
        self.library_print.0.insert(entrance, edit);
        action
    }

    pub(super) fn restore_library_print(
        &mut self,
        snapshot: LibraryPrintSnapshot,
        clock: u64,
    ) -> bool {
        let Some(state) = LibraryPrintState::restore(snapshot, clock, |entrance| {
            fitted_room(self.worldgen(), entrance).is_some()
        }) else {
            return false;
        };
        self.library_print = state;
        true
    }
}

#[cfg(test)]
mod tests;
