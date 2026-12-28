//! A paid visit is scoped to the guest, the venue entrance and the local
//! calendar day. Changing places, screens or floors reuses that admission.
use super::{AffordanceKind, AgentId, AtomicKind, LeisureActivity, Point, Sandbox};
use crate::economy::{EconomyError, spoilage::TICKS_PER_DAY};

/// The fixture determines what the visitor can actually do.
pub(super) fn seat_activity(service: AffordanceKind) -> Option<AtomicKind> {
    use AffordanceKind::*;
    match service {
        CinemaSeat => Some(AtomicKind::WatchShow),
        EntertainmentSeat | StageSeat | QuietLounge | ParkBench => Some(AtomicKind::SitQuietly),
        ArcadeCabinet => Some(AtomicKind::LeisureActivity(LeisureActivity::Gaming)),
        _ => None,
    }
}

impl Sandbox {
    /// Playback and paid powered services follow the same local supply and closure.
    pub fn venue_equipment_running(&self, site: Point) -> bool {
        !self.register_closed(site) && self.building_has_power(site)
    }

    pub(super) fn ticket_day(&self) -> u32 {
        let clock = self.world_clock();
        (clock
            .total_ticks
            .saturating_add(u64::from(clock.start_minute_of_day))
            / TICKS_PER_DAY) as u32
    }

    pub fn has_venue_ticket(&self, guest: AgentId, site: Point) -> bool {
        self.agent_routine(guest).is_some_and(|state| {
            state.last_admission_day == Some(self.ticket_day())
                && state.admitted_sites.contains(&site)
        })
    }

    /// Commit only after payment has succeeded. Both player-controlled
    /// visits and completed resident journeys settle through this path.
    pub(super) fn admit_guest(
        &mut self,
        guest: AgentId,
        site: Point,
        base: i64,
    ) -> Result<i64, EconomyError> {
        if self.register_closed(site) {
            return Err(EconomyError::InvalidAmount);
        }
        if self.has_venue_ticket(guest, site) {
            return Ok(0);
        }
        let day = self.ticket_day();
        let fee = self.record_entertainment_visit(site, self.economy_agent_id(guest), base)?;
        let state = self.routines.agents.entry(guest).or_default();
        if state.last_admission_day != Some(day) {
            state.admitted_sites.clear();
            state.last_admission_day = Some(day);
        }
        state.admitted_sites.push(site);
        state.entertainment_visits = state.entertainment_visits.saturating_add(1);
        Ok(fee)
    }
}
