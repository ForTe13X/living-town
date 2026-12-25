//! Registered grade teller sides, office supports and public furniture.
use super::RegionalWorld;
use crate::{Point, PropSlot, furnishing::seating::SeatingGroup};
mod hall;
mod interior;
mod park_access;
mod parking;
mod plan;
mod site;
mod trade;
pub use hall::{BankHall, BankHallZone};
pub(super) use parking::branch_parking;

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BankProgram {
    Compact,
    OfficeBonsai,
    TellerTerminal,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BankOffice {
    /// Joined desk sections, ordered from the planted end to the clear writing position.
    pub desk: [PropSlot; 2],
    pub chair: PropSlot,
    pub shelf: PropSlot,
    pub files: Option<PropSlot>,
    /// Staff and visitor chairs share the second writing desk, one on each side.
    pub secondary_desk: [PropSlot; 2],
    pub secondary_chair: PropSlot,
    pub visitor_chair: PropSlot,
    pub visitor_table: [PropSlot; 2],
    /// Low freestanding panels. Facing is the normal to each straight run.
    pub partitions: Vec<PropSlot>,
    pub records: Vec<PropSlot>,
    pub door: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BankWallArt {
    pub wall: Point,
    /// The face of the opaque wall pointing into the lobby.
    pub facing: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BankBranch {
    pub building: Point,
    pub level: i8,
    pub entrance: Point,
    pub program: BankProgram,
    /// Joined in physical order and facing the public aisle.
    pub counter_run: Vec<PropSlot>,
    pub teller: PropSlot,
    pub customer: Point,
    pub clerk: Point,
    pub waiting: Vec<PropSlot>,
    /// Public computer support. The device occupies the same slot as its counter case.
    pub terminal: Option<PropSlot>,
    /// Joined terminal and return pairs followed by the two opposing pairs of the writing island.
    pub public_counter: Vec<PropSlot>,
    pub terminal_plant: Option<PropSlot>,
    /// Four ordered triples of two low edge spans and one end post, followed by a solitary post.
    /// Each span lies half a tile along its facing, leaving both adjacent tile centers free.
    pub queue_rails: Vec<PropSlot>,
    pub waiting_sofa: Option<SeatingGroup>,
    pub terminal_files: Vec<PropSlot>,
    pub waste_bins: Vec<PropSlot>,
    pub office: Option<BankOffice>,
    pub wall_art: Vec<BankWallArt>,
    pub plants: Vec<PropSlot>,
    /// Consecutive public squares, from the actual carriageway edge to the threshold.
    pub street_to_door: Vec<Point>,
}

impl BankBranch {
    /// Only the two full spans in each divider prevent movement across a tile edge.
    pub fn queue_boundaries(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.queue_rails
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|run| run[..2].iter())
            .map(|s| {
                let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(s.facing)];
                let q = Point::new(s.point.x + dx, s.point.y + dy);
                (s.point.min(q), s.point.max(q))
            })
    }

    pub fn queue_blocks(&self, a: Point, b: Point) -> bool {
        let edge = (a.min(b), a.max(b));
        self.queue_boundaries().any(|e| e == edge)
    }
}

impl RegionalWorld {
    pub fn bank_branches(&self) -> impl Iterator<Item = &BankBranch> {
        self.bank_branches.values()
    }

    pub fn bank_branch(&self, building: Point) -> Option<&BankBranch> {
        self.bank_branches.get(&building)
    }
}
