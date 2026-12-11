//! Fit the understory to the finished park, below its established canopy.

use std::{cmp::Reverse, collections::BTreeMap};

use crate::{
    Point,
    regional::landscape::{beds, clearance_squared, envelope_clear},
    sample,
};

use super::{ParkKind, ParkPavilion, ParkPlant, ParkPlantKind, TractTile, distance_squared};

const BED: u64 = 0x4b04_25a2_af1e_8d79;
const SHRUB: u64 = 0xb2ff_dfd9_e6fd_351f;
const FLOOR: u64 = 0x749f_2386_f945_c483;
const ACCENT: u64 = 0x2f9b_53e0_6d56_5437;
const RADIUS_DM: u8 = 4;

pub(super) fn fit(
    site: u64,
    kind: ParkKind,
    gates: [Point; 2],
    pavilion: Option<ParkPavilion>,
    surfaces: &BTreeMap<Point, TractTile>,
    planting: &mut BTreeMap<Point, ParkPlant>,
    make: impl Fn(Point, ParkPlantKind, u8, u8) -> ParkPlant,
) {
    let (cells_per_shrub, shrub_limit, filled_bed, accents) = match kind {
        ParkKind::VillageGreen => (7, 2, 48, 27),
        ParkKind::FormalGarden => (4, 7, 90, 45),
        ParkKind::NeighborhoodSquare => (5, 4, 67, 34),
    };
    let stems: Vec<_> = planting.keys().copied().collect();
    let benches: Vec<_> = surfaces
        .iter()
        .filter_map(|(&p, &tile)| matches!(tile, TractTile::ParkBench { .. }).then_some(p))
        .collect();
    let allowed = |p| {
        matches!(
            surfaces.get(&p),
            Some(TractTile::Lawn | TractTile::Planting)
        ) && pavilion.is_none_or(|roof| roof.roof_cell(p).is_none())
    };
    let legal = |p| !stems.contains(&p) && envelope_clear(p, i32::from(RADIUS_DM), allowed);
    let distance_to = |p, positions: &[Point]| {
        positions
            .iter()
            .map(|&q| distance_squared(p, q))
            .min()
            .unwrap_or(u32::MAX)
    };
    let mut shrubs = Vec::new();
    let mut parents = Vec::new();
    let bed_cells = surfaces
        .iter()
        .filter_map(|(&p, &tile)| (tile == TractTile::Planting).then_some(p));
    for bed in beds(bed_cells) {
        let anchor = bed[0];
        let seed = sample(site, BED, anchor.x, anchor.y);
        let cap = bed.len().div_ceil(cells_per_shrub).min(shrub_limit);
        let candidates: Vec<_> = bed.into_iter().filter(|&p| legal(p)).collect();
        for _ in 0..cap {
            let best = candidates
                .iter()
                .copied()
                .filter(|&p| {
                    distance_to(p, &gates) >= 9
                        && distance_to(p, &benches) >= 5
                        && distance_to(p, &stems) >= 4
                        && distance_to(p, &shrubs) >= 4
                })
                .max_by_key(|&p| {
                    (
                        clearance_squared(p, allowed),
                        distance_to(p, &shrubs).min(25),
                        sample(seed, SHRUB, p.x, p.y),
                        Reverse(p),
                    )
                });
            let Some(p) = best else { break };
            let height = 7 + (sample(seed, SHRUB, p.x, p.y) % 3) as u8;
            let mut shrub = make(p, ParkPlantKind::Shrub, RADIUS_DM, height);
            shrub.variant = (seed >> 56) as u8;
            planting.insert(p, shrub);
            shrubs.push(p);
            parents.push((p, seed, ParkPlantKind::Flowers));
        }
        for p in candidates {
            if planting.contains_key(&p) {
                continue;
            }
            let rank = sample(seed, FLOOR, p.x, p.y);
            if rank % 100 >= filled_bed {
                continue;
            }
            let role = if kind == ParkKind::VillageGreen && rank >> 32 & 1 == 0 {
                ParkPlantKind::GroundCover
            } else {
                ParkPlantKind::Flowers
            };
            let mut plant = make(p, role, RADIUS_DM, 3 + ((rank >> 12) & 1) as u8);
            plant.variant = (seed >> 56) as u8;
            planting.insert(p, plant);
        }
    }

    parents.extend(stems.iter().map(|&p| (p, site, ParkPlantKind::GroundCover)));
    if planting.is_empty() {
        // Compact courts can have lawn but no authored bed or legal crown.
        // A low accent can fit the deepest existing verge without changing it.
        let anchor = surfaces
            .iter()
            .filter_map(|(&p, &tile)| {
                (tile == TractTile::Lawn
                    && legal(p)
                    && distance_to(p, &gates) >= 4
                    && distance_to(p, &benches) >= 4)
                    .then_some(p)
            })
            .max_by_key(|&p| {
                (
                    clearance_squared(p, allowed),
                    sample(site, FLOOR, p.x, p.y),
                    Reverse(p),
                )
            });
        if let Some(p) = anchor {
            let seed = sample(site, BED, p.x, p.y);
            let role = ParkPlantKind::GroundCover;
            let mut plant = make(p, role, RADIUS_DM, 3);
            plant.variant = (seed >> 56) as u8;
            planting.insert(p, plant);
            parents.push((p, seed, role));
        }
    }
    for (&p, &tile) in surfaces {
        if tile != TractTile::Lawn
            || !legal(p)
            || distance_to(p, &benches) < 4
            || planting.contains_key(&p)
        {
            continue;
        }
        let Some(&(anchor, seed, role)) = parents
            .iter()
            .min_by_key(|&&(anchor, seed, _)| (distance_squared(p, anchor), anchor, seed))
        else {
            continue;
        };
        let distance = distance_squared(p, anchor);
        if distance >= 10 {
            continue;
        }
        // Both the parent falloff and the actual protected edge reduce density.
        let gap = clearance_squared(p, allowed).min(225) as u32;
        let density = accents * (10 - distance) * gap / 2250;
        let rank = sample(seed, ACCENT, p.x, p.y);
        if rank % 100 < u64::from(density) {
            let mut plant = make(p, role, RADIUS_DM, 2 + ((rank >> 16) & 1) as u8);
            plant.variant = (seed >> 56) as u8;
            planting.insert(p, plant);
        }
    }
}
