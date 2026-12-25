//! Connect the two interior footways across the shared urban cross street.

use super::{HALF, RegionalWorld, TractTile, UrbanDistrict};
use crate::{Point, Terrain};

const ROAD_WIDTH: i32 = 2 * HALF + 1;

/// Two adjacent pedestrian lanes sharing the carriageway with vehicles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanCrossing {
    /// The two sidewalk squares adjoining the road on the first block's side.
    pub entry: [Point; 2],
    /// From the first block towards the second.
    pub heading: [i32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UrbanCrossingTile {
    Road { heading: [i32; 2] },
    Ramp { toward_road: [i32; 2] },
}

impl UrbanCrossing {
    /// The two corresponding sidewalk squares across the road.
    pub fn exit(self) -> [Point; 2] {
        self.entry.map(|p| offset(p, self.heading, ROAD_WIDTH + 1))
    }

    pub fn road_cells(self) -> impl Iterator<Item = Point> {
        self.entry
            .into_iter()
            .flat_map(move |p| (1..=ROAD_WIDTH).map(move |i| offset(p, self.heading, i)))
    }

    pub(super) fn tile(self, point: Point) -> Option<UrbanCrossingTile> {
        let [dx, dy] = self.heading;
        let first = self.entry[0];
        if first.x.abs_diff(point.x) > ROAD_WIDTH as u32 + 1
            || first.y.abs_diff(point.y) > ROAD_WIDTH as u32 + 1
        {
            return None;
        }
        let x = point.x - first.x;
        let y = point.y - first.y;
        if !(0..=1).contains(&(x * dy - y * dx)) {
            return None;
        }
        match x * dx + y * dy {
            0 => Some(UrbanCrossingTile::Ramp {
                toward_road: self.heading,
            }),
            1..=ROAD_WIDTH => Some(UrbanCrossingTile::Road {
                heading: self.heading,
            }),
            depth if depth == ROAD_WIDTH + 1 => Some(UrbanCrossingTile::Ramp {
                toward_road: [-dx, -dy],
            }),
            _ => None,
        }
    }
}

impl UrbanDistrict {
    pub fn crossings(&self) -> &[UrbanCrossing] {
        &self.crossings
    }

    pub fn crossing_at(&self, point: Point) -> Option<UrbanCrossingTile> {
        self.crossings
            .iter()
            .find_map(|crossing| crossing.tile(point))
    }

    /// Existing walks plus the portions of the roads signed for a crossing.
    pub fn pedestrian_surface(&self, point: Point) -> bool {
        matches!(
            self.tile(point),
            Some(TractTile::Sidewalk | TractTile::Path)
        ) || matches!(
            self.crossing_at(point),
            Some(UrbanCrossingTile::Road { .. })
        )
    }
}

pub(super) fn fit(world: &RegionalWorld, site: &UrbanDistrict) -> Vec<UrbanCrossing> {
    let grid = site.grid;
    let street = grid.front + grid.block_depth;
    // Reserve the two interior junction corners for turning traffic. Test
    // both ends independently against the final network and land projections.
    [-1, 1]
        .into_iter()
        .filter_map(|side| {
            [11, 12, 10, 13, 14, 15, 16]
                .into_iter()
                .map(|setback| (grid.half_width - setback) * side)
                .map(|x| UrbanCrossing {
                    entry: [x, x + 1].map(|x| grid.at(x, street - HALF - 1)),
                    heading: grid.forward,
                })
                .find(|crossing| fits(world, site, *crossing))
        })
        .collect()
}

pub(super) fn fits(world: &RegionalWorld, site: &UrbanDistrict, crossing: UrbanCrossing) -> bool {
    let exit = crossing.exit();
    let approaches = crossing.entry.map(|p| offset(p, crossing.heading, -1));
    let departures = exit.map(|p| offset(p, crossing.heading, 1));
    let walks = approaches
        .into_iter()
        .chain(crossing.entry)
        .chain(exit)
        .chain(departures)
        .map(|p| (p, TractTile::Sidewalk, Terrain::Pavement));
    let lanes = crossing
        .road_cells()
        .map(|p| (p, TractTile::Street, Terrain::Road));
    let mut lowest = u16::MAX;
    let mut highest = u16::MIN;
    for (point, role, terrain) in walks.chain(lanes) {
        if site.tile(point) != Some(role) {
            return false;
        }
        let tile = world.tile(point);
        if tile.terrain != terrain
            || tile.feature.is_some()
            || world.ground_detail_blocks_at(point)
            || world.parking_pavement_at(point)
            || world.residential_drive_at(point).is_some()
            || (terrain == Terrain::Pavement
                && (world
                    .frontage_yards_in_chunk(point.chunk())
                    .iter()
                    .any(|yard| yard.parking_pavement_at(point))
                    || world
                        .district_driveways_in_chunk(point.chunk())
                        .iter()
                        .any(|drive| drive.paved(point))))
        {
            return false;
        }
        let Some(land) = world.atlas().sample(point) else {
            return false;
        };
        if land.water {
            return false;
        }
        lowest = lowest.min(land.elevation_m);
        highest = highest.max(land.elevation_m);
    }
    highest - lowest <= 1
}

fn offset(p: Point, heading: [i32; 2], steps: i32) -> Point {
    Point::new(p.x + heading[0] * steps, p.y + heading[1] * steps)
}
