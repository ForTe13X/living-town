//! Match vacancies against the whole incoming district. Housing order
//! must not give commuters first refusal over the neighbours of a shop.
use super::{District, Establishment, offers};
use crate::{Sandbox, agents::AgentId, economy::FacilityRole, households::AgeBracket};
use rustc_hash::FxHashMap;
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy)]
struct Applicant {
    id: AgentId,
    stable: u64,
    from: StoreyPosition,
}

struct Vacancy {
    plan: Establishment,
    target: usize,
    hired: usize,
    // Best candidate at the end. Each application is read at most once.
    applicants: Vec<(u32, u64, AgentId)>,
}

impl Vacancy {
    fn priority(&self) -> (bool, u32, usize, Point) {
        use FacilityRole::*;
        let essential = matches!(
            self.plan.role,
            Grocery | Clinic | UtilityPlant | SanitationDepot
        );
        (
            !essential,
            self.applicants.last().map_or(u32::MAX, |x| x.0),
            self.applicants.len(),
            self.plan.site,
        )
    }
}

fn area(p: Point) -> (i32, i32) {
    let span = offers::WALK_LIMIT as i32;
    (p.x.div_euclid(span), p.y.div_euclid(span))
}

impl District {
    fn hiring_budget(&self, adults: usize) -> usize {
        let target_lfp = match (self.priors.as_ref(), self.budget) {
            (Some(p), Some(b)) => {
                ((p.survey_labor_participation_01 * 0.70 + b.target_labor_participation_01 * 0.30)
                    .clamp(0.70, 0.88)) as f64
            }
            (Some(p), None) => f64::from(p.survey_labor_participation_01.clamp(0.70, 0.88)),
            (None, Some(b)) => f64::from(b.target_labor_participation_01.clamp(0.70, 0.88)),
            (None, None) => 0.875,
        };
        (adults as f64 * target_lfp).round() as usize
    }

    pub(super) fn recruit(
        &self,
        world: &Sandbox,
        first: usize,
    ) -> FxHashMap<AgentId, Establishment> {
        let mut jobs = FxHashMap::default();
        let mut filled = FxHashMap::<Point, usize>::default();
        for h in &world.households.households[..first] {
            for site in h.members.iter().filter_map(|m| m.workplace) {
                *filled.entry(site).or_default() += 1;
            }
        }

        // Honour the specific shift that drew a household to this home,
        // provided an adult can actually make the round trip.
        let mut pool = FxHashMap::<_, Vec<Applicant>>::default();
        let mut adults = 0;
        for h in &world.households.households[first..] {
            let mut offer = self
                .interests
                .get(&h.home)
                .filter(|job| !filled.contains_key(&job.site));
            for (index, m) in h.members.iter().enumerate() {
                if m.bracket != AgeBracket::Adult {
                    continue;
                }
                adults += 1;
                let from = h.slot_for_member(index);
                if let Some(&job) = offer
                    && offers::commute(world, h.building, from, job, 0).is_some()
                {
                    jobs.insert(m.agent, job);
                    filled.insert(job.site, 1);
                    offer = None;
                    continue;
                }
                pool.entry(area(from.point)).or_default().push(Applicant {
                    id: m.agent,
                    stable: m.stable_id,
                    from,
                });
            }
        }

        let budget = self.hiring_budget(adults);
        if jobs.len() >= budget {
            return jobs;
        }
        let mut vacancies = Vec::new();
        for &plan in &self.employers {
            let site = plan.site;
            let target = usize::from(world.economy.venue_demand.staffing_target(site, plan.role));
            let hired = filled.get(&site).copied().unwrap_or(0);
            if hired >= target {
                continue;
            }
            let mut applicants = Vec::new();
            let (x, y) = area(site);
            for a in x - 1..=x + 1 {
                for b in y - 1..=y + 1 {
                    let Some(neighbours) = pool.get(&(a, b)) else {
                        continue;
                    };
                    for applicant in neighbours {
                        let p = applicant.from.point;
                        let walk = p.x.abs_diff(site.x)
                            + p.y.abs_diff(site.y)
                            + u32::from(applicant.from.level.unsigned_abs());
                        if walk <= offers::WALK_LIMIT {
                            applicants.push((walk, applicant.stable, applicant.id));
                        }
                    }
                }
            }
            if !applicants.is_empty() {
                applicants.sort_unstable_by(|a, b| b.cmp(a));
                vacancies.push(Vacancy {
                    plan,
                    target,
                    hired,
                    applicants,
                });
            }
        }
        // Give each location a chance at a first worker before assigning
        // relief shifts. Every round uses stable address and identity ties.
        let rounds = vacancies.iter().map(|v| v.target).max().unwrap_or(0);
        for round in 0..rounds {
            vacancies.retain_mut(|v| {
                while v
                    .applicants
                    .last()
                    .is_some_and(|&(_, _, id)| jobs.contains_key(&id))
                {
                    v.applicants.pop();
                }
                v.hired < v.target && !v.applicants.is_empty()
            });
            vacancies.sort_unstable_by_key(Vacancy::priority);
            for v in &mut vacancies {
                if v.hired > round {
                    continue;
                }
                while let Some((_, _, id)) = v.applicants.pop() {
                    if let std::collections::hash_map::Entry::Vacant(entry) = jobs.entry(id) {
                        entry.insert(v.plan);
                        v.hired += 1;
                        break;
                    }
                }
                if jobs.len() >= budget {
                    return jobs;
                }
            }
        }
        jobs
    }
}
