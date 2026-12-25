//! Fit a second, independently entered frontage within an admitted street face.

use crate::{Point, district::urban_apartments, region::SettlementKind, sample};

use super::{
    RegionalWorld, TractParcel, UrbanAtlas, UrbanDistrict, UrbanDwellingRelocation, index_donor,
    site::Grid,
};
use crate::regional::{TractParcelKind, tract::site::within};

const PROGRAM: u64 = 0x61e4_a784_378f_0a12;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanDensityFitStats {
    pub medium_districts: usize,
    pub selected: usize,
    pub rejected_geometry: usize,
    pub rejected_donors: usize,
    pub activated: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct DenseFrontage {
    pub block: usize,
    waypoints: [Point; 4],
    relocations: Vec<UrbanDwellingRelocation>,
}

impl DenseFrontage {
    pub(super) fn walk(&self) -> impl Iterator<Item = Point> + '_ {
        std::iter::once(self.waypoints[0]).chain(self.waypoints.windows(2).flat_map(|edge| {
            let [a, b] = [edge[0], edge[1]];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            (1..=dx.abs() + dy.abs())
                .map(move |i| Point::new(a.x + i * dx.signum(), a.y + i * dy.signum()))
        }))
    }

    pub(super) fn walk_contains(&self, point: Point) -> bool {
        self.waypoints.windows(2).any(|edge| {
            let [a, b] = [edge[0], edge[1]];
            (a.x.min(b.x)..=a.x.max(b.x)).contains(&point.x)
                && (a.y.min(b.y)..=a.y.max(b.y)).contains(&point.y)
        })
    }

    pub(super) fn relocations(&self) -> impl Iterator<Item = UrbanDwellingRelocation> + '_ {
        self.relocations.iter().copied()
    }
}

impl UrbanAtlas {
    pub(super) fn fit_density(&mut self, world: &RegionalWorld) {
        for site in &mut self.sites {
            if site.grid.block_depth == 38 {
                continue;
            }
            let Some(stats) = self
                .stats
                .iter_mut()
                .find(|s| s.tier == site.tier)
                .map(|s| &mut s.density)
            else {
                continue;
            };
            stats.medium_districts += 1;
            let draw = sample(world.seed, PROGRAM, site.id.x, site.id.y);
            let threshold = if site.tier == SettlementKind::Metro {
                80
            } else {
                60
            };
            if draw % 100 >= threshold {
                continue;
            }
            stats.selected += 1;
            let block = ((draw >> 8) & 1) as usize;
            let Some((parcels, waypoints)) = fit_frontage(world.seed, site, block) else {
                stats.rejected_geometry += 1;
                continue;
            };
            let units: Vec<_> = parcels
                .iter()
                .flat_map(|parcel| {
                    let id = parcel.id;
                    parcel.plan_ref().into_iter().flat_map(move |plan| {
                        plan.dwellings.iter().map(move |unit| (id, unit.entrance))
                    })
                })
                .collect();
            let Some(&anchor) = world
                .atlas
                .settlements()
                .iter()
                .find(|a| a.id == site.settlement)
            else {
                continue;
            };
            let donors =
                world
                    .tracts
                    .select_donors(world, anchor, site.grid.origin, units.len(), |id| {
                        self.donors.contains(&id)
                    });
            if donors.len() != units.len() {
                stats.rejected_donors += 1;
                continue;
            }
            let relocations: Vec<_> = units
                .into_iter()
                .zip(donors)
                .map(|((building, entrance), lot)| {
                    UrbanDwellingRelocation::new(building, entrance, lot)
                })
                .collect();
            for &relocation in &relocations {
                index_donor(&mut self.donors, &mut self.donor_chunks, relocation);
            }
            site.parcels.extend(parcels);
            site.density = Some(DenseFrontage {
                block,
                waypoints,
                relocations,
            });
            stats.activated += 1;
        }
    }
}

fn fit_frontage(
    seed: u64,
    site: &UrbanDistrict,
    block: usize,
) -> Option<([TractParcel; 2], [Point; 4])> {
    let grid = site.grid;
    let [dx, dy] = grid.forward;
    let inward = if block == 0 { -1 } else { 1 };
    let forward = [dx * inward, dy * inward];
    let center = grid.front + grid.block_depth;
    let door_row = center + inward * 8;
    let waypoints = cross_walk(grid, block);
    let mut proposals = Vec::new();
    let mut footprints = std::collections::BTreeSet::new();
    let coverage = site.block_coverage(block)?;
    let mut footprint_m2 = coverage.footprint_m2;
    for x in [-17, 16] {
        let id = grid.at(x, door_row);
        let rank = sample(seed, PROGRAM.rotate_left(17), id.x, id.y);
        let width = 25 + (rank % 5) as i32;
        let depth = 25 + ((rank >> 8) % 3) as i32;
        let levels = if rank.is_multiple_of(7) { 3 } else { 2 };
        let plan = urban_apartments(seed, id, forward, [width, depth], levels);
        if !plan.tiles.iter().all(|&p| {
            within(p, site.blocks[block].min, site.blocks[block].max)
                && site
                    .parcels
                    .iter()
                    .all(|parcel| !within(p, parcel.min, parcel.max))
                && footprints.insert(p)
        }) {
            return None;
        }
        footprint_m2 += plan.tiles.len();
        // The wide front threshold walk joins the two existing cross-street sidewalk rows.
        let approach = grid.at(x, door_row - inward);
        let path = grid.rect(x - 1, center + inward * 6, x + 1, door_row - inward);
        let min = Point::new(
            plan.tiles.iter().map(|p| p.x).min()?.min(path.0.x),
            plan.tiles.iter().map(|p| p.y).min()?.min(path.0.y),
        );
        let max = Point::new(
            (plan.tiles.iter().map(|p| p.x).max()? + 1).max(path.1.x),
            (plan.tiles.iter().map(|p| p.y).max()? + 1).max(path.1.y),
        );
        proposals.push(TractParcel {
            id,
            kind: TractParcelKind::Home,
            donor: None,
            approach,
            forward,
            min,
            max,
            path,
            plan: Some(plan),
            compact: None,
            donor_lot: None,
        });
    }
    if !(coverage.face_m2 * 20..=coverage.face_m2 * 35).contains(&(footprint_m2 * 100)) {
        return None;
    }
    let dense = DenseFrontage {
        block,
        waypoints,
        relocations: Vec::new(),
    };
    if dense
        .walk()
        .any(|p| footprints.contains(&p) || site.parcel_at(p).is_some())
    {
        return None;
    }
    Some((proposals.try_into().ok()?, waypoints))
}

fn cross_walk(grid: Grid, index: usize) -> [Point; 4] {
    let left = -grid.half_width;
    let right = grid.half_width;
    if index == 0 {
        // Turn around the back of the existing service building, outside its parcel.
        let quiet = grid.front + grid.block_depth / 2 - 10;
        let across = grid.front + 33;
        [
            grid.at(left + 5, quiet),
            grid.at(left + 19, quiet),
            grid.at(left + 19, across),
            grid.at(right - 5, across),
        ]
    } else {
        let across = grid.back() - 33;
        [
            grid.at(left + 5, across),
            grid.at(left + 19, across),
            grid.at(left + 20, across),
            grid.at(right - 5, across),
        ]
    }
}
