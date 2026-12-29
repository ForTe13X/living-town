use super::*;
use crate::{
    Sandbox, WorldSource,
    routines::{employment, stops::VenueStops},
};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn full_rosters_leave_the_landing_and_all_other_controls_reachable() {
    for seed in [42, 99173, 573114] {
        let w = Sandbox::new_region_version(seed, worldgen::PCG_V3_REGION_GENERATOR_VERSION)
            .expect("town");
        let WorldSource::Region(r) = w.worldgen() else {
            unreachable!()
        };
        let mut roles = BTreeSet::new();
        let mut levels = BTreeSet::new();
        let mut shifted = BTreeSet::new();
        let (mut checked, mut machines, mut sides) = (0, 0, 0);
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            let Some(fx) = r.shared_town_interior(b.id) else {
                continue;
            };
            let Some(role) = w.town_tenant(&fx) else {
                continue;
            };
            let goal = employment::duty(role);
            let callers = VenueStops::survey(&w, fx.door, None);
            let staff = VenueStops::survey(&w, fx.door, Some(goal));
            let mut by_floor = BTreeMap::<i8, Vec<Point>>::new();
            let mut claims = BTreeSet::new();
            for post in &staff.positions {
                let at = post.fixture;
                let side = post.at.point;
                let service = TownService::at(&fx, at).expect("installed post");
                assert_eq!(post.kind, service.kind);
                assert!(VenueStops::preferred(goal).contains(&post.kind));
                assert!(
                    callers
                        .positions
                        .iter()
                        .any(|p| p.kind == post.kind && p.fixture == at && p.at == at)
                );
                assert!(claims.insert(at));
                assert_eq!(post.at.level, at.level);
                assert!(w.touches_service(post.at, at, fx.door));
                let floor = fx.floor(at.level).expect("installed floor");
                assert_ne!(side, fx.landing(at.level));
                assert_ne!(side, fx.stair_tile);
                assert!(
                    floor
                        .openings
                        .iter()
                        .all(|o| side != o.inside && side != o.outside)
                );
                if service.is_machine() {
                    machines += 1;
                    assert_eq!(post.at, post.fixture);
                }
                if post.at != at {
                    assert!(fx.allows_step(at.level, side, at.point));
                    assert!(floor.fitting_at(side).is_none());
                    sides += 1;
                    shifted.insert(role as u8);
                }
                by_floor.entry(at.level).or_default().push(side);
                roles.insert(role as u8);
                levels.insert(at.level);
                checked += 1;
            }
            for (level, busy) in by_floor {
                positions::check_routes(&fx, level, &busy);
            }
            if checked >= 550
                && machines > 0
                && roles.len() >= 7
                && shifted.len() >= 3
                && levels.len() > 1
            {
                break;
            }
        }
        eprintln!(
            "{seed}: {checked} posts, {machines} machine controls, {sides} alternate sides for {} of {} roles on {levels:?}",
            shifted.len(),
            roles.len()
        );
        assert!(sides > 0 && machines > 0 && roles.len() >= 7 && shifted.len() >= 3);
        assert!(levels.contains(&0) && levels.len() > 1);
    }
}

#[test]
fn ordinary_workdays_keep_the_claim_on_the_post_and_pay_the_worker_at_its_side() {
    use crate::{economy::accounts::AccountId, routines::atomic::AtomicKind};
    let mut trades = BTreeSet::new();
    for seed in [99173, 573114, 42] {
        let mut w = Sandbox::new_region_version(seed, worldgen::PCG_V3_REGION_GENERATOR_VERSION)
            .expect("town");
        w.populate_regional_living_world(240);
        let workers = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter())
            .filter(|m| m.workplace.is_some())
            .map(|m| (m.agent, w.agent_position(m.agent)))
            .collect::<Vec<_>>();
        let (job, start) = (0..36)
            .find_map(|_| {
                w.step_living_world(10);
                workers
                    .iter()
                    .filter_map(|&(id, start)| {
                        let job = w.agent_work_session(id)?;
                        let here = w.agent_position(id);
                        if start == here || here == job.post || job.remaining_ticks < 5 {
                            return None;
                        }
                        let (_, fx) = w.resolve_non_grid_at(job.site)?;
                        if fx.door != job.site
                            || !fx.allows_step(here.level, here.point, job.post.point)
                        {
                            return None;
                        }
                        Some((job, start))
                    })
                    .min_by_key(|(j, _)| (trades.contains(&(j.role as u8)), j.worker.0))
            })
            .expect("an ordinary arrival at the side of a working post");
        let id = job.worker;
        let at = w.agent_position(id);
        let (binding, ad) = w.agent_fixture_binding(id).expect("live surface");
        let key = ad.id;
        assert_eq!((ad.at, binding.at), (job.post, job.post));
        assert_eq!(binding.activity, AtomicKind::WorkShift);
        assert_eq!(w.work_session_at(job.site, job.post), Some(job));
        assert_eq!(w.work_session_at(job.site, at), None);
        let payee = AccountId::for_agent(w.economy_agent_id(id));
        let cash = w.economy.accounts.balance(payee);
        let save = w.to_binary().expect("save occupied post");
        let mut loaded = w
            .restore_matching_binary(&save)
            .expect("live shift after reload");
        assert_eq!(loaded.agent_work_session(id), Some(job));
        assert_eq!(loaded.agent_position(id), at);
        assert!(
            loaded
                .ai_affordances()
                .get(key)
                .expect("claimed working surface")
                .claimed_by
                .contains(&id)
        );
        for _ in 1..job.remaining_ticks {
            loaded.advance_inhabitants();
            loaded.step_agent_routine_tick(id);
        }
        assert_eq!(
            loaded
                .agent_work_session(id)
                .expect("last minute of work")
                .remaining_ticks,
            1
        );
        assert_eq!(loaded.economy.accounts.balance(payee), cash);
        loaded.advance_inhabitants();
        loaded.step_agent_routine_tick(id);
        assert!(loaded.agent_work_session(id).is_none());
        assert_eq!(
            loaded.economy.accounts.balance(payee),
            cash + job.wage_cents
        );
        assert!(
            !loaded
                .ai_affordances()
                .get(key)
                .expect("released working surface")
                .claimed_by
                .contains(&id)
        );
        // A vacant control is in reach from the aisle as well, but only
        // the reserved side is a valid place for a scheduled hour.
        assert!(w.abort_agent_atomic(id, true));
        let point = job.post.point;
        assert!(w.step_toward_fixture(id, job.post));
        assert_eq!(w.agent_position(id).point, point);
        assert!(w.start_agent_atomic(id, AtomicKind::WorkShift).is_err());
        assert_eq!(w.economy.accounts.balance(payee), cash);
        assert!(w.step_toward_fixture(id, at));
        assert!(w.start_agent_atomic(id, AtomicKind::WorkShift).is_ok());
        assert_eq!(
            w.agent_work_session(id)
                .expect("working from assigned side")
                .post,
            job.post
        );
        trades.insert(job.role as u8);
        eprintln!(
            "{seed} {:?} from {start:?} worked at {at:?} on {:?}, {} cents",
            job.role, job.post, job.wage_cents
        );
    }
    assert!(trades.len() >= 2);
}
