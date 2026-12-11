//! Signed worker movement and the small saved cursor for an active batch.
use super::*;

const PICKUP_TICKS: u64 = 2;
const HANDOFF_TICKS: u64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GroceryHandlingPhase {
    Pickup,
    Carrying,
    Waiting,
    Handoff,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CompoundGroceryHandlerPose {
    pub id: u64,
    pub kind: CompoundGroceryTransferKind,
    pub source: Point,
    pub destination: Point,
    pub at: Point,
    pub next: Point,
    /// North, east, south, west.
    pub facing: u8,
    pub phase: GroceryHandlingPhase,
    /// Completed ticks of the current pickup or handoff pose.
    pub phase_elapsed: u8,
    pub cargo: u16,
    pub walked_metres: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GroceryRoutes {
    reserve: Vec<Point>,
    sales: Vec<Point>,
    pub(super) sales_door: Point,
    pub(super) rear_door: Point,
}

impl GroceryRoutes {
    pub(super) fn new(plan: &CompoundGrocery) -> Self {
        Self {
            reserve: plan.reserve_route.clone(),
            sales: plan.replenishment_route.clone(),
            sales_door: plan.sales_door,
            rear_door: plan.rear_door,
        }
    }

    pub(super) fn route(&self, kind: CompoundGroceryTransferKind) -> &[Point] {
        match kind {
            CompoundGroceryTransferKind::ToReserve => &self.reserve,
            CompoundGroceryTransferKind::ToSales => &self.sales,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GroceryTrip {
    elapsed: u64,
    pub(super) waiting: bool,
}

pub(super) struct WorkerMovement {
    pub at: Point,
    pub next: Point,
    pub facing: u8,
    pub phase: GroceryHandlingPhase,
    pub phase_elapsed: u8,
    pub walked_metres: u32,
}

impl GroceryTrip {
    pub(super) fn at_elapsed(elapsed: u64, waiting: bool) -> Self {
        Self { elapsed, waiting }
    }

    fn walk_end(route: &[Point]) -> u64 {
        PICKUP_TICKS + (route.len() - 1) as u64
    }

    pub(super) fn duration(route: &[Point]) -> u64 {
        Self::walk_end(route) + HANDOFF_TICKS
    }

    pub(super) fn advance(&mut self, route: &[Point]) -> bool {
        if !self.waiting {
            self.elapsed += 1;
        }
        self.elapsed == Self::duration(route)
    }

    pub(super) fn intended(self, route: &[Point]) -> (Point, Point) {
        let end = route.len() - 1;
        let walked = (self.elapsed.saturating_sub(PICKUP_TICKS) as usize).min(end);
        let next = walked + usize::from(self.elapsed >= PICKUP_TICKS && walked < end);
        (route[walked], route[next])
    }

    pub(super) fn occupies(self, route: &[Point], point: Point) -> bool {
        let (at, next) = self.intended(route);
        point == at || (!self.waiting && point == next)
    }

    pub(super) fn valid(
        self,
        route: &[Point],
        transfer: CompoundGroceryTransfer,
        clock: u64,
        player: Option<Point>,
    ) -> bool {
        let duration = Self::duration(route);
        if self.elapsed >= duration || self.elapsed > clock - transfer.started {
            return false;
        }
        let (at, next) = self.intended(route);
        (!self.waiting || at != next)
            && player.is_none_or(|point| !self.occupies(route, point))
            && transfer.due
                == clock.saturating_add(duration - self.elapsed + u64::from(self.waiting))
    }

    pub(super) fn pose(
        self,
        id: u64,
        route: &[Point],
        source: Point,
        destination: Point,
        transfer: CompoundGroceryTransfer,
    ) -> CompoundGroceryHandlerPose {
        let WorkerMovement {
            at,
            next,
            facing,
            phase,
            phase_elapsed,
            walked_metres,
        } = self.movement(route, source, destination);
        CompoundGroceryHandlerPose {
            id,
            kind: transfer.kind,
            source,
            destination,
            at,
            next,
            facing,
            phase,
            phase_elapsed,
            cargo: transfer.quantity,
            walked_metres,
        }
    }

    pub(super) fn movement(
        self,
        route: &[Point],
        source: Point,
        destination: Point,
    ) -> WorkerMovement {
        let (at, next) = self.intended(route);
        let walk_end = Self::walk_end(route);
        let (phase, facing, phase_elapsed) = if self.elapsed < PICKUP_TICKS {
            (
                GroceryHandlingPhase::Pickup,
                facing(at, source),
                self.elapsed as u8,
            )
        } else if self.elapsed >= walk_end {
            (
                GroceryHandlingPhase::Handoff,
                facing(at, destination),
                (self.elapsed - walk_end) as u8,
            )
        } else {
            let phase = if self.waiting {
                GroceryHandlingPhase::Waiting
            } else {
                GroceryHandlingPhase::Carrying
            };
            (phase, facing(at, next), 0)
        };
        WorkerMovement {
            at,
            next: if self.waiting { at } else { next },
            facing,
            phase,
            phase_elapsed,
            walked_metres: (self.elapsed.min(walk_end).saturating_sub(PICKUP_TICKS)) as u32,
        }
    }
}

fn facing(from: Point, to: Point) -> u8 {
    match (to.x - from.x, to.y - from.y) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!("cardinal signed grocery contact"),
    }
}
