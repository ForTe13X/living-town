//! Workdays belong to the crew, recurring errands to the household.
//! Both decisions are made from the existing employment and lease records.
//! No second roster or extra calendar needs to survive a save.
use super::*;
use crate::clock::WorldClock;

fn rests(site: Point, rank: usize, weekday: u8) -> bool {
    // A five-day week with consecutive days off. Adjacent posts are
    // staggered by three days, so two employees cover all seven days.
    let first = (site.x.rem_euclid(7) + 2 * site.y.rem_euclid(7) + 3 * (rank % 7) as i32)
        .rem_euclid(7) as u8;
    (weekday + 7 - first) % 7 < 2
}

impl Sandbox {
    pub(super) fn rest_day_for(
        &self,
        id: AgentId,
        clock: WorldClock,
        c: &DailyActionChain,
    ) -> bool {
        let Some(site) = c.workplace else {
            return clock.is_weekend();
        };
        let Some(roster) = self.households.workplace_rosters.get(&site) else {
            return clock.is_weekend();
        };
        if matches!(
            self.economy.production.role_of(site),
            None | Some(FacilityRole::School | FacilityRole::CivicBankPost)
        ) {
            return clock.is_weekend();
        }
        // Keep the first shift promised at hiring. In particular a station
        // can take a replacement on what would be their usual day off.
        if self
            .agent_routine(id)
            .and_then(|s| s.first_shift_end)
            .is_some_and(|end| clock.total_ticks < end)
        {
            return false;
        }
        let Some(employee) = self.households.member_of_agent(id) else {
            return clock.is_weekend();
        };
        let rank = roster
            .iter()
            .filter(|&&other| {
                self.households
                    .member_of_agent(other)
                    .is_some_and(|m| m.stable_id < employee.stable_id)
            })
            .count();
        // A shift that began before midnight keeps its start day's roster.
        let mut day = clock.day_of_week();
        if c.shift.end_minute() < c.shift.start_minute()
            && clock.minute_of_day < c.shift.end_minute()
        {
            day = (day + 6) % 7;
        }
        rests(site, rank, day)
    }

    /// One voluntary trip per household. Keep the existing shopper when
    /// possible, then prefer an adult with free time. Emergency meals and
    /// drinks are independent and can still interrupt a shift.
    pub(super) fn household_errands(&self, clock: WorldClock) -> FxHashSet<AgentId> {
        let mut shoppers = FxHashSet::default();
        'homes: for h in &self.households.households {
            let mut best = None;
            for m in &h.members {
                let id = m.agent;
                let Some(state) = self.agent_routine(id) else {
                    continue;
                };
                if state.carried_purchase.is_some() {
                    continue 'homes;
                }
                if m.bracket == AgeBracket::Youth
                    || self.is_active_protagonist(id)
                    || !self.agents.is_alive(id)
                    || state.active_shift.is_some()
                    || state.sleeping
                {
                    continue;
                }
                let Some(c) = &state.chain else { continue };
                let free = c.stage_for_minute(clock.minute_of_day, self.rest_day_for(id, clock, c));
                if !matches!(
                    free,
                    LifeCycleStage::EveningLeisure
                        | LifeCycleStage::MorningWakeUpHygiene
                        | LifeCycleStage::BreakfastAndMedia
                ) {
                    continue;
                }
                let going = matches!(
                    state.active_goal,
                    Some(AiGoal::ShopGroceries | AiGoal::ShopToiletries)
                );
                let bid = (
                    !going,
                    free != LifeCycleStage::EveningLeisure,
                    state.last_shop_tick,
                    m.stable_id,
                    id,
                );
                best = Some(best.map_or(bid, |x| std::cmp::min(x, bid)));
            }
            if let Some((.., id)) = best {
                shoppers.insert(id);
            }
        }
        shoppers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_of_posts_covers_the_week_without_a_seven_day_employee() {
        for x in -21..=21 {
            let site = Point::new(x, -217);
            for rank in 0..10 {
                let free = (0..7)
                    .filter(|&day| rests(site, rank, day))
                    .collect::<Vec<_>>();
                assert_eq!(free.len(), 2);
                assert!(matches!(free[1] - free[0], 1 | 6));
                for d in free {
                    assert!(!rests(site, rank + 1, d));
                }
            }
        }
    }

    #[test]
    fn the_household_shares_one_trip_and_keeps_the_shop_staffed_after_friday() {
        let mut w = Sandbox::new_region(42).expect("seven-day district");
        w.populate_regional_living_world(180);
        let mut clock = w.world_clock();
        clock.advance_ticks(5 * 1440 + 3 * 60);
        assert!(clock.is_weekend());
        let shoppers = w.household_errands(clock);
        assert!(!shoppers.is_empty());
        for h in w.households() {
            let couriers = h
                .members
                .iter()
                .filter(|m| shoppers.contains(&m.agent))
                .count();
            assert!(couriers <= 1);
        }
        let mut checked = false;
        for p in &w.economy.grocery_sites {
            let Some(crew) = w.households.workplace_rosters.get(p) else {
                continue;
            };
            if crew.len() < 2 {
                continue;
            }
            checked = true;
            let mut counts = vec![0; crew.len()];
            let mut time = clock;
            for _ in 0..7 {
                let mut covered = false;
                for (i, &id) in crew.iter().enumerate() {
                    let chain = w
                        .agent_routine(id)
                        .and_then(|s| s.chain.as_ref())
                        .expect("employee schedule");
                    let off = w.rest_day_for(id, time, chain);
                    if !off {
                        covered = true;
                        counts[i] += 1;
                        assert_eq!(
                            chain.stage_for_minute(time.minute_of_day, off),
                            LifeCycleStage::WorkdayAndReturn
                        );
                        assert!(!w.household_errands(time).contains(&id));
                    }
                }
                assert!(covered);
                time.advance_ticks(1440);
            }
            assert!(counts.iter().all(|&n| n == 5));
        }
        assert!(checked);
    }
}
