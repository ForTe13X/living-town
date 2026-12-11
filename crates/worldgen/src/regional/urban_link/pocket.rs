//! Place a second public garden on the finished first block's meadow.

use std::collections::BTreeSet;

use crate::{ChunkCoord, Point, Terrain};

use super::{RegionalWorld, TractParcel, TractTile, UrbanDistrict, within};
use crate::regional::{
    NeighborhoodPark, ParkPlant, TractParcelKind, landscape::envelope_clear,
    urban_verges::UrbanBlockEdge,
};

const CORNER_SETBACK: i32 = 7;
const FITS: [(i32, i32); 4] = [(12, 8), (12, 6), (10, 6), (8, 6)];

impl UrbanDistrict {
    pub fn pocket_green(&self) -> Option<&NeighborhoodPark> {
        self.pocket_green.as_ref()
    }

    /// The district's original commons first, followed by the fitted pocket.
    pub fn parks(&self) -> impl Iterator<Item = &NeighborhoodPark> {
        self.park.iter().chain(&self.pocket_green)
    }

    /// Resolve the park owning a surface or signed sidewalk entrance.
    pub fn park_at(&self, point: Point) -> Option<&NeighborhoodPark> {
        self.parks()
            .find(|park| park.entrances.contains(&point) || park.tile(point).is_some())
    }
}

pub(super) fn fit(world: &RegionalWorld, district: &UrbanDistrict) -> Option<NeighborhoodPark> {
    let primary = district.park.as_ref()?;
    let block = district.blocks[0];
    let prior_plants = existing_plants(world, district);
    let reserved_mouths: Vec<_> = district
        .crossings()
        .iter()
        .flat_map(|crossing| crossing.entry.into_iter().chain(crossing.exit()))
        .chain(primary.entrances)
        .chain(district.accesses)
        .collect();
    for (width, depth) in FITS {
        for setback in 0..=4 {
            for edge in UrbanBlockEdge::of_block(block) {
                for start in CORNER_SETBACK..=edge.length - width - CORNER_SETBACK {
                    let plot = Plot {
                        edge,
                        start,
                        setback,
                        width,
                        depth,
                    };
                    if let Some(park) = plot.fit(world, district, &prior_plants, &reserved_mouths) {
                        return Some(park);
                    }
                }
            }
        }
    }
    None
}

// The maximum existing crown is smaller than three metres. Include roots
// outside the first block and across its adjacent signed chunk boundaries.
fn existing_plants(world: &RegionalWorld, district: &UrbanDistrict) -> Vec<ParkPlant> {
    let block = district.blocks[0];
    let min = Point::new(block.min.x - 3, block.min.y - 3).chunk();
    let max = Point::new(block.max.x + 3, block.max.y + 3).chunk();
    let mut plants = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            plants.extend_from_slice(world.urban_verge_plants_in_chunk(ChunkCoord::new(x, y)));
        }
    }
    plants.extend(
        district
            .park
            .iter()
            .flat_map(NeighborhoodPark::plants)
            .copied(),
    );
    plants
}

struct Plot {
    edge: UrbanBlockEdge,
    start: i32,
    setback: i32,
    width: i32,
    depth: i32,
}

impl Plot {
    fn fit(
        self,
        world: &RegionalWorld,
        district: &UrbanDistrict,
        prior_plants: &[ParkPlant],
        reserved_mouths: &[Point],
    ) -> Option<NeighborhoodPark> {
        let Self {
            edge,
            start,
            setback,
            width,
            depth,
        } = self;
        let block = district.blocks[0];
        let front = edge.at(start, setback);
        let rear = edge.at(start + width - 1, setback + depth - 1);
        let min = Point::new(front.x.min(rear.x), front.y.min(rear.y));
        let max = Point::new(front.x.max(rear.x) + 1, front.y.max(rear.y) + 1);
        if min.x < block.min.x || min.y < block.min.y || max.x > block.max.x || max.y > block.max.y
        {
            return None;
        }
        let offsets = [start + width / 4, start + width - 1 - width / 4];
        if !offsets.into_iter().all(|u| edge.has_curb(district, u)) {
            return None;
        }
        let gates = offsets.map(|u| edge.at(u, -1));
        let outer_walk = offsets.map(|u| edge.at(u, -2));
        let connectors: BTreeSet<_> = offsets
            .into_iter()
            .flat_map(|u| (0..setback).map(move |d| edge.at(u, d)))
            .collect();
        let body = (min.x..max.x).flat_map(|x| (min.y..max.y).map(move |y| Point::new(x, y)));
        let interior = body.clone().chain(connectors.iter().copied());
        if !interior.clone().all(|p| {
            district.tile(p) == Some(TractTile::Meadow)
                && !district
                    .parcels
                    .iter()
                    .any(|parcel| within(p, parcel.min, parcel.max))
        }) {
            return None;
        }

        let protects = |p| !within(p, min, max) && !connectors.contains(&p) && !gates.contains(&p);
        if !prior_plants
            .iter()
            .all(|plant| envelope_clear(plant.at, i32::from(plant.radius_dm), protects))
        {
            return None;
        }
        let final_cells: Vec<_> = interior
            .map(|p| (p, Terrain::Grass))
            .chain(
                gates
                    .into_iter()
                    .chain(outer_walk)
                    .map(|p| (p, Terrain::Pavement)),
            )
            .collect();
        if !clear_ground(world, district, &final_cells, reserved_mouths) {
            return None;
        }

        let commons = TractParcel {
            id: edge.at(start + width / 2, setback),
            kind: TractParcelKind::Commons,
            donor: None,
            approach: gates[0],
            forward: edge.inward,
            min,
            max,
            compact: None,
            plan: None,
            donor_lot: None,
            path: (min, min),
        };
        let green = NeighborhoodPark::fit_commons(
            world.seed(),
            world.version(),
            district.tier,
            &district.parcels,
            &commons,
            |p| district.tile(p),
            Some(|p: Point| {
                reserved_mouths
                    .iter()
                    .any(|&gate| gate.x.abs_diff(p.x).pow(2) + gate.y.abs_diff(p.y).pow(2) < 36)
            }),
        )?;
        (green.entrances == gates && green.entrance_steps().iter().all(Option::is_some))
            .then_some(green)
    }
}

fn clear_ground(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    cells: &[(Point, Terrain)],
    mouths: &[Point],
) -> bool {
    let mut low = u16::MAX;
    let mut high = u16::MIN;
    for &(p, terrain) in cells {
        let tile = world.tile(p);
        if tile.terrain != terrain
            || tile.feature.is_some()
            || district.crossing_at(p).is_some()
            || mouths.contains(&p)
            || world.ground_detail_blocks_at(p)
            || world.parking_pavement_at(p)
            || world.residential_drive_at(p).is_some()
        {
            return false;
        }
        let Some(ground) = world.atlas().sample(p) else {
            return false;
        };
        if ground.water {
            return false;
        }
        low = low.min(ground.elevation_m);
        high = high.max(ground.elevation_m);
        if high - low > 1 {
            return false;
        }
    }
    let chunks: BTreeSet<_> = cells.iter().map(|(p, _)| p.chunk()).collect();
    for chunk in chunks {
        let drives = world.district_driveways_in_chunk(chunk);
        let yards = world.frontage_yards_in_chunk(chunk);
        if cells
            .iter()
            .filter(|(p, _)| p.chunk() == chunk)
            .any(|&(p, _)| {
                drives.iter().any(|drive| drive.paved(p))
                    || yards.iter().any(|yard| yard.parking_pavement_at(p))
            })
        {
            return false;
        }
    }
    true
}
