mod cohorts;

use super::{CivicSite, CivicTile};
use crate::{
    Point,
    regional::{
        CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION, ParkPlant, ParkPlantKind, distance_squared,
        landscape::envelope_clear,
    },
    sample,
};

const SITE: u64 = 0x658a_8c85_5139_645a;
const CANOPY: u64 = 0x64d4_139a_1271_97af;
const UNDERSTORY: u64 = 0x5fe3_069b_4f70_8c27;
const FORM: u64 = 0x74e9_ae8f_9875_c6aa;
const ROTATION: u64 = 0x5b22_f822_feb0_a0c1;

pub(super) fn fit(seed: u64, version: u32, site: CivicSite) -> Vec<ParkPlant> {
    let key = sample(seed, SITE, site.id.x, site.id.y);
    let [dx, dy] = site.forward;
    let local = |p: Point| {
        let (x, y) = (p.x - site.id.x, p.y - site.id.y);
        (x * dy - y * dx, x * dx + y * dy)
    };
    let make = |at: Point, kind, radius_dm, height_dm| ParkPlant {
        at,
        kind,
        variant: (sample(key, FORM, at.x, at.y) >> 56) as u8,
        yaw: (sample(key, ROTATION, at.x, at.y) >> 56) as u8,
        radius_dm,
        height_dm,
    };
    let planted: Vec<_> = site.tiles().collect();
    let mut plants = Vec::new();
    for side in [-1, 1] {
        // Prefer larger crowns, with compact birch as the fallback. One stem
        // per flank keeps the entrance and the facade between them visible.
        for (kind, radius, height) in [(ParkPlantKind::Oak, 20, 44), (ParkPlantKind::Birch, 13, 40)]
        {
            let candidate = planted
                .iter()
                .filter(|&&(p, role)| {
                    let (across, depth) = local(p);
                    role == CivicTile::Lawn
                        && (5..=13).contains(&(across * side))
                        && (-4..=5).contains(&depth)
                        && envelope_clear(p, i32::from(radius), |q| {
                            matches!(site.tile(q), Some(CivicTile::Lawn | CivicTile::Planting))
                        })
                })
                .min_by_key(|&&(p, _)| {
                    let (across, depth) = local(p);
                    (
                        (depth + 2).abs() + (across.abs() - 8).abs(),
                        sample(key, CANOPY, p.x, p.y),
                    )
                })
                .map(|&(p, _)| p);
            if let Some(p) = candidate {
                plants.push(make(p, kind, radius, height));
                break;
            }
        }
    }

    if version >= CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION {
        cohorts::fit(key, site, &planted, &mut plants, make);
        return plants;
    }

    let anchors: Vec<_> = plants.iter().map(|plant| plant.at).collect();
    let bed: Vec<_> = planted
        .iter()
        .filter_map(|&(point, role)| (role == CivicTile::Planting).then_some(point))
        .collect();
    for (p, role) in planted {
        let rank = sample(key, UNDERSTORY, p.x, p.y);
        let nearest = |points: &[Point]| {
            points
                .iter()
                .map(|&other| distance_squared(p, other))
                .min()
                .unwrap_or(i64::MAX)
        };
        let stem_distance = nearest(&anchors);
        if role == CivicTile::Planting {
            if rank % 5 < 3 {
                plants.push(make(p, ParkPlantKind::Shrub, 4, 6 + (rank >> 16) as u8 % 3));
            } else {
                plants.push(make(p, ParkPlantKind::Flowers, 4, 4));
            }
        } else if role == CivicTile::Lawn && stem_distance > 0 {
            let bed_distance = nearest(&bed);
            if bed_distance <= 2 && rank % 5 < 2 {
                plants.push(make(p, ParkPlantKind::Flowers, 4, 3));
            } else if (stem_distance <= 4 || bed_distance <= 5) && rank % 5 < 2 {
                plants.push(make(p, ParkPlantKind::GroundCover, 4, 2));
            }
        }
    }
    plants
}
