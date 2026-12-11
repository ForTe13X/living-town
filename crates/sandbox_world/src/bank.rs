//! Finite counter service in a registered bank branch.
use crate::WorldSource;
use serde::{Deserialize, Serialize};
use worldgen::{Point, PropSlot, regional::BankBranch, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BankCustomer {
    Player,
    Resident(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BankPhase {
    Idle,
    Requested,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct BankService {
    pub counter: StoreyPosition,
    pub staff: StoreyPosition,
    pub customer_side: StoreyPosition,
    pub teller: u64,
    pub customer: Option<BankCustomer>,
    pub phase: BankPhase,
    pub completed: u32,
    pub has_rolls: bool,
}

pub(crate) fn branch(world: &WorldSource, id: Point) -> Option<&BankBranch> {
    match world {
        WorldSource::Region(r) => r.bank_branch(id),
        _ => None,
    }
}

impl crate::Sandbox {
    pub(crate) fn bank_queue_blocks(&self, from: Point, to: Point) -> bool {
        if self.player_level() != 0 {
            return false;
        }
        self.active_building_plan()
            .filter(|b| b.kind == worldgen::BuildingKind::Civic)
            .and_then(|b| branch(self.worldgen(), b.id))
            .is_some_and(|b| b.queue_blocks(from, to))
    }
}

/// The blank forms and the teller drawer have separate physical counter segments.
pub fn slip_counter(b: &BankBranch) -> PropSlot {
    *b.counter_run
        .iter()
        .find(|s| s.point != b.teller.point)
        .expect("registered forms counter")
}
