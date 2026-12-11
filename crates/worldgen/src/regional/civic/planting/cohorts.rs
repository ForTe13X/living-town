//! Fit the authored beds and the nearby lawn as one signed library site.

use std::{cmp::Reverse, collections::BTreeSet};

use super::{CivicSite, CivicTile, ParkPlant, ParkPlantKind, distance_squared, envelope_clear};
use crate::{
    Point,
    regional::landscape::{beds, clearance_squared},
    sample,
};

const BED: u64 = 0x3802_84c1_f8a4_20d7;
const CANOPY: u64 = 0xbaf5_32d5_2477_0ef7;
const SHRUB: u64 = 0xd97f_cc22_8458_c182;
const LOW: u64 = 0x76c5_1a72_220f_1bc8;
const PALETTE: u64 = 0x1914_01cd_21bc_9da2;
const RADIUS_DM: u8 = 4;

struct Cohort {
    anchor: Point,
    seed: u64,
    reach_squared: i64,
    low: ParkPlantKind,
}

impl Cohort {
    fn new(site: u64, domain: u64, anchor: Point, reach_squared: i64, low: ParkPlantKind) -> Self {
        Self {
            anchor,
            seed: sample(site, domain, anchor.x, anchor.y),
            reach_squared,
            low,
        }
    }

    fn plant(
        &self,
        make: &impl Fn(Point, ParkPlantKind, u8, u8) -> ParkPlant,
        at: Point,
        kind: ParkPlantKind,
        height_dm: u8,
    ) -> ParkPlant {
        let mut plant = make(at, kind, RADIUS_DM, height_dm);
        plant.variant = (sample(self.seed, PALETTE, self.anchor.x, self.anchor.y) >> 56) as u8;
        plant
    }
}

pub(super) fn fit(
    key: u64,
    site: CivicSite,
    tiles: &[(Point, CivicTile)],
    plants: &mut Vec<ParkPlant>,
    make: impl Fn(Point, ParkPlantKind, u8, u8) -> ParkPlant,
) {
    let stems: BTreeSet<_> = plants.iter().map(|p| p.at).collect();
    let mut cohorts: Vec<_> = stems
        .iter()
        .map(|&p| Cohort::new(key, CANOPY, p, 10, ParkPlantKind::GroundCover))
        .collect();
    let allowed = |p| matches!(site.tile(p), Some(CivicTile::Lawn | CivicTile::Planting));
    let legal = |p| !stems.contains(&p) && envelope_clear(p, i32::from(RADIUS_DM), allowed);
    let mut shrubs = Vec::new();
    for mut bed in beds(
        tiles
            .iter()
            .filter_map(|&(p, tile)| (tile == CivicTile::Planting).then_some(p)),
    ) {
        let count = bed.len() as i64;
        let (sum_x, sum_y) = bed.iter().fold((0_i64, 0_i64), |(x, y), p| {
            (x + i64::from(p.x), y + i64::from(p.y))
        });
        let center_cost = |p: Point| {
            (i64::from(p.x) * count - sum_x).pow(2) + (i64::from(p.y) * count - sum_y).pow(2)
        };
        let anchor = bed
            .iter()
            .copied()
            .min_by_key(|p| (center_cost(*p), sample(key, BED, p.x, p.y), *p))
            .expect("each component contains its first cell");
        let cohort = Cohort::new(key, BED, anchor, 13, ParkPlantKind::Flowers);
        bed.retain(|&p| legal(p));
        bed.sort_unstable_by_key(|&p| {
            (
                Reverse(clearance_squared(p, allowed)),
                center_cost(p),
                sample(cohort.seed, SHRUB, p.x, p.y),
                p,
            )
        });
        let candidates: Vec<_> = bed
            .iter()
            .copied()
            .filter(|&p| shrubs.iter().all(|&other| distance_squared(p, other) >= 2))
            .collect();
        // A trimmed three-cell bed can fit two ends even when the highest
        // ranked middle cell cannot share its spacing with either end.
        let pair = candidates.iter().enumerate().find_map(|(i, &first)| {
            candidates[i + 1..]
                .iter()
                .copied()
                .find(|&second| distance_squared(first, second) >= 2)
                .map(|second| [Some(first), Some(second)])
        });
        let fitted = pair.unwrap_or([candidates.first().copied(), None]);
        shrubs.extend(fitted.into_iter().flatten());
        for p in bed {
            let (kind, height) = if fitted.contains(&Some(p)) {
                (
                    ParkPlantKind::Shrub,
                    7 + (sample(cohort.seed, SHRUB, p.x, p.y) & 1) as u8,
                )
            } else {
                (ParkPlantKind::Flowers, 4)
            };
            plants.push(cohort.plant(&make, p, kind, height));
        }
        cohorts.push(cohort);
    }

    for &(p, tile) in tiles {
        if tile != CivicTile::Lawn || !legal(p) {
            continue;
        }
        let Some((affinity, cohort)) = cohorts
            .iter()
            .filter_map(|cohort| {
                let distance = distance_squared(p, cohort.anchor);
                (distance < cohort.reach_squared).then(|| {
                    let affinity = 1024 * (cohort.reach_squared - distance) / cohort.reach_squared;
                    (affinity, cohort)
                })
            })
            .max_by_key(|(affinity, cohort)| (*affinity, cohort.seed, cohort.anchor))
        else {
            continue;
        };
        let gap = clearance_squared(p, allowed);
        let density = (affinity * i64::from(125 + gap) / 1000) as u64;
        let rank = sample(cohort.seed, LOW, p.x, p.y);
        if rank % 1024 < density {
            let height = match cohort.low {
                ParkPlantKind::Flowers => 3 + ((rank >> 16) & 1) as u8,
                _ => 2,
            };
            plants.push(cohort.plant(&make, p, cohort.low, height));
        }
    }
}
