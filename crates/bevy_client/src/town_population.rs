//! Apply the population policy once, after placing the player and
//! restoring the clock. The number of rendered pedestrians is independent.
use crate::{Options, StartSite};
use sandbox_world::{Sandbox, agents::MAX_SIM_AGENTS};

const STARTING_DISTRICT: usize = 96;

impl Options {
    pub(crate) fn resident_target(&self) -> Option<usize> {
        if self.resume {
            // Loading a save is an exact operation unless the caller asks
            // for an expansion. Never evict anyone to meet a lower target.
            return self.residents;
        }
        if let Some(count) = self.residents {
            return Some(count);
        }
        if self.odyssey.is_some() {
            return Some(64);
        }
        if matches!(
            self.visit,
            Some(StartSite::TownShift | StartSite::TownHome(..) | StartSite::GridHome(..))
        ) {
            return Some(STARTING_DISTRICT);
        }
        (self.region
            && self.non_grid_towns
            && self.starting_site().is_none()
            && !self.historical_capture()
            && self.expedition_tour.is_none()
            && self.lifetime_track.is_none()
            && self.observe_route.is_none()
            && self.routine_act.is_none())
        .then_some(STARTING_DISTRICT)
    }

    pub(crate) fn check_population(&self) -> Result<(), String> {
        if self.residents.is_some()
            && (self.historical_capture()
                || self.market.is_some()
                || matches!(self.visit, Some(StartSite::ProcInterior(_))))
        {
            return Err("--residents needs a playable world".into());
        }
        if matches!(
            self.visit,
            Some(StartSite::TownShift | StartSite::TownHome(..) | StartSite::GridHome(..))
        ) && self.residents.is_some_and(|n| n <= 1)
        {
            return Err("This visit needs at least one resident besides the player".into());
        }
        Ok(())
    }
}

pub(super) fn target(text: Option<String>) -> Result<usize, String> {
    text.and_then(|s| s.parse().ok())
        .filter(|&n| n <= MAX_SIM_AGENTS)
        .ok_or_else(|| format!("--residents needs a population from 0 to {MAX_SIM_AGENTS}"))
}

pub(super) fn settle(options: &Options, world: &mut Sandbox) -> Result<(), String> {
    if let Some(target) = options.resident_target().filter(|&n| n > 0) {
        if target > world.total_saved_agent_count() {
            world.populate_regional_living_world(target);
        }
        eprintln!(
            "District population {} including the player. Households {}. Target {target}.",
            world.total_saved_agent_count(),
            world.households().len()
        );
    }
    if !options.resume {
        match options.visit {
            Some(StartSite::TownShift) => crate::town_visit::observe_shift(world)?,
            Some(StartSite::TownHome(plan, level)) => plan.enter(world, level, false)?,
            Some(StartSite::GridHome(plan, level)) => plan.enter(world, level, true)?,
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &str) -> Result<Options, String> {
        Options::parse_args(args.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn populations_are_independent_of_crowd_lod_and_optional_on_resume() {
        for (args, count) in [
            ("", Some(96)),
            ("--region", Some(96)),
            ("--region --crowd 2000", Some(96)),
            ("--region --residents 0", Some(0)),
            ("--region --residents 200", Some(200)),
            ("--resume", None),
            ("--resume --residents 200", Some(200)),
            ("--expedition", None),
            ("--region --classic-atlas", None),
            ("--visit town-grocery", None),
            ("--visit town-shift", Some(96)),
            ("--visit town-breakfast-1", Some(96)),
            ("--visit grid-breakfast-4", Some(96)),
            ("--visit grid-shower", Some(96)),
            ("--visit town-clinic-basin --residents 44", Some(44)),
        ] {
            assert_eq!(read(args).unwrap().resident_target(), count, "{args}");
        }
        for args in [
            "--residents",
            "--residents 65537",
            "--residents -1",
            "--residents 12.5",
            "--residents 3 --residents 4",
            "--visit town-shift --residents 0",
            "--visit grid-suite --residents 1",
            "--visit grid-bath-128",
            "--visit grid-basin--1",
        ] {
            assert!(read(args).is_err(), "{args}");
        }
    }

    #[test]
    fn district_play_seeds_once_and_keeps_the_same_history_on_an_exact_reload() {
        for seed in [42, 573114, 99173] {
            let opts = read(&format!("--region --seed {seed} --hour 7 --weather clear")).unwrap();
            let mut world = crate::build_ordinary_expedition(&opts).unwrap().world;
            let n = world.total_saved_agent_count();
            assert!((STARTING_DISTRICT..STARTING_DISTRICT + 5).contains(&n));
            assert!(world.households().len() > 15);
            assert!(!world.household_ledger().workplace_rosters.is_empty());
            for _ in 0..90 {
                world.advance_time(sandbox_world::WORLD_TICK);
            }
            let saved = world.to_json().unwrap();
            let mut restored = world.restore_json(&saved).unwrap();
            for mode in [
                "--resume",
                "--resume --residents 0",
                "--resume --residents 40",
            ] {
                settle(&read(mode).unwrap(), &mut restored).unwrap();
                assert_eq!(restored.to_json().unwrap(), saved);
            }
            settle(&read("--resume --residents 128").unwrap(), &mut restored).unwrap();
            assert!(restored.total_saved_agent_count() >= 128);
            for hh in world.households() {
                assert!(
                    restored
                        .households()
                        .iter()
                        .any(|h| h.id == hh.id && h.home == hh.home)
                );
            }
        }
    }
}
