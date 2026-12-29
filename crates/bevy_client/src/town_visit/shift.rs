//! Find a real first shift and enter from the public side of its door.
//! The observer never hires a worker, inserts stock, reserves a machine
//! or overrides a clock-in. The same clock keeps running after arrival.
use super::*;
use sandbox_world::{WORLD_TICK, WorldSource, agents::AgentId, routines::WorkSession};

fn live_posts(world: &Sandbox) -> impl Iterator<Item = WorkSession> + '_ {
    (0..world.agent_store().kinematics().len()).filter_map(|i| {
        let id = AgentId(i as u32);
        if id == world.active_protagonist_id() || world.household_of(id).is_none() {
            return None;
        }
        world
            .agent_work_session(id)
            .filter(|job| job.role.production_line().is_some())
    })
}

#[derive(Default, bevy::prelude::Resource)]
pub(crate) struct ShiftWatch {
    pub job: Option<WorkSession>,
    pub ended: bool,
}

pub(crate) fn subject(world: &Sandbox) -> Option<WorkSession> {
    let fx = world.active_non_grid_fixtures()?;
    let here = world.player();
    live_posts(world)
        .filter(|job| job.post.level == world.player_level() && job.site == fx.door)
        .min_by_key(|job| {
            let p = job.post.point;
            (p.x.abs_diff(here.x) + p.y.abs_diff(here.y), job.worker.0)
        })
}

pub(crate) fn observe_shift(world: &mut Sandbox) -> Result<(), String> {
    let handle = world.shared_worldgen();
    let WorldSource::Region(region) = handle.as_ref() else {
        return Err("Shift visits require a regional town".into());
    };
    if region.non_grid_towns().is_empty() {
        return Err("No town workshops on this atlas".into());
    }
    let mut attempted = std::collections::BTreeSet::new();
    // Sample the first clocks of duty. Missing a whole day of openings
    // is a discovery failure and must be visible to the caller.
    for minute in 0..=1440 {
        if minute > 0 {
            world.advance_time(WORLD_TICK);
        }
        let posts: Vec<_> = live_posts(world)
            .filter(|s| s.remaining_ticks >= s.total_ticks.saturating_sub(1))
            .collect();
        for job in posts {
            let at = job.post;
            if !attempted.insert((job.site, at)) {
                continue;
            }
            let Some(b) = region.active_town_building_at(at.point, world.pinned_legacy_building())
            else {
                continue;
            };
            let Some(fx) = region.shared_town_interior(b.id) else {
                continue;
            };
            let Some(floor) = fx.floor(at.level) else {
                continue;
            };
            if fx.door != job.site
                || floor.bench_use(at.point)
                    != Some(worldgen::regional::town_interior::BenchUse::Processing)
            {
                continue;
            }
            let full = |p: Point| {
                world.agent_store().kinematics().iter().any(|k| {
                    k.flags & sandbox_world::agents::FLAG_ALIVE != 0
                        && k.level == at.level
                        && p == Point::new(k.pos_x, k.pos_y)
                })
            };
            let mut places = fx
                .reachable_tiles(at.level)
                .filter(|&p| {
                    p != fx.door
                        && p != fx.entry
                        && p != fx.stair_tile
                        && p != at.point
                        && floor.fitting_at(p).is_none()
                })
                .filter_map(|p| {
                    let dist = p.x.abs_diff(at.point.x) + p.y.abs_diff(at.point.y);
                    if dist > 4 || full(p) {
                        return None;
                    }
                    let gap = b.interior_point_mm(p);
                    let bench = b.interior_point_mm(at.point);
                    if !floor.plate.clear_segment(gap, bench, 240)
                        || floor
                            .partitions
                            .iter()
                            .any(|wall| wall.expanded(165).crosses(gap, bench))
                        || floor
                            .core
                            .is_some_and(|c| c.bounds.expanded(165).crosses(gap, bench))
                    {
                        return None;
                    }
                    Some((dist.abs_diff(2), p))
                })
                .collect::<Vec<_>>();
            places.sort_unstable();
            if !places.is_empty()
                && super::arrive(world, &fx, b.id, at.level)
                && places.into_iter().any(|(_, p)| walk(world, p))
                && let Some(worker) = subject(world)
            {
                eprintln!(
                    "Observed {:?} worker {} at {:?} from {:?} after {minute} minutes",
                    worker.role,
                    worker.worker.0,
                    worker.post,
                    world.player()
                );
                return Ok(());
            }
        }
    }
    Err("No staffed production bench with a reachable viewing place opened today".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, build_ordinary_expedition};

    #[test]
    fn a_workday_observer_finds_an_employed_operator_and_witnesses_a_full_shift() {
        let mut trades = std::collections::BTreeSet::new();
        for seed in [42, 573114, 99173] {
            let args =
                format!("--region --visit town-shift --hour 7 --weather clear --seed {seed}");
            let opts = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let expedition = build_ordinary_expedition(&opts).unwrap();
            let job = subject(&expedition.world).expect("ordinary operator");
            let floor = crate::explorer_position(&expedition.world).y;
            let focus = expedition.camera_focus.unwrap();
            assert!((focus.y - floor - 1.).abs() < 0.001);
            assert_eq!(
                crate::render_cell(expedition.render_origin, focus),
                job.post.point
            );
            let mut world = expedition.world;
            let id = job.worker;
            let worker = world.economy_agent_id(id);
            let wage = world.agent_wallet_cents(worker);
            let standing = world.player();
            assert_ne!(world.active_protagonist_id(), id);
            assert_ne!(world.agent_position(id).point, standing);
            assert!(world.household_of(id).is_some());
            assert_eq!(world.player_level(), job.post.level);
            assert!(
                world
                    .agent_fixture_use(world.active_protagonist_id())
                    .is_none()
            );
            assert_eq!(world.work_session_at(job.site, job.post), Some(job));
            let shifts = world.agent_routine(id).unwrap().work_shifts_completed;
            let count = |w: &Sandbox| w.economy().production.factories[&job.site].total_produced;
            let before = count(&world);
            for _ in 1..job.remaining_ticks {
                world.advance_time(WORLD_TICK);
                assert!(world.agent_work_session(id).is_some());
            }
            assert_eq!(wage, world.agent_wallet_cents(worker));
            world.advance_time(WORLD_TICK);
            assert_eq!(world.player(), standing);
            assert_eq!(world.agent_wallet_cents(worker) - wage, job.wage_cents);
            assert_eq!(
                world.agent_routine(id).unwrap().work_shifts_completed,
                shifts + 1
            );
            eprintln!(
                "{seed} {:?} #{} {:?} pay {} made {}",
                job.role,
                id.0,
                job.post,
                job.wage_cents,
                count(&world) - before
            );
            trades.insert(format!("{:?}", job.role));
        }
        assert!(trades.len() >= 2);
    }
}
