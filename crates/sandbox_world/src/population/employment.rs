//! Issue starter goods, wallets, jobs and shifts to new households once.
use super::{District, FxHashSet};
use crate::{Sandbox, agents, clock, economy, households};
use worldgen::Point;

impl District {
    pub(super) fn employ(
        &self,
        world: &mut Sandbox,
        first: usize,
        mut indexed_doors: FxHashSet<Point>,
    ) {
        let Self {
            workplaces,
            parks,
            third_places,
            groceries,
            ..
        } = self;
        let entertainment_venues = &world.routines.venues.entertainment_venues;
        let diners = &world.routines.venues.diners;
        type ChainSeed = (
            agents::AgentId,
            Point,
            Option<Point>,
            Option<Point>,
            Option<economy::FacilityRole>,
        );
        type JobAssignment = (
            agents::AgentId,
            Option<Point>,
            Option<economy::FacilityRole>,
            i64,
        );
        let mut chain_seeds: Vec<ChainSeed> = Vec::new();
        let mut job_assignments: Vec<JobAssignment> = Vec::new();
        let mut home_toiletry_sites: Vec<Point> = Vec::new();
        let mut member_wallets: Vec<(u64, i64)> = Vec::new();
        let mut home_buildings_to_index: Vec<Point> = Vec::new();
        let mut remaining_priority_sites: Vec<(Point, economy::FacilityRole)> = groceries
            .iter()
            .map(|&p| (p, economy::FacilityRole::Grocery))
            .chain(
                world
                    .routines
                    .venues
                    .clinics
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::Clinic)),
            )
            .chain(
                world
                    .routines
                    .venues
                    .sanitation_depots
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::SanitationDepot)),
            )
            .chain(
                world
                    .routines
                    .venues
                    .utility_plants
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::UtilityPlant)),
            )
            .chain(
                world
                    .routines
                    .venues
                    .clothing_shops
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::ClothingShop)),
            )
            .chain(
                world
                    .routines
                    .venues
                    .schools
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::School)),
            )
            .chain(
                world
                    .routines
                    .venues
                    .libraries
                    .iter()
                    .take(1)
                    .map(|&p| (p, economy::FacilityRole::Library)),
            )
            .collect();
        // Job hints on new households are provisional. Subtract only
        // the existing roster when opening the next group of homes.
        let mut vacancies: rustc_hash::FxHashMap<Point, u8> = self
            .employers
            .iter()
            .map(|e| {
                (
                    e.site,
                    world.economy.venue_demand.staffing_target(e.site, e.role),
                )
            })
            .collect();
        let mut staffed = FxHashSet::default();
        for site in world.households.households[..first]
            .iter()
            .flat_map(|h| h.members.iter().filter_map(|m| m.workplace))
        {
            if let Some(open) = vacancies.get_mut(&site) {
                *open = open.saturating_sub(1);
            }
            staffed.insert(site);
        }
        remaining_priority_sites
            .retain(|(site, _)| !staffed.contains(site) && vacancies.contains_key(site));
        // Use the local participation estimate to keep a hiring reserve.

        let target_lfp = match (self.priors.as_ref(), self.budget) {
            (Some(p), Some(b)) => {
                ((p.survey_labor_participation_01 * 0.70 + b.target_labor_participation_01 * 0.30)
                    .clamp(0.70, 0.88)) as f64
            }
            (Some(p), None) => f64::from(p.survey_labor_participation_01.clamp(0.70, 0.88)),
            (None, Some(b)) => f64::from(b.target_labor_participation_01.clamp(0.70, 0.88)),
            (None, None) => 0.875,
        };
        let mut adult_seen_count = 0usize;
        let mut adult_employed_count = 0usize;
        for h in &world.households.households[first..] {
            world.economy.waste.register_bin(h.home, h.building, 24);
            for &(item, qty, refrig) in &households::STARTER_PANTRY_ITEMS {
                world
                    .economy
                    .spoilage
                    .seed_site_item(h.home.point, item, qty, refrig);
            }
            home_toiletry_sites.push(h.home.point);
            if home_buildings_to_index.len() < 128 && !home_buildings_to_index.contains(&h.building)
            {
                home_buildings_to_index.push(h.building);
            }
            households::seed_household_starter_items(&mut world.agents, h);
            let demo = world.households.demographics.get(&h.id);
            let third = demo
                .and_then(|d| d.third_places.first().copied())
                .or_else(|| {
                    entertainment_venues
                        .iter()
                        .chain(diners.iter())
                        .chain(parks.iter())
                        .chain(third_places.iter())
                        .chain(groceries.iter())
                        .copied()
                        .min_by_key(|&p| {
                            p.x.abs_diff(h.home.point.x) + p.y.abs_diff(h.home.point.y)
                        })
                });
            for (m_idx, m) in h.members.iter().enumerate() {
                let start_wallet = match m.bracket {
                    households::AgeBracket::Youth => 2_000,
                    households::AgeBracket::Adult => 6_000,
                    households::AgeBracket::Retiree => 8_000,
                };
                member_wallets.push((m.stable_id.max(1), start_wallet));
                let own_home = h.slot_for_member(m_idx).point;
                match m.bracket {
                    households::AgeBracket::Youth | households::AgeBracket::Retiree => {
                        job_assignments.push((m.agent, None, None, 0));
                        chain_seeds.push((m.agent, own_home, None, third, None));
                    }
                    households::AgeBracket::Adult => {
                        adult_seen_count += 1;
                        let distance = |w: Point| {
                            w.x.abs_diff(own_home.x)
                                .saturating_add(w.y.abs_diff(own_home.y))
                        };
                        // One first shift per reachable essential service before
                        // filling additional positions at an existing employer.
                        // Remote vacancies must not consume a local hiring reserve.
                        let local_priority_pos = remaining_priority_sites
                            .iter()
                            .enumerate()
                            .filter(|(_, (p, _))| distance(*p) <= 220)
                            .min_by_key(|(_, (p, _))| (distance(*p), *p))
                            .map(|(i, _)| i);
                        let target_employed_so_far =
                            ((adult_seen_count as f64) * target_lfp).round() as usize;
                        let defer_to_hiring_pool = local_priority_pos.is_none()
                            && adult_employed_count >= target_employed_so_far;
                        if defer_to_hiring_pool {
                            job_assignments.push((m.agent, None, None, 0));
                            chain_seeds.push((m.agent, own_home, None, third, None));
                        } else {
                            let (assigned_wp, assigned_role) = if let Some(pos) = local_priority_pos
                            {
                                let (p, r) = remaining_priority_sites.remove(pos);
                                (Some(p), Some(r))
                            } else {
                                let available = |w: &Point| {
                                    distance(*w) <= 220
                                        && vacancies.get(w).is_some_and(|&left| left > 0)
                                };
                                let wp_opt = m.workplace.filter(available).or_else(|| {
                                    workplaces
                                        .iter()
                                        .copied()
                                        .filter(available)
                                        .min_by_key(|&site| (distance(site), site))
                                });
                                let role_opt = wp_opt
                                    .and_then(|wp| world.routines.facility_roles.get(&wp).copied());
                                (wp_opt, role_opt)
                            };
                            if let Some(wp) = assigned_wp {
                                let left = vacancies.get_mut(&wp).expect("offered workplace");
                                *left -= 1;
                                adult_employed_count += 1;
                                world
                                    .economy
                                    .production
                                    .assign_worker(wp, m.agent, Some(h.id));
                            }
                            let wage = assigned_role.map_or(0, |r| r.hourly_wage_cents());
                            job_assignments.push((m.agent, assigned_wp, assigned_role, wage));
                            chain_seeds.push((
                                m.agent,
                                own_home,
                                assigned_wp,
                                third,
                                assigned_role,
                            ));
                        }
                    }
                }
            }
        }
        for (agent, wp, role, wage) in job_assignments {
            let _ = world.households.assign_member_job(agent, wp, role, wage);
        }
        for hp in home_toiletry_sites {
            world.seed_venue_toiletry_stock(
                hp,
                households::STARTER_HOME_TOILET_PAPER_ROLLS,
                households::STARTER_HOME_SOAP_USES,
            );
        }
        for (sid, wallet_cents) in member_wallets {
            world.ensure_agent_wallet(sid, wallet_cents);
        }
        for hb in home_buildings_to_index {
            if !indexed_doors.insert(hb) {
                continue;
            }
            if let Some((_, fx)) = world.resolve_non_grid_at(hb) {
                world.index_town_fixtures(&fx);
            } else {
                world.index_building_affordances(hb);
            }
        }
        for (agent, home_pt, day_dest, third_pt, role_opt) in chain_seeds {
            world.init_seeded_daily_chain(agent, home_pt, day_dest);
            if let Some(st) = world.routines.agents.get_mut(&agent) {
                st.third_place = third_pt;

                // Keep short daylight opening hours aligned with shifts.
                if let (Some(chain), Some(role)) = (st.chain.as_mut(), role_opt) {
                    let (open_m, close_m) = role.open_hours();
                    if close_m <= 22 * 60 && open_m >= 6 * 60 {
                        chain.shift = if (u64::from(agent.0) & 1) == 0 {
                            clock::ShiftTemplate::Day
                        } else {
                            clock::ShiftTemplate::Early
                        };
                        chain.alarm_minute = chain.shift.wake_minute();
                        chain.bedtime_minute = chain.shift.bedtime_minute();
                        st.alarm_minute = Some(chain.alarm_minute);
                    }
                }
            }
        }
    }
}
