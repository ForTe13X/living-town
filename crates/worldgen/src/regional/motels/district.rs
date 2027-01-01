//! Additional ordinary collector frontages selected against the established town
//! and countryside. The original motor courts retain their own admission rules.
use super::*;
mod measure;
pub use measure::MotelDistrictMeasurements;
use measure::NeighborSurvey;

impl MotelDistrictFit {
    fn error(self, distance_squared: u32, nearby: usize, district: usize) -> u32 {
        let (road, near, far) = match self {
            Self::TownCollector => (3.598, 15, 65),
            Self::SparseCollector => (30., 1, 1),
        };
        let road_error = (f64::from(distance_squared).sqrt() - road).abs();
        (100. * (road_error + nearby.abs_diff(near) as f64 + district.abs_diff(far) as f64)).round()
            as u32
    }
}

impl MotelAtlas {
    pub(super) fn select_collector_districts(
        &mut self,
        w: &RegionalWorld,
        protected: &ProtectedIndex,
    ) {
        if w.stitched.is_none() {
            return;
        }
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

        // Distant frontages cannot affect each other's survey. Reserve in
        // seeded order and check proximity again after each earlier choice.
        let empty = Self::default();
        let mut sparse = 0;
        let mut offset = 0;
        while offset < anchors.len() && sparse < SPARSE_LIMIT {
            let end = (if offset == 0 {
                TOWN_SEARCHES
            } else {
                offset + 16
            })
            .min(anchors.len());
            let batch: Vec<_> = anchors[offset..end]
                .par_iter()
                .enumerate()
                .filter_map(|(i, &(_, a, other))| {
                    let approach = Approach::survey(w, a, other, offset + i)?;
                    // A growing catalogue can only add nearby sites. Leave
                    // a contested approach for its turn in the ordered pass.
                    let prepared = if approach.near(self) {
                        PROGRAMS.map(|_| None)
                    } else {
                        PROGRAMS.map(|program| approach.best(w, protected, &empty, program))
                    };
                    Some((approach, prepared))
                })
                .collect();
            for (approach, prepared) in batch {
                // The town frontage and its rural extension can both qualify.
                // Once contested, evaluate against the live catalogue in order.
                let contested = approach.near(self);
                for (program, choice) in PROGRAMS.into_iter().zip(prepared) {
                    let rural = program == MotelDistrictFit::SparseCollector;
                    if rural && sparse >= SPARSE_LIMIT {
                        continue;
                    }
                    let site = if contested {
                        approach.best(w, protected, self, program)
                    } else {
                        choice
                    };
                    if let Some(site) = site {
                        self.insert(site);
                        sparse += usize::from(rural);
                    }
                }
                if offset >= TOWN_SEARCHES && sparse >= SPARSE_LIMIT {
                    break;
                }
            }
            offset = end;
        }
    }
}

const TOWN_SEARCHES: usize = 12;
const SPARSE_LIMIT: usize = 8;
const PROGRAMS: [MotelDistrictFit; 2] = [
    MotelDistrictFit::TownCollector,
    MotelDistrictFit::SparseCollector,
];

struct Approach {
    a: Settlement,
    other: u32,
    route: Vec<Point>,
    exit: usize,
    town: bool,
    industry: Vec<Point>,
}

impl Approach {
    fn survey(w: &RegionalWorld, a: Settlement, other: u32, ordinal: usize) -> Option<Self> {
        let industry: Vec<_> = w
            .industrial_sites()
            .iter()
            .filter(|s| {
                distance_squared(s.access, a.center) < i64::from(a.radius + 1800).pow(2)
                    && w.road_link_covers(a.id, other, s.access)
            })
            .map(|s| s.access)
            .collect();
        let town = ordinal < TOWN_SEARCHES;
        if !town && industry.is_empty() {
            return None;
        }
        let route = w
            .stitched
            .as_ref()?
            .route(a.id, other, (2 * a.radius + 2400) as usize)?;
        let exit = route
            .iter()
            .position(|&p| distance_squared(a.center, p) >= i64::from(a.radius).pow(2))?;
        Some(Self {
            a,
            other,
            route,
            exit,
            town,
            industry,
        })
    }

    fn near(&self, catalogue: &MotelAtlas) -> bool {
        catalogue.sites.iter().any(|m| {
            distance_squared(m.site.entrance, self.a.center)
                < i64::from(self.a.radius + 2200).pow(2)
        })
    }

    fn best(
        &self,
        w: &RegionalWorld,
        protected: &ProtectedIndex,
        catalogue: &MotelAtlas,
        program: MotelDistrictFit,
    ) -> Option<MotelBuilding> {
        let (start, end, stride, rooms) = match program {
            MotelDistrictFit::TownCollector if self.town => (80, self.exit, 31, (6, 6)),
            MotelDistrictFit::SparseCollector if !self.industry.is_empty() => {
                (self.exit + 32, self.exit + 1550, 9, (7, 7))
            }
            _ => return None,
        };
        let mut frontages = Vec::new();
        for i in (start..end.min(self.route.len().saturating_sub(12))).step_by(stride) {
            let street = self.route[i];
            if program == MotelDistrictFit::SparseCollector
                && !self
                    .industry
                    .iter()
                    .any(|&p| distance_squared(p, street) <= 125 * 125)
            {
                continue;
            }
            if catalogue
                .sites
                .iter()
                .any(|m| distance_squared(m.site.entrance, street) < 230 * 230)
            {
                continue;
            }
            let before = self.route[i - 10];
            let after = self.route[i + 10];
            let horizontal = after.x.abs_diff(before.x) >= after.y.abs_diff(before.y);
            for sign in [-1, 1] {
                let inward = if horizontal {
                    Point::new(0, sign)
                } else {
                    Point::new(sign, 0)
                };
                frontages.push(Frontage {
                    a: self.a,
                    other: self.other,
                    class: RoadClass::Collector,
                    street,
                    inward,
                    distance: i,
                    rooms,
                });
            }
        }
        // A contested approach has to use the live catalogue. Until the
        // choice is committed its frontages are independent. Retain route
        // and side order while each worker reuses its neighborhood survey.
        let candidates: Vec<_> = frontages
            .into_par_iter()
            .with_min_len(12)
            .map_init(
                || TownLots::new(w, self.a),
                |town, frontage| {
                    let neighborhood = (program == MotelDistrictFit::TownCollector).then_some(town);
                    catalogue.fit_program(w, protected, neighborhood, frontage, Some(program))
                },
            )
            .flatten()
            .collect();
        let survey = NeighborSurvey::for_sites(w, &candidates);
        let scores: Vec<_> = candidates
            .into_par_iter()
            .filter_map(|m| {
                let error = survey.error(w, &m, &catalogue.sites, program)?;
                Some(((error, m.site.entrance), m))
            })
            .collect();
        scores
            .into_iter()
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, site)| site)
    }
}
