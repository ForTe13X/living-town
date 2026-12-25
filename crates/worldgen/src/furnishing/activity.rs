//! Secondary household activities fitted to a private upper sitting room.
use crate::{BuildingPlan, Point, storeys::StoreyPosition};
use serde::{Deserialize, Serialize};
mod fit;
mod template;
pub(crate) use fit::furnish;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum ActivityKind {
    Study,
    Dining,
    Music,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ActivityRole {
    ComputerDesk,
    LampDesk,
    FileCabinet,
    DeskChair,
    DiningTable,
    DiningChair,
    PianoLeft,
    PianoRight,
    Bookcase,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ActivityFixture {
    pub role: ActivityRole,
    pub point: Point,
    /// N/E/S/W. Seats face the work surface, cabinets face their user.
    pub facing: u8,
    /// Free operating square. A fully seated table or computer desk is used via its chair.
    pub approach: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ActivityDetailKind {
    Computer,
    DeskLamp,
    Pinboard,
    Picture,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ActivityDetail {
    pub kind: ActivityDetailKind,
    pub point: Point,
    /// Faces the user; the structural wall or tabletop lies behind.
    pub facing: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ActivityGroup {
    pub kind: ActivityKind,
    pub entrance: StoreyPosition,
    /// Computer desk, dining table, or left half of the keyboard from the player's seat.
    pub anchor: Point,
    pub fixtures: Vec<ActivityFixture>,
    pub details: Vec<ActivityDetail>,
    pub rug: Vec<Point>,
}

/// A dedicated food cupboard in the private kitchen serving this dining household.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenCupboard {
    pub entrance: StoreyPosition,
    pub point: Point,
    pub facing: u8,
    pub approach: Point,
    /// False when the existing kitchen shelving already supplies this working side.
    pub added: bool,
}

pub fn kitchen_cupboards(b: &BuildingPlan, level: i8) -> impl Iterator<Item = &KitchenCupboard> {
    b.resolved_storeys
        .as_deref()
        .and_then(|s| s.upper_home.get(&level))
        .into_iter()
        .flatten()
        .filter_map(|room| room.pantry.as_ref())
}

pub fn activity_groups(b: &BuildingPlan, level: i8) -> impl Iterator<Item = &ActivityGroup> {
    b.resolved_storeys
        .as_deref()
        .and_then(|s| s.upper_home.get(&level))
        .into_iter()
        .flatten()
        .flat_map(|room| &room.activities)
}

impl ActivityGroup {
    /// A chair occupying the operating face of a table, or the task chair of a desk.
    /// Its free approach serves the seated activity. The chair itself stays solid.
    pub fn operating_seat(&self, surface: &ActivityFixture) -> Option<&ActivityFixture> {
        let seat_role = match surface.role {
            ActivityRole::ComputerDesk => ActivityRole::DeskChair,
            ActivityRole::DiningTable => ActivityRole::DiningChair,
            _ => return None,
        };
        let point = template::step(surface.point, surface.facing);
        self.fixtures.iter().find(|seat| {
            seat.role == seat_role
                && seat.point == point
                && template::step(seat.point, seat.facing) == surface.point
        })
    }
}

/// Keep the original decor supports when later activity and cabinet kits add
/// other floor slots. A query without additions borrows the floor.
pub(super) fn primary_floor<'a>(
    b: &BuildingPlan,
    floor: &'a crate::storeys::FloorPlan,
) -> std::borrow::Cow<'a, crate::storeys::FloorPlan> {
    let mut occupied = activity_groups(b, floor.level)
        .flat_map(|g| g.fixtures.iter().map(|s| s.point))
        .chain(
            kitchen_cupboards(b, floor.level)
                .filter(|s| s.added)
                .map(|s| s.point),
        )
        .chain(
            b.kitchen_runs(floor.level)
                .iter()
                .filter_map(|run| run.program.as_ref())
                .flat_map(|program| program.extra.iter().map(|module| module.point)),
        )
        .chain(
            b.domestic_rooms(floor.level)
                .iter()
                .filter_map(|room| room.bedroom.as_ref())
                .flat_map(|program| {
                    program
                        .storage
                        .iter()
                        .filter(|bay| !bay.reused)
                        .map(|bay| bay.slot.point)
                }),
        )
        .peekable();
    if occupied.peek().is_none() {
        return std::borrow::Cow::Borrowed(floor);
    }
    let points: std::collections::BTreeSet<_> = occupied.collect();
    if !floor.props.iter().any(|s| points.contains(&s.point)) {
        return std::borrow::Cow::Borrowed(floor);
    }
    let mut primary = floor.clone();
    primary.props.retain(|s| !points.contains(&s.point));
    std::borrow::Cow::Owned(primary)
}

impl ActivityRole {
    pub fn prop_role(self) -> crate::PropRole {
        match self {
            Self::DeskChair | Self::DiningChair => crate::PropRole::Chair,
            Self::FileCabinet | Self::Bookcase => crate::PropRole::Shelf,
            _ => crate::PropRole::Table,
        }
    }
}
