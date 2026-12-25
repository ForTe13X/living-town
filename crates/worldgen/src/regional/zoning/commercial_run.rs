//! Extend secondary commercial demand from a junction along each supported curb.
use super::{District, RegionalWorld, Settlement};
use crate::{Point, Terrain, sample};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

const STREET_USE: u64 = 0xcc9a_713a_0dec_6a31;
const ARM_PROBE: u32 = 12;
const MAX_LENGTH: u32 = 210;

/// Inclusive east-west extent on one signed side of a secondary street.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CommercialStreetRun {
    pub junction: Point,
    pub west: Point,
    pub east: Point,
    /// Negative on the north side and positive on the south side.
    pub sidewalk_offset: i32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct CommercialStreetRuns(FxHashMap<Point, [Option<CommercialStreetRun>; 2]>);

impl CommercialStreetRuns {
    pub(super) fn plan(world: &RegionalWorld) -> Self {
        // Freeze the admitted public surfaces before later parcel fits modify the atlas.
        let fitted: Vec<(Point, [Option<CommercialStreetRun>; 2])> = world
            .atlas
            .settlements()
            .par_iter()
            .flat_map_iter(|&anchor| {
                let district = world.district(anchor);
                let mut local = Vec::new();
                for junction in district.collector_junctions() {
                    let draw = sample(
                        world.seed ^ u64::from(anchor.id),
                        STREET_USE,
                        junction.x,
                        junction.y,
                    );
                    if let Some(sides) =
                        fit_junction(junction, district.sidewalk_offset(), draw, |p| {
                            street_surface(world, anchor, p)
                        })
                        && sides.iter().any(Option::is_some)
                    {
                        local.push((junction, sides));
                    }
                }
                local
            })
            .collect();
        let mut runs = FxHashMap::default();
        for (junction, sides) in fitted {
            runs.insert(junction, sides);
        }
        Self(runs)
    }

    pub(super) fn for_address(
        &self,
        district: District,
        address: Point,
        street: Point,
    ) -> Option<CommercialStreetRun> {
        let junction = district.collector_junction(street)?;
        if street.x.abs_diff(junction.x) > MAX_LENGTH || address.y == street.y {
            return None;
        }
        let sides = self.0.get(&junction)?;
        let run = sides[usize::from(address.y > street.y)]?;
        (run.west.x..=run.east.x).contains(&street.x).then_some(run)
    }
}

fn street_surface(
    world: &RegionalWorld,
    anchor: Settlement,
    point: Point,
) -> Option<(Terrain, u16)> {
    let sample = world.atlas.sample(point)?;
    if sample.water || sample.settlement?.id != anchor.id {
        return None;
    }
    let tile = world
        .site_tile(point, sample.elevation_m)
        .unwrap_or_else(|| world.compose(point, sample, None));
    tile.feature
        .is_none()
        .then_some((tile.terrain, sample.elevation_m))
}

fn fit_junction(
    junction: Point,
    sidewalk: i32,
    draw: u64,
    surface: impl Fn(Point) -> Option<(Terrain, u16)>,
) -> Option<[Option<CommercialStreetRun>; 2]> {
    let road = |p| {
        let (terrain, height) = surface(p)?;
        (terrain == Terrain::Road).then_some(height)
    };
    let arm = |dx, dy| {
        walked_extent(junction, dx, dy, ARM_PROBE, |p| road(p).map(|h| (h, h))) == ARM_PROBE
    };
    let across = i32::from(arm(-1, 0)) + i32::from(arm(1, 0));
    let along = i32::from(arm(0, -1)) + i32::from(arm(0, 1));
    if across + along < 3 {
        return None;
    }

    let favored_side = (draw & 1) as usize;
    // A shared junction can support a longer run on one face and a shorter
    // run across the street. Each face also has its own west-east balance.
    Some(std::array::from_fn(|side| {
        let offset = if side == 0 { -sidewalk } else { sidewalk };
        let budget = if side == favored_side {
            104 + ((draw >> 1) % 107) as u32
        } else {
            32 + ((draw >> 9) % 59) as u32
        };
        let west_budget = budget * (25 + ((draw >> (17 + side * 8)) % 51) as u32) / 100;
        let heights = |p: Point| {
            let center = road(p)?;
            let (terrain, edge) = surface(Point::new(p.x, p.y + offset))?;
            (matches!(terrain, Terrain::Pavement | Terrain::Road) && center.abs_diff(edge) <= 1)
                .then_some((center, edge))
        };
        let west = walked_extent(junction, -1, 0, west_budget, heights);
        let east = walked_extent(junction, 1, 0, budget - west_budget, heights);
        (west + east >= 20).then_some(CommercialStreetRun {
            junction,
            west: Point::new(junction.x - west as i32, junction.y),
            east: Point::new(junction.x + east as i32, junction.y),
            sidewalk_offset: offset,
        })
    }))
}

fn walked_extent(
    origin: Point,
    dx: i32,
    dy: i32,
    budget: u32,
    heights: impl Fn(Point) -> Option<(u16, u16)>,
) -> u32 {
    let Some(mut before) = heights(origin) else {
        return 0;
    };
    for metres in 1..=budget {
        let point = Point::new(origin.x + dx * metres as i32, origin.y + dy * metres as i32);
        let Some(after) = heights(point) else {
            return metres - 1;
        };
        if before.0.abs_diff(after.0) > 1 || before.1.abs_diff(after.1) > 1 {
            return metres - 1;
        }
        before = after;
    }
    budget
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disconnected_crossing_cannot_anchor_a_run() {
        let street = |p: Point| (p.y == 0).then_some((Terrain::Road, 10));
        assert!(fit_junction(Point::new(0, 0), 3, 0, street).is_none());
    }

    #[test]
    fn each_face_stops_at_its_own_first_interruption() {
        let street = |p: Point| match (p.x, p.y) {
            (0, _) | (_, 0) => Some((Terrain::Road, 10)),
            (x, -3) if x <= -16 => Some((Terrain::Pavement, 12)),
            (11, 3) => None,
            (_, -3 | 3) => Some((Terrain::Pavement, 10)),
            _ => None,
        };
        let [north, south] = fit_junction(Point::new(0, 0), 3, 0, street).unwrap();
        assert_eq!(north.unwrap().west.x, -15);
        assert_eq!(south, None);
    }
}
