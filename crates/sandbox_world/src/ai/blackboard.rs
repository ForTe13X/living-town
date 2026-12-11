//! Per-site and district `Blackboard` job board for workplace & civic tasks.

#![warn(clippy::unwrap_used)]

use crate::agents::AgentId;
use crate::stock::ItemKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlackboardJobKind {
    UnloadVan,
    RestockShelf,
    ChangeLinen,
    TreatPatient,
    KilnFire,
    DeliverMail,
    RunLaundry,
    EmptyLitterBin,
    RepairRelay,
}

impl BlackboardJobKind {
    pub const ALL: [Self; 9] = [
        Self::UnloadVan,
        Self::RestockShelf,
        Self::ChangeLinen,
        Self::TreatPatient,
        Self::KilnFire,
        Self::DeliverMail,
        Self::RunLaundry,
        Self::EmptyLitterBin,
        Self::RepairRelay,
    ];

    pub const fn default_priority(self) -> u16 {
        match self {
            Self::TreatPatient => 95,
            Self::RepairRelay => 85,
            Self::UnloadVan => 80,
            Self::RestockShelf => 70,
            Self::KilnFire => 65,
            Self::DeliverMail => 65,
            Self::ChangeLinen => 60,
            Self::RunLaundry => 55,
            Self::EmptyLitterBin => 50,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TicketStatus {
    Open,
    Claimed(AgentId),
    InProgress(AgentId),
    Completed,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobTicket {
    pub id: u64,
    pub site: Point,
    pub district: Point,
    pub kind: BlackboardJobKind,
    pub target: StoreyPosition,
    pub item: Option<ItemKind>,
    pub priority: u16,
    pub created_tick: u64,
    pub expires_tick: u64,
    pub status: TicketStatus,
}

#[derive(Clone, Debug, Default)]
pub struct Blackboard {
    next_id: u64,
    tickets: BTreeMap<u64, JobTicket>,
}

impl Blackboard {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn post_ticket(
        &mut self,
        site: Point,
        district: Point,
        kind: BlackboardJobKind,
        target: StoreyPosition,
        item: Option<ItemKind>,
        priority: Option<u16>,
        now: u64,
        ttl_ticks: u64,
    ) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        self.tickets.insert(
            id,
            JobTicket {
                id,
                site,
                district,
                kind,
                target,
                item,
                priority: priority.unwrap_or_else(|| kind.default_priority()),
                created_tick: now,
                expires_tick: now.saturating_add(ttl_ticks.max(1)),
                status: TicketStatus::Open,
            },
        );
        id
    }

    pub fn get(&self, id: u64) -> Option<&JobTicket> {
        self.tickets.get(&id)
    }

    pub fn claim_best_for_site(
        &mut self,
        agent: AgentId,
        site: Option<Point>,
        now: u64,
    ) -> Option<JobTicket> {
        let best_id = self
            .tickets
            .values()
            .filter(|t| {
                t.status == TicketStatus::Open
                    && t.expires_tick > now
                    && site.is_none_or(|s| t.site == s || t.district == s)
            })
            .max_by_key(|t| {
                (
                    t.priority,
                    std::cmp::Reverse(t.created_tick),
                    std::cmp::Reverse(t.id),
                )
            })
            .map(|t| t.id)?;
        let ticket = self.tickets.get_mut(&best_id)?;
        ticket.status = TicketStatus::Claimed(agent);
        Some(*ticket)
    }

    pub fn mark_in_progress(&mut self, id: u64, agent: AgentId) -> bool {
        let Some(t) = self.tickets.get_mut(&id) else {
            return false;
        };
        if matches!(t.status, TicketStatus::Open)
            || matches!(t.status, TicketStatus::Claimed(a) if a == agent)
        {
            t.status = TicketStatus::InProgress(agent);
            true
        } else {
            false
        }
    }

    pub fn complete_ticket(&mut self, id: u64, agent: AgentId) -> bool {
        let Some(t) = self.tickets.get_mut(&id) else {
            return false;
        };
        if matches!(
            t.status,
            TicketStatus::Claimed(a) | TicketStatus::InProgress(a) if a == agent
        ) {
            t.status = TicketStatus::Completed;
            true
        } else {
            false
        }
    }

    pub fn release_agent_tickets(&mut self, agent: AgentId) {
        for t in self.tickets.values_mut() {
            if matches!(
                t.status,
                TicketStatus::Claimed(a) | TicketStatus::InProgress(a) if a == agent
            ) {
                t.status = TicketStatus::Open;
            }
        }
    }

    pub fn expire_stale(&mut self, now: u64) -> usize {
        let mut expired = 0usize;
        for t in self.tickets.values_mut() {
            if matches!(t.status, TicketStatus::Open | TicketStatus::Claimed(_))
                && t.expires_tick <= now
            {
                t.status = TicketStatus::Expired;
                expired += 1;
            }
        }
        // Keep bounded history by pruning completed/expired tickets older than 1440 ticks.
        self.tickets.retain(|_, t| {
            !matches!(t.status, TicketStatus::Completed | TicketStatus::Expired)
                || now.saturating_sub(t.expires_tick) < 1_440
        });
        expired
    }

    pub fn open_count(&self) -> usize {
        self.tickets
            .values()
            .filter(|t| t.status == TicketStatus::Open)
            .count()
    }

    pub(crate) fn snapshot_parts(&self) -> (u64, Vec<JobTicket>) {
        (self.next_id, self.tickets.values().copied().collect())
    }

    pub(crate) fn restore_parts(&mut self, next_id: u64, list: Vec<JobTicket>) {
        self.next_id = next_id;
        self.tickets.clear();
        for t in list {
            self.tickets.insert(t.id, t);
        }
    }
}
