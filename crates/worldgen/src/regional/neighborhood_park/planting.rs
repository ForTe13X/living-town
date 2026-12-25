use std::collections::BTreeMap;

use crate::{Point, sample};

use super::super::{
    PARK_PLANTING_FIT_REGION_GENERATOR_VERSION,
    landscape::{clearance_squared, envelope_clear},
};
use super::{ParkKind, ParkPavilion, TractTile};

mod beds;

const ANCHOR: u64 = 0x78af_04e2_fc59_1357;
const LAWN_ANCHOR: u64 = 0xe51a_698e_73d8_306b;
const UNDERSTORY: u64 = 0x5649_185e_bff2_617b;
const FORM: u64 = 0x7462_ff2a_a651_b232;
const ROTATION: u64 = 0x06ce_5ebb_76ff_85ab;
const POCKET_CROWN: u64 = 0xef3c_b26a_7655_0d92;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ParkPlantKind {
    Oak,
    Birch,
    Elm,
    Shrub,
    Flowers,
    GroundCover,
}

impl ParkPlantKind {
    pub const fn is_tree(self) -> bool {
        matches!(self, Self::Oak | Self::Birch | Self::Elm)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkPlant {
    pub at: Point,
    pub kind: ParkPlantKind,
    pub variant: u8,
    /// One turn is 256 increments. Independent of admission and form.
    pub yaw: u8,
    /// Maximum horizontal projection measured from the center of the world cell.
    pub radius_dm: u8,
    pub height_dm: u8,
}

fn specimen(site: u64, at: Point, kind: ParkPlantKind, radius_dm: u8, height_dm: u8) -> ParkPlant {
    ParkPlant {
        at,
        kind,
        variant: (sample(site, FORM, at.x, at.y) >> 56) as u8,
        yaw: (sample(site, ROTATION, at.x, at.y) >> 56) as u8,
        radius_dm,
        height_dm,
    }
}

pub(super) fn compact_birch(
    seed: u64,
    center: Point,
    kind: ParkKind,
    gates: [Point; 2],
    pavilion: Option<ParkPavilion>,
    surfaces: &mut BTreeMap<Point, TractTile>,
) -> Option<(Point, BTreeMap<Point, ParkPlant>)> {
    const RADIUS_DM: u8 = 14;
    const HEIGHT_DM: u8 = 42;
    let site = sample(seed, ANCHOR, center.x, center.y);
    let allowed = |p| {
        matches!(
            surfaces.get(&p),
            Some(TractTile::Planting | TractTile::Lawn)
        ) && pavilion.is_none_or(|roof| roof.roof_cell(p).is_none())
    };
    let root = surfaces
        .iter()
        .filter(|&(&p, _)| envelope_clear(p, i32::from(RADIUS_DM), allowed))
        .max_by_key(|&(&p, &tile)| {
            (
                tile == TractTile::Planting,
                clearance_squared(p, allowed),
                sample(site, POCKET_CROWN, p.x, p.y),
            )
        })
        .map(|(&p, _)| p)?;
    surfaces.insert(root, TractTile::Planting);
    let make = |at, role, radius, height| specimen(site, at, role, radius, height);
    let mut plants =
        BTreeMap::from([(root, make(root, ParkPlantKind::Birch, RADIUS_DM, HEIGHT_DM))]);
    beds::fit(site, kind, gates, pavilion, surfaces, &mut plants, make);
    Some((root, plants))
}

pub(super) fn fit(
    seed: u64,
    version: u32,
    center: Point,
    kind: ParkKind,
    gates: [Point; 2],
    pavilion: Option<ParkPavilion>,
    surfaces: &mut BTreeMap<Point, TractTile>,
) -> BTreeMap<Point, ParkPlant> {
    let site = sample(seed, ANCHOR, center.x, center.y);
    let mut ranked: Vec<_> = surfaces
        .iter()
        .filter(|&(_, &tile)| tile == TractTile::Planting)
        .map(|(&p, _)| (sample(site, ANCHOR, p.x, p.y), p))
        .collect();
    ranked.sort_unstable();
    let make = |at, role, radius, height| specimen(site, at, role, radius, height);

    let mut planting: BTreeMap<Point, ParkPlant> = BTreeMap::new();
    let mut trees = Vec::new();
    for (rank, p) in ranked {
        let (role, radius, height) = match kind {
            ParkKind::VillageGreen => (ParkPlantKind::Oak, 22, 47),
            ParkKind::FormalGarden => (ParkPlantKind::Birch, 15, 44),
            ParkKind::NeighborhoodSquare if rank & 1 == 0 => (ParkPlantKind::Oak, 19, 40),
            ParkKind::NeighborhoodSquare => (ParkPlantKind::Birch, 15, 42),
        };
        let limit = match kind {
            ParkKind::VillageGreen => 3,
            ParkKind::FormalGarden => 5,
            ParkKind::NeighborhoodSquare => 4,
        };
        if trees.len() < limit
            && gates.iter().all(|&g| distance_squared(p, g) >= 25)
            && trees.iter().all(|&other| distance_squared(p, other) >= 25)
            && clear_envelope(p, i32::from(radius), pavilion, surfaces)
        {
            trees.push(p);
            planting.insert(p, make(p, role, radius, height));
        } else if version < PARK_PLANTING_FIT_REGION_GENERATOR_VERSION {
            // A former planted obstacle retains visible low volume.
            planting.insert(p, make(p, ParkPlantKind::Shrub, 4, 6 + (rank % 4) as u8));
        }
    }

    // Earlier parks authored one-metre beds near paths. When those beds
    // cannot host a crown, search the interior lawns at a smaller scale.
    // Reserve only the trunk cell; public walks and their visibility stay fixed.
    if trees.len() < 2 {
        let (canopy, radius, height) = match kind {
            ParkKind::VillageGreen => (ParkPlantKind::Oak, 17, 42),
            ParkKind::FormalGarden => (ParkPlantKind::Birch, 13, 39),
            ParkKind::NeighborhoodSquare => (ParkPlantKind::Birch, 14, 42),
        };
        let mut lawn: Vec<_> = surfaces
            .iter()
            .filter(|&(_, &tile)| tile == TractTile::Lawn)
            .map(|(&p, _)| (sample(site, LAWN_ANCHOR, p.x, p.y), p))
            .collect();
        lawn.sort_unstable();
        for (_, p) in lawn {
            if gates.iter().all(|&g| distance_squared(p, g) >= 25)
                && trees.iter().all(|&other| distance_squared(p, other) >= 25)
                && clear_envelope(p, i32::from(radius), pavilion, surfaces)
            {
                trees.push(p);
                surfaces.insert(p, TractTile::Planting);
                planting.insert(p, make(p, canopy, radius, height));
                if trees.len() == 2 {
                    break;
                }
            }
        }
    }

    if version >= PARK_PLANTING_FIT_REGION_GENERATOR_VERSION {
        beds::fit(site, kind, gates, pavilion, surfaces, &mut planting, make);
        return planting;
    }

    let beds: Vec<_> = planting.keys().copied().collect();
    for (&p, &tile) in surfaces.iter() {
        if tile != TractTile::Lawn || pavilion.is_some_and(|roof| roof.roof_cell(p).is_some()) {
            continue;
        }
        if (-1..=1).any(|y| {
            (-1..=1).any(|x| {
                matches!(
                    surfaces.get(&Point::new(p.x + x, p.y + y)),
                    Some(TractTile::ParkBench { .. })
                )
            })
        }) {
            continue;
        }

        let nearest = beds
            .iter()
            .map(|&bed| distance_squared(p, bed))
            .min()
            .unwrap_or(u32::MAX);
        let rank = sample(site, UNDERSTORY, p.x, p.y);
        if nearest > 8 || rank % 9 >= if nearest <= 2 { 7 } else { 3 } {
            continue;
        }
        let role = if kind == ParkKind::FormalGarden || rank >> 32 & 3 == 0 {
            ParkPlantKind::Flowers
        } else {
            ParkPlantKind::GroundCover
        };
        planting.insert(p, make(p, role, 4, 2 + (rank % 3) as u8));
    }
    planting
}

fn distance_squared(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).pow(2) + a.y.abs_diff(b.y).pow(2)
}

fn clear_envelope(
    p: Point,
    radius_dm: i32,
    pavilion: Option<ParkPavilion>,
    surfaces: &BTreeMap<Point, TractTile>,
) -> bool {
    envelope_clear(p, radius_dm, |q| {
        matches!(
            surfaces.get(&q),
            Some(TractTile::Lawn | TractTile::Planting)
        ) && pavilion.is_none_or(|roof| roof.roof_cell(q).is_none())
    })
}
