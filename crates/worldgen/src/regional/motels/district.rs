//! Additional ordinary collector frontages selected against the established town
//! and countryside. The original motor courts retain their own admission rules.
use super::*;
mod measure;
pub use measure::MotelDistrictMeasurements;
use measure::NeighborSurvey;

impl MotelDistrictFit {
    fn error(self, m: MotelDistrictMeasurements) -> u32 {
        let (road, near, far) = match self {
            Self::TownCollector => (3.598, 15, 65),
            Self::SparseCollector => (30., 1, 1),
        };
        let road_error = (f64::from(m.road_distance_squared).sqrt() - road).abs();
        (100.
            * (road_error
                + m.neighbors_within_50.abs_diff(near) as f64
                + m.neighbors_within_150.abs_diff(far) as f64))
            .round() as u32
    }
}

impl MotelAtlas {
    pub(super) fn select_collector_districts(
        &mut self,
        w: &RegionalWorld,
        protected: &ProtectedIndex,
    ) {
        let Some(roads) = &w.stitched else { return };
        let mut anchors: Vec<_> = w
            .atlas
            .settlements()
            .iter()
            .copied()
            .filter(|s| s.kind >= SettlementKind::Town)
            .filter_map(|a| {
                let other = w
                    .atlas
                    .roads()
                    .iter()
                    .filter(|r| r.class == RoadClass::Collector)
                    .filter_map(|r| {
                        if r.from == a.id {
                            Some(r.to)
                        } else if r.to == a.id {
                            Some(r.from)
                        } else {
                            None
                        }
                    })
                    .min_by_key(|&id| sample(w.seed, 0x60ca_07c0, a.id as i32, id as i32))?;
                Some((
                    sample(w.seed, 0x60ca_1e45, a.center.x, a.center.y),
                    a,
                    other,
                ))
            })
            .collect();
        anchors.sort_unstable_by_key(|a| a.0);

        type DistrictProgramCandidates = (MotelDistrictFit, Vec<(usize, MotelBuilding, u32)>);
        let empty = Self::default();
        struct PreparedAnchor {
            ordinal: usize,
            route: Vec<Point>,
            exit: usize,
            adjacent_industry: Vec<Point>,
            programs: Vec<DistrictProgramCandidates>,
        }
        let evaluate_anchor = |ordinal: usize,
                               a: Settlement,
                               other: u32|
         -> Option<PreparedAnchor> {
            let adjacent_industry: Vec<_> = w
                .industrial_sites()
                .iter()
                .filter(|s| {
                    distance_squared(s.access, a.center) < i64::from(a.radius + 1800).pow(2)
                        && w.road_link_covers(a.id, other, s.access)
                })
                .map(|s| s.access)
                .collect();
            if ordinal >= 12 && adjacent_industry.is_empty() {
                return None;
            }
            let route = roads.route(a.id, other, (2 * a.radius + 2400) as usize)?;
            let exit = route
                .iter()
                .position(|&p| distance_squared(a.center, p) >= i64::from(a.radius).pow(2))?;
            let mut town = TownLots::new(w, a);
            let mut programs = Vec::new();
            for program in [
                MotelDistrictFit::TownCollector,
                MotelDistrictFit::SparseCollector,
            ] {
                let (start, end, stride, rooms) = match program {
                    MotelDistrictFit::TownCollector if ordinal < 12 => (80, exit, 31, (6, 6)),
                    MotelDistrictFit::SparseCollector if !adjacent_industry.is_empty() => {
                        (exit + 32, exit + 1550, 9, (7, 7))
                    }
                    _ => continue,
                };
                if start >= route.len().saturating_sub(12) {
                    continue;
                }
                let indices: Vec<usize> = (start..end.min(route.len().saturating_sub(12)))
                    .step_by(stride)
                    .filter(|&i| {
                        program != MotelDistrictFit::SparseCollector
                            || adjacent_industry
                                .iter()
                                .any(|&p| distance_squared(p, route[i]) <= 125 * 125)
                    })
                    .collect();
                let mut candidates = Vec::new();
                for i in indices {
                    let street = route[i];
                    let before = route[i - 10];
                    let after = route[i + 10];
                    let horizontal = after.x.abs_diff(before.x) >= after.y.abs_diff(before.y);
                    for sign in [-1, 1] {
                        let inward = if horizontal {
                            Point::new(0, sign)
                        } else {
                            Point::new(sign, 0)
                        };
                        let frontage = Frontage {
                            a,
                            other,
                            class: RoadClass::Collector,
                            street,
                            inward,
                            distance: i,
                            rooms,
                        };
                        let neighborhood =
                            (program == MotelDistrictFit::TownCollector).then_some(&mut town);
                        if let Some(m) =
                            empty.fit_program(w, protected, neighborhood, frontage, Some(program))
                        {
                            candidates.push((i, m));
                        }
                    }
                }
                let mut survey = NeighborSurvey::default();
                let refs: Vec<&(usize, MotelBuilding)> = candidates.iter().collect();
                survey.preload_for_candidates(w, &refs);
                let scored: Vec<(usize, MotelBuilding, u32)> = candidates
                    .into_par_iter()
                    .filter_map(|(i, m)| {
                        let measurement = survey.measure_preloaded(w, &m, &[]);
                        let viable = match program {
                            MotelDistrictFit::TownCollector => {
                                measurement.neighbors_within_50 >= 6
                                    && measurement.neighbors_within_150 >= 25
                            }
                            MotelDistrictFit::SparseCollector => {
                                measurement.neighbors_within_50 == 1
                                    && measurement.neighbors_within_150 <= 3
                            }
                        };
                        viable.then(|| (i, m, program.error(measurement)))
                    })
                    .collect();
                programs.push((program, scored));
            }
            Some(PreparedAnchor {
                ordinal,
                route,
                exit,
                adjacent_industry,
                programs,
            })
        };

        let mut sparse_sites = 0;
        let first_end = anchors.len().min(12);
        let first_batch: Vec<Option<PreparedAnchor>> = anchors[..first_end]
            .par_iter()
            .enumerate()
            .map(|(ordinal, &(_, a, other))| evaluate_anchor(ordinal, a, other))
            .collect();
        let mut accept_prepared = |a: Settlement,
                                   other: u32,
                                   prep: Option<PreparedAnchor>,
                                   sparse_sites: &mut usize| {
            let Some(prep) = prep else {
                return;
            };
            let near_existing = self.sites.iter().any(|existing| {
                distance_squared(existing.site.entrance, a.center)
                    < i64::from(a.radius + 2200).pow(2)
            });
            if !near_existing {
                for (program, candidates) in prep.programs {
                    if program == MotelDistrictFit::SparseCollector && *sparse_sites >= 8 {
                        continue;
                    }
                    let best = candidates
                        .into_iter()
                        .min_by_key(|(_, m, err)| (*err, m.site.entrance))
                        .map(|(_, m, err)| (err, m));
                    if let Some((_, m)) = best {
                        self.insert(m);
                        *sparse_sites += usize::from(program == MotelDistrictFit::SparseCollector);
                    }
                }
                return;
            }
            let mut town = TownLots::new(w, a);
            for program in [
                MotelDistrictFit::TownCollector,
                MotelDistrictFit::SparseCollector,
            ] {
                let (start, end, stride, rooms) = match program {
                    MotelDistrictFit::TownCollector if prep.ordinal < 12 => {
                        (80, prep.exit, 31, (6, 6))
                    }
                    MotelDistrictFit::SparseCollector
                        if !prep.adjacent_industry.is_empty() && *sparse_sites < 8 =>
                    {
                        (prep.exit + 32, prep.exit + 1550, 9, (7, 7))
                    }
                    _ => continue,
                };
                if start >= prep.route.len().saturating_sub(12) {
                    continue;
                }
                let mut candidates = Vec::new();
                for i in (start..end.min(prep.route.len().saturating_sub(12))).step_by(stride) {
                    let street = prep.route[i];
                    if program == MotelDistrictFit::SparseCollector
                        && !prep
                            .adjacent_industry
                            .iter()
                            .any(|&p| distance_squared(p, street) <= 125 * 125)
                    {
                        continue;
                    }
                    if self
                        .sites
                        .iter()
                        .any(|m| distance_squared(m.site.entrance, street) < 230 * 230)
                    {
                        continue;
                    }
                    let before = prep.route[i - 10];
                    let after = prep.route[i + 10];
                    let horizontal = after.x.abs_diff(before.x) >= after.y.abs_diff(before.y);
                    for sign in [-1, 1] {
                        let inward = if horizontal {
                            Point::new(0, sign)
                        } else {
                            Point::new(sign, 0)
                        };
                        let frontage = Frontage {
                            a,
                            other,
                            class: RoadClass::Collector,
                            street,
                            inward,
                            distance: i,
                            rooms,
                        };
                        let neighborhood =
                            (program == MotelDistrictFit::TownCollector).then_some(&mut town);
                        if let Some(m) =
                            self.fit_program(w, protected, neighborhood, frontage, Some(program))
                        {
                            candidates.push(m);
                        }
                    }
                }
                let mut survey = NeighborSurvey::default();
                let best = candidates
                    .into_iter()
                    .filter_map(|m| {
                        let measurement = survey.measure(w, &m, &self.sites);
                        let viable = match program {
                            MotelDistrictFit::TownCollector => {
                                measurement.neighbors_within_50 >= 6
                                    && measurement.neighbors_within_150 >= 25
                            }
                            MotelDistrictFit::SparseCollector => {
                                measurement.neighbors_within_50 == 1
                                    && measurement.neighbors_within_150 <= 3
                            }
                        };
                        viable.then(|| ((program.error(measurement), m.site.entrance), m))
                    })
                    .min_by_key(|(rank, _)| *rank);
                if let Some((_, m)) = best {
                    self.insert(m);
                    *sparse_sites += usize::from(program == MotelDistrictFit::SparseCollector);
                }
            }
        };

        for (ordinal, prep) in first_batch.into_iter().enumerate() {
            accept_prepared(
                anchors[ordinal].1,
                anchors[ordinal].2,
                prep,
                &mut sparse_sites,
            );
        }
        let mut offset = first_end;
        while offset < anchors.len() && sparse_sites < 8 {
            let end = (offset + 16).min(anchors.len());
            let batch: Vec<Option<PreparedAnchor>> = (offset..end)
                .into_par_iter()
                .map(|ordinal| {
                    let &(_, a, other) = &anchors[ordinal];
                    evaluate_anchor(ordinal, a, other)
                })
                .collect();
            for (i, prep) in batch.into_iter().enumerate() {
                if sparse_sites >= 8 {
                    break;
                }
                let entry = anchors[offset + i];
                accept_prepared(entry.1, entry.2, prep, &mut sparse_sites);
            }
            offset = end;
        }
    }
}
