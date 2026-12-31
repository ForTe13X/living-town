//! Choose an actual place to wash a garment before setting out. A basin in
//! leased space is a domestic service even above a paid laundry counter.
use super::*;
use crate::agents::ApparelWearState;
use crate::ai::affordances::AdvertisedAffordance;
use attendance::FixtureTraffic;

#[derive(Clone, Copy)]
pub(super) struct Stop {
    pub site: Point,
    pub stand: StoreyPosition,
    pub fixture: StoreyPosition,
    pub service: u64,
}

fn distance(a: StoreyPosition, b: StoreyPosition) -> u32 {
    a.point
        .x
        .abs_diff(b.point.x)
        .saturating_add(a.point.y.abs_diff(b.point.y))
        .saturating_add(5 * u32::from(a.level.abs_diff(b.level)))
}

/// Different tolerances spread an initially clean population over a range of
/// soiling. Wear still follows the actual time spent working, asleep or in rain.
pub(super) fn due(wear: ApparelWearState, traits: Traits) -> bool {
    let tolerance = (100.0 - f32::from(traits.health_conscious)) * 0.001;
    wear.soil_01 >= ApparelWearState::LAUNDRY_SOIL_THRESHOLD + tolerance
}

impl Sandbox {
    pub(super) fn may_wash_garment(&self, id: AgentId, from: StoreyPosition, site: Point) -> bool {
        self.household_of(id)
            .is_some_and(|home| home.building == site)
            && self.resident_at_home(id, from)
            && self
                .agents
                .apparel_of(id)
                .washable(self.agents.conditions_of(id))
    }

    pub(super) fn garment_stop(
        &mut self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        traffic: &FixtureTraffic,
        blocked: impl Fn(Point) -> bool,
    ) -> Option<Stop> {
        let here = self.agent_position(id);
        let home = self.household_of(id)?.home;
        let now = self.inhabitant_tick();
        // A counter and an upstairs flat can share a front door. Rank by
        // distance only when setting out. Keep the actual stop through turns,
        // stair landings and reloads as long as it still offers the service.
        let previous = self
            .agent_routine(id)
            .filter(|r| r.active_goal == Some(AiGoal::DoLaundry))
            .and_then(|r| r.active_venue_target);
        let destination = self.routines.journeys.get(&id).map(|j| j.destination);
        let continuing =
            |site, stand| previous == Some(site) && destination.is_none_or(|d| d == stand);
        // A neighbour's claim outlives their scheduled wash by the recovery
        // margin. Discount it only while walking to an existing stop. Both
        // starting a trip and using the fitting require actual availability.
        let free = |world: &Sandbox, ad: &AdvertisedAffordance, site, stand| {
            let check_at = if here != stand && continuing(site, stand) {
                now.saturating_add(u64::from(distance(here, stand)))
                    .saturating_add(SERVICE_CLAIM_GRACE_TICKS)
            } else {
                now
            };
            world.ai_affordances().available(ad, check_at, Some(id))
                && traffic.can_approach(ad, id, check_at)
                && (!ad.requires_power || world.building_has_power(ad.building))
        };
        let mut fitted = false;
        let domestic = if self.building_has_water(circuit.home_building) {
            self.home_services(id, AffordanceKind::Vanity)
                .filter_map(|ad| {
                    let stand = self.home_side(id, ad)?;
                    fitted = true;
                    free(self, ad, home.point, stand).then_some(Stop {
                        site: home.point,
                        stand,
                        fixture: ad.at,
                        service: ad.id,
                    })
                })
                .min_by_key(|s| {
                    (
                        !continuing(s.site, s.stand),
                        distance(here, s.stand),
                        s.service,
                    )
                })
        } else {
            None
        };
        // Someone using the shared basin is a reason to defer the chore.
        // A resident already out can still drop clothes off on the way.
        if domestic.is_some_and(|s| continuing(s.site, s.stand)) {
            return domestic;
        }
        let mut counter = || {
            let site = circuit.laundromat_slot?;
            if blocked(site)
                || !self.is_venue_open_and_staffed(site, self.world_clock().minute_of_day)
                || !self.building_has_power(site)
                || !self.building_has_water(site)
            {
                return None;
            }
            let post = self.venue_post(id, site, AiGoal::DoLaundry)?;
            if !continuing(site, post.at)
                && (distance(here, post.at) > 80
                    || fitted
                        && (self.resident_at_home(id, here)
                            || distance(here, post.at).saturating_add(8)
                                >= distance(here, domestic.map_or(home, |s| s.stand))))
            {
                return None;
            }
            let ad = self.ai_affordances().at_position(post.fixture).find(|ad| {
                ad.building == site && ad.kind == post.kind && free(self, ad, site, post.at)
            })?;
            let price = player_parity::default_fixture_cost_cents(
                PlayerFixtureActionKind::LaundryWash,
                Some(FacilityRole::Laundromat),
            );
            self.resolve_payer_account(self.economy_agent_id(id), price)?;
            Some(Stop {
                site,
                stand: post.at,
                fixture: post.fixture,
                service: ad.id,
            })
        };
        counter().or(domestic)
    }

    pub(super) fn wash_at_stop(&mut self, id: AgentId, stop: Stop) -> bool {
        if self.agent_position(id) != stop.stand {
            return false;
        }
        let Some(p) =
            self.control_for_action(id, stop.fixture, PlayerFixtureActionKind::LaundryWash)
        else {
            return false;
        };
        if !self
            .ai_affordances()
            .get(stop.service)
            .is_some_and(|ad| ad.at == p.at && ad.building == p.building)
        {
            return false;
        }
        self.start_fixture_action(id, p).accepted
    }

    pub(super) fn note_laundry(&mut self, id: AgentId) {
        let now = self.inhabitant_tick();
        let st = self.routines.agents.entry(id).or_default();
        st.laundry_washes_completed = st.laundry_washes_completed.saturating_add(1);
        st.last_laundry_tick = now;
    }
}

#[cfg(test)]
mod tests;
