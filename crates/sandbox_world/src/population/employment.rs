//! Issue starter goods, wallets, jobs and shifts to new households once.
use super::{District, FxHashSet};
use crate::{Sandbox, agents, economy, households};
use worldgen::Point;

impl District {
    pub(super) fn employ(
        &self,
        world: &mut Sandbox,
        first: usize,
        mut indexed_doors: FxHashSet<Point>,
    ) {
        let Self {
            parks,
            third_places,
            groceries,
            ..
        } = self;
        let homes: Vec<_> = world.households.households[first..]
            .iter()
            .map(|h| h.building)
            .filter(|&site| indexed_doors.insert(site))
            .collect();
        for site in homes {
            world.publish_home(site);
        }
        let entertainment_venues = &world.routines.venues.entertainment_venues;
        let diners = &world.routines.venues.diners;
        type ChainSeed = (
            agents::AgentId,
            Point,
            Option<Point>,
            Option<Point>,
            Option<economy::FacilityRole>,
        );
        let mut chain_seeds: Vec<ChainSeed> = Vec::new();
        let jobs = self.recruit(world, first);
        let mut home_toiletry_sites: Vec<Point> = Vec::new();
        let mut member_wallets: Vec<(u64, i64)> = Vec::new();
        for h in &world.households.households[first..] {
            world.economy.waste.register_bin(h.home, h.building, 24);
            let fridge = h
                .members
                .first()
                .is_some_and(|m| world.has_home_fridge(m.agent));
            for &(item, qty, refrig) in &households::STARTER_PANTRY_ITEMS {
                world
                    .economy
                    .spoilage
                    .seed_site_item(h.home.point, item, qty, refrig && fridge);
            }
            home_toiletry_sites.push(h.home.point);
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
                let job = jobs.get(&m.agent);
                let workplace = job.map(|j| j.site);
                let role = job.map(|j| j.role);
                if let Some(site) = workplace {
                    world
                        .economy
                        .production
                        .assign_worker(site, m.agent, Some(h.id));
                }
                chain_seeds.push((m.agent, own_home, workplace, third, role));
            }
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
        let clock = world.world_clock();
        for (agent, home_pt, day_dest, third_pt, role_opt) in chain_seeds {
            let wage = role_opt.map_or(0, |role| role.hourly_wage_cents());
            let _ = world
                .households
                .assign_member_job(agent, day_dest, role_opt, wage);
            world.init_seeded_daily_chain(agent, home_pt, day_dest);
            if let Some(st) = world.routines.agents.get_mut(&agent) {
                st.third_place = third_pt;
                st.accept_post(agent, role_opt, clock);
            }
        }
    }
}
