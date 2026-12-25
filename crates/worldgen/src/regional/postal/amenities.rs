//! Amenities reserve actual floor slots and face reachable room contacts.
use std::collections::{BTreeSet, VecDeque};

use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCellKind, FloorPlan},
};

use super::{PostalBranch, PostalFixtureKind, PostalTier, program::offset};

const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const FURNISHING: u64 = 0x8e9b_54cf_9bda_e471;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PostalAmenityKind {
    WaitingBench,
    WritingDesk,
    StaffCabinet,
    RestroomToilet,
    RestroomBasin,
    Noticeboard,
    Artwork,
}

impl PostalAmenityKind {
    fn role(self) -> Option<PropRole> {
        match self {
            Self::WaitingBench => Some(PropRole::Chair),
            Self::WritingDesk => Some(PropRole::Table),
            Self::StaffCabinet => Some(PropRole::Shelf),
            Self::RestroomToilet => Some(PropRole::Chair),
            Self::RestroomBasin | Self::Noticeboard | Self::Artwork => None,
        }
    }

    fn allows(self, room: RoomKind) -> bool {
        match self {
            Self::WaitingBench | Self::WritingDesk | Self::Noticeboard | Self::Artwork => {
                room == RoomKind::Reception
            }
            Self::StaffCabinet => matches!(room, RoomKind::Staff | RoomKind::Storage),
            Self::RestroomToilet | Self::RestroomBasin => room == RoomKind::Bath,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PostalAmenity {
    /// Floor anchor, or the solid wall tile that supports a wall-mounted model.
    pub at: Point,
    pub approach: Point,
    /// Clockwise quarter-turns from negative world y, toward positive world x.
    pub facing: u8,
    pub kind: PostalAmenityKind,
}

impl PostalAmenity {
    fn second_bench_cell(self, first: Point) -> Option<Point> {
        if self.kind != PostalAmenityKind::WaitingBench {
            return None;
        }
        let local_right = DIRECTIONS[(usize::from(self.facing) + 1) % 4];
        Some(offset(first, local_right, 1))
    }

    /// Floor cells occupied by the model. The bench spans its anchor and local +X.
    pub fn occupied(self) -> impl Iterator<Item = Point> {
        [
            self.kind.role().map(|_| self.at),
            self.second_bench_cell(self.at),
        ]
        .into_iter()
        .flatten()
    }

    fn approaches(self) -> impl Iterator<Item = Point> {
        [Some(self.approach), self.second_bench_cell(self.approach)]
            .into_iter()
            .flatten()
    }
}

pub(super) fn dress(plan: &mut BuildingPlan, branch: &mut PostalBranch, seed: u64) {
    use PostalAmenityKind::*;

    let Some(floor) = plan.resolved_storeys.as_mut().and_then(|s| s.floor_mut(0)) else {
        return;
    };
    let lockers = branch
        .fixture(PostalFixtureKind::Lockers)
        .map_or(branch.entrance, |f| f.at);
    let sort = branch
        .fixture(PostalFixtureKind::Sort)
        .map_or(branch.staff_door, |f| f.at);
    let mut fit = Fit::new(floor, branch);
    for (kind, near) in [
        (RestroomToilet, branch.staff_door),
        (WritingDesk, lockers),
        (WaitingBench, branch.entrance),
        (StaffCabinet, sort),
        (Noticeboard, lockers),
        (Artwork, branch.entrance),
        (RestroomBasin, branch.staff_door),
    ] {
        fit.place(kind, near, seed);
    }
    if branch.tier == PostalTier::District {
        fit.place(WaitingBench, lockers, seed);
    }
    branch.amenities = fit.placements;
    floor
        .props
        .extend(branch.amenities.iter().flat_map(|amenity| {
            amenity.kind.role().into_iter().flat_map(move |role| {
                amenity.occupied().map(move |point| PropSlot {
                    point,
                    role,
                    facing: amenity.facing,
                })
            })
        }));
    plan.props.clone_from(&floor.props);
}

struct Fit<'a> {
    floor: &'a FloorPlan,
    entry: Point,
    open: BTreeSet<Point>,
    reserved: BTreeSet<Point>,
    contacts: BTreeSet<Point>,
    placements: Vec<PostalAmenity>,
}

impl<'a> Fit<'a> {
    fn new(floor: &'a FloorPlan, branch: &PostalBranch) -> Self {
        let occupied = floor
            .props
            .iter()
            .map(|prop| prop.point)
            .collect::<BTreeSet<_>>();
        let open = floor
            .cells
            .iter()
            .filter(|c| c.kind.walkable() && !occupied.contains(&c.point))
            .map(|c| c.point)
            .collect();
        let mut reserved = branch
            .routes
            .values()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        for door in floor
            .cells
            .iter()
            .filter(|cell| cell.kind == FloorCellKind::Door)
        {
            reserved.insert(door.point);
            reserved.extend(DIRECTIONS.map(|side| offset(door.point, side, 1)));
        }
        Self {
            floor,
            entry: branch.entrance,
            open,
            reserved,
            contacts: branch
                .fixtures
                .iter()
                .map(|fixture| fixture.approach)
                .collect(),
            placements: Vec::new(),
        }
    }

    fn place(&mut self, kind: PostalAmenityKind, near: Point, seed: u64) {
        let mut candidates = self
            .floor
            .cells
            .iter()
            .flat_map(|c| {
                DIRECTIONS
                    .into_iter()
                    .enumerate()
                    .map(move |(facing, direction)| PostalAmenity {
                        at: c.point,
                        approach: offset(c.point, direction, 1),
                        facing: facing as u8,
                        kind,
                    })
            })
            .filter(|candidate| self.supports(*candidate))
            .collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|candidate| {
            let distance = near.x.abs_diff(candidate.at.x) + near.y.abs_diff(candidate.at.y);
            let style = self.floor.cell(candidate.at)
                != Some(FloorCellKind::Room(RoomKind::Storage))
                && kind == PostalAmenityKind::StaffCabinet;
            (
                style,
                distance / 2,
                sample(
                    seed,
                    FURNISHING ^ kind as u64,
                    candidate.at.x,
                    candidate.at.y,
                ),
                candidate.at,
                candidate.facing,
            )
        });
        let Some(chosen) = candidates
            .into_iter()
            .find(|candidate| self.keeps_circulation(*candidate))
        else {
            return;
        };
        self.reserved.extend(chosen.approaches());
        self.contacts.extend(chosen.approaches());
        for point in chosen.occupied() {
            self.open.remove(&point);
        }
        self.placements.push(chosen);
    }

    fn supports(&self, candidate: PostalAmenity) -> bool {
        let in_room = |at| matches!(self.floor.cell(at), Some(FloorCellKind::Room(room)) if candidate.kind.allows(room));
        if !candidate
            .approaches()
            .all(|at| self.open.contains(&at) && in_room(at))
            || self
                .placements
                .iter()
                .any(|existing| existing.at == candidate.at)
        {
            return false;
        }
        let front = DIRECTIONS[usize::from(candidate.facing) & 3];
        let wall = |at| self.floor.cell(at) == Some(FloorCellKind::Wall);
        if candidate.kind.role().is_some() {
            candidate
                .approaches()
                .all(|at| !self.contacts.contains(&at))
                && candidate.occupied().all(|at| {
                    in_room(at)
                        && self.open.contains(&at)
                        && !self.reserved.contains(&at)
                        && wall(offset(at, front, -1))
                })
        } else {
            // Use the opaque partition between rooms. Exterior walls can carry windows.
            wall(candidate.at)
                && matches!(
                    self.floor.cell(offset(candidate.at, front, -1)),
                    Some(FloorCellKind::Room(_))
                )
        }
    }

    fn keeps_circulation(&self, candidate: PostalAmenity) -> bool {
        let extra = candidate.occupied().collect::<Vec<_>>();
        if extra.is_empty() {
            return true;
        }
        // A fitting must preserve access even to the corners and bathroom beyond the signed service routes.
        let mut visited = BTreeSet::from([self.entry]);
        let mut frontier = VecDeque::from([self.entry]);
        while let Some(point) = frontier.pop_front() {
            for direction in DIRECTIONS {
                let step = offset(point, direction, 1);
                if self.open.contains(&step)
                    && !extra.contains(&step)
                    && self.floor.edge_between(point, step).is_none()
                    && visited.insert(step)
                {
                    frontier.push_back(step);
                }
            }
        }
        visited.len() + extra.len() == self.open.len()
    }
}
