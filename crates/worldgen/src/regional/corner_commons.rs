//! Small public spaces on unclaimed corners of the ordinary district grid.

use std::{collections::BTreeMap, sync::Arc};

use rustc_hash::FxHashMap;

use crate::{ChunkCoord, Point, Terrain, district::Rect, sample};

use super::{
    Block, BuildingLot, District, Ground, RegionalWorld, Settlement, block_cache::BlockCache,
    landscape::envelope_clear,
};

const CORNER_ORDER: u64 = 0x1370_aacd_e768_452e;
const PLANT_LAYOUT: u64 = 0x6c37_6124_ed95_a842;
const MAX_CORNER_EDGE: u32 = 23;
const TREE_RADIUS_DM: u8 = 15;
const FITS: [(i32, i32); 8] = [
    (14, 10),
    (10, 14),
    (12, 9),
    (9, 12),
    (10, 8),
    (8, 10),
    (9, 7),
    (7, 9),
];
const INWARD: [[i32; 2]; 4] = [[1, 1], [-1, 1], [-1, -1], [1, -1]];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CornerCommonsTile {
    Paving,
    Lawn,
    Planting,
    Bench,
    Tree,
}

impl CornerCommonsTile {
    pub const fn blocks(self) -> bool {
        matches!(self, Self::Bench | Self::Tree)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CornerCommons {
    /// The center of the paved landing.
    pub id: Point,
    pub settlement: u32,
    pub min: Point,
    /// Exclusive map bounds including only the new parcel.
    pub max: Point,
    /// Existing sidewalk cells on perpendicular street faces.
    pub entrances: [Point; 2],
    pub bench: Point,
    /// The direction of the bench's working side, north through west.
    pub bench_facing: u8,
    pub bench_stand: Point,
    pub tree: Point,
    pub tree_radius_dm: u8,
    cells: BTreeMap<Point, CornerCommonsTile>,
}

impl CornerCommons {
    pub fn tile(&self, point: Point) -> Option<CornerCommonsTile> {
        self.cells.get(&point).copied()
    }

    pub fn cells(&self) -> impl Iterator<Item = (Point, CornerCommonsTile)> + '_ {
        self.cells.iter().map(|(&point, &role)| (point, role))
    }
}

pub(super) type CornerCommonsCache = BlockCache<Arc<[Arc<CornerCommons>]>>;

impl RegionalWorld {
    pub fn corner_commons_at(
        &self,
        point: Point,
    ) -> Option<(Arc<CornerCommons>, CornerCommonsTile)> {
        let cache = self.corner_commons.as_ref()?;
        let anchor = self.atlas.sample(point)?.settlement?;
        let district = self.district(anchor);
        let block = district.block_at(point);
        if !near_corner(block, point) || district.ground(block, point) != Ground::Yard {
            return None;
        }
        self.corner_commons_on(cache, district, anchor, block)?
            .iter()
            .find_map(|site| site.tile(point).map(|role| (Arc::clone(site), role)))
    }

    pub fn corner_commons_in_chunk(&self, coord: ChunkCoord) -> Vec<Arc<CornerCommons>> {
        let Some(cache) = self.corner_commons.as_ref() else {
            return Vec::new();
        };
        let min = coord.origin();
        let max = Point::new(min.x + crate::CHUNK_SIZE, min.y + crate::CHUNK_SIZE);
        let mut sites = Vec::new();
        for anchor in self
            .atlas
            .settlements_in_rect(min, Point::new(max.x - 1, max.y - 1))
        {
            let district = self.district(anchor);
            for block in district.blocks_in_chunk(coord) {
                if !corner_intersects(block, min, max) {
                    continue;
                }
                if let Some(fitted) = self.corner_commons_on(cache, district, anchor, block) {
                    sites.extend(
                        fitted
                            .iter()
                            .filter(|site| site.cells.keys().any(|p| p.chunk() == coord))
                            .cloned(),
                    );
                }
            }
        }
        sites.sort_unstable_by_key(|site| site.id);
        sites
    }

    fn corner_commons_on(
        &self,
        cache: &CornerCommonsCache,
        district: District,
        anchor: Settlement,
        block: Block,
    ) -> Option<Arc<[Arc<CornerCommons>]>> {
        cache.fit((anchor.id, block.key), || {
            let lots: Vec<_> = self
                .live_lots_in(district, block, anchor, block.rect.min, block.rect.max)
                .collect();
            if lots.is_empty() {
                return None;
            }
            let mut yard = FxHashMap::default();
            let mut sidewalk = FxHashMap::default();
            let probe = |p, ground| {
                let cells = match ground {
                    Ground::Yard => &mut yard,
                    Ground::Sidewalk => &mut sidewalk,
                    Ground::Street => return None,
                };
                *cells.entry(p).or_insert_with(|| {
                    self.corner_commons_grade(district, anchor, block, &lots, p, ground)
                })
            };
            let fit = fit_block(self.seed(), district, anchor, block, probe)?;
            Some(Arc::from([Arc::new(fit)]))
        })
    }

    fn corner_commons_grade(
        &self,
        district: District,
        anchor: Settlement,
        block: Block,
        lots: &[BuildingLot],
        point: Point,
        ground: Ground,
    ) -> Option<u16> {
        let land = self.atlas.sample(point)?;
        if land.settlement?.id != anchor.id
            || district.block_at(point).key != block.key
            || district.ground(block, point) != ground
            || !self.atlas.is_dry_ground(point)
            || lots.iter().any(|&lot| protects_lot(lot, point))
            || self.projected_site_tile(point, land.elevation_m).is_some()
            || self.studio_at_envelope(point).is_some()
            || self.tracts.donor_at(point).is_some()
            || self.urban.donor_at(point).is_some()
            || self.frontage_yard_at(point).is_some()
            || self.residential_front_garden_at(point).is_some()
            || self.urban_verge_plant_at(point).is_some()
        {
            return None;
        }
        let tile = self.unfitted_corner_tile(point);
        let expected = if ground == Ground::Yard {
            Terrain::Grass
        } else {
            Terrain::Pavement
        };
        if tile.terrain != expected
            || tile.feature.is_some()
            || self.unfitted_corner_ground_blocks_at(point)
        {
            return None;
        }
        // A driveway crossing can look like ordinary sidewalk in the base
        // raster. Both entrance rows must stay on the public through-walk.
        if ground == Ground::Sidewalk
            && (self.driveway_tile(point, land, tile).is_some()
                || self.commercial_pavement(point, land)
                || self.parking_pavement_at(point))
        {
            return None;
        }
        Some(land.elevation_m)
    }
}

fn protects_lot(lot: BuildingLot, point: Point) -> bool {
    let shell = lot.rect();
    if (shell.min.x - 1..=shell.max.x).contains(&point.x)
        && (shell.min.y - 1..=shell.max.y).contains(&point.y)
    {
        return true;
    }
    let approach = lot.outward_from_door(1);
    let dx = approach.x - lot.door.x;
    let dy = approach.y - lot.door.y;
    let x = point.x - lot.door.x;
    let y = point.y - lot.door.y;
    let outward = x * dx + y * dy;
    let across = x * dy - y * dx;
    ((0..=14).contains(&outward) && across.abs() <= 1)
        || point.x.abs_diff(lot.service.x) + point.y.abs_diff(lot.service.y) <= 2
}

fn near_corner(block: Block, point: Point) -> bool {
    point
        .x
        .abs_diff(block.rect.min.x)
        .min(point.x.abs_diff(block.rect.max.x))
        < MAX_CORNER_EDGE
        && point
            .y
            .abs_diff(block.rect.min.y)
            .min(point.y.abs_diff(block.rect.max.y))
            < MAX_CORNER_EDGE
}

fn corner_intersects(block: Block, min: Point, max: Point) -> bool {
    INWARD.into_iter().any(|inward| {
        let origin = intersection(block, inward);
        let extent = offset(
            origin,
            inward,
            MAX_CORNER_EDGE as i32,
            MAX_CORNER_EDGE as i32,
        );
        bounds(origin, extent).intersects(min, max)
    })
}

fn intersection(block: Block, [x, y]: [i32; 2]) -> Point {
    Point::new(
        if x > 0 {
            block.rect.min.x
        } else {
            block.rect.max.x
        },
        if y > 0 {
            block.rect.min.y
        } else {
            block.rect.max.y
        },
    )
}

fn offset(origin: Point, [x, y]: [i32; 2], u: i32, v: i32) -> Point {
    Point::new(origin.x + x * u, origin.y + y * v)
}

fn bounds(a: Point, b: Point) -> Rect {
    Rect {
        min: Point::new(a.x.min(b.x), a.y.min(b.y)),
        max: Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
    }
}

fn fit_block(
    seed: u64,
    district: District,
    anchor: Settlement,
    block: Block,
    mut probe: impl FnMut(Point, Ground) -> Option<u16>,
) -> Option<CornerCommons> {
    let first = sample(
        seed ^ u64::from(anchor.id),
        CORNER_ORDER,
        block.key.x,
        block.key.y,
    ) as usize
        % 4;
    for (width, depth) in FITS {
        for step in 0..4 {
            let inward = INWARD[(first + step) % 4];
            let intersection = intersection(block, inward);
            let Some(edge) = (3..=8).find(|&d| {
                district.ground(block, offset(intersection, inward, d, d)) == Ground::Yard
            }) else {
                continue;
            };
            let origin = offset(intersection, inward, edge, edge);
            let plot = Plot {
                origin,
                inward,
                width,
                depth,
            };
            if let Some(site) = plot.fit(seed, anchor.id, &mut probe) {
                return Some(site);
            }
        }
    }
    None
}

#[derive(Clone, Copy)]
struct Plot {
    origin: Point,
    inward: [i32; 2],
    width: i32,
    depth: i32,
}

impl Plot {
    fn at(self, u: i32, v: i32) -> Point {
        offset(self.origin, self.inward, u, v)
    }

    fn fit(
        self,
        seed: u64,
        settlement: u32,
        probe: &mut impl FnMut(Point, Ground) -> Option<u16>,
    ) -> Option<CornerCommons> {
        let u_gate = ((self.width - 1) / 2).clamp(3, 5);
        let v_gate = ((self.depth - 1) / 2).clamp(3, 5);
        let id = self.at(u_gate, v_gate);
        let entrances = [self.at(-1, v_gate), self.at(u_gate, -1)];
        let bench = self.at(u_gate + 1, v_gate);
        let bench_stand = id;
        let mut cells = BTreeMap::new();
        let mut tree_candidates = Vec::new();
        let mut low = u16::MAX;
        let mut high = 0;
        // Each entrance meets both rows of the existing sidewalk across the
        // same two-metre clear width as its paved branch in the parcel.
        for d in [-2, -1] {
            for cross in [-1, 0] {
                for point in [self.at(d, v_gate + cross), self.at(u_gate + cross, d)] {
                    let h = probe(point, Ground::Sidewalk)?;
                    low = low.min(h);
                    high = high.max(h);
                }
            }
        }
        for u in 0..self.width {
            for v in 0..self.depth {
                // The chamfer leaves the deeper facing plot alone and breaks
                // the long back edge of the planting band.
                if u + v >= self.width + self.depth - 4 {
                    continue;
                }
                let point = self.at(u, v);
                let h = probe(point, Ground::Yard)?;
                low = low.min(h);
                high = high.max(h);
                let paved = u <= u_gate + 1 && (v_gate - 1..=v_gate).contains(&v)
                    || v <= v_gate + 1 && (u_gate - 1..=u_gate).contains(&u);
                let role = if point == bench {
                    CornerCommonsTile::Bench
                } else if paved {
                    CornerCommonsTile::Paving
                } else if u >= self.width - 2 || v >= self.depth - 2 {
                    CornerCommonsTile::Planting
                } else {
                    CornerCommonsTile::Lawn
                };
                if !paved
                    && u.min(v) >= 2
                    && point.x.abs_diff(bench.x) + point.y.abs_diff(bench.y) >= 3
                {
                    tree_candidates.push((
                        -(u.min(v)),
                        -(u + v),
                        sample(seed, PLANT_LAYOUT, point.x, point.y),
                        point,
                    ));
                }
                cells.insert(point, role);
            }
        }
        if high - low > 1 {
            return None;
        }
        tree_candidates.sort_unstable();
        let tree = tree_candidates
            .into_iter()
            .map(|(.., point)| point)
            .find(|&point| {
                envelope_clear(point, i32::from(TREE_RADIUS_DM), |p| {
                    cells.contains_key(&p) && p != bench
                })
            })?;
        cells.insert(tree, CornerCommonsTile::Tree);
        let extent = bounds(self.origin, self.at(self.width - 1, self.depth - 1));
        Some(CornerCommons {
            id,
            settlement,
            min: extent.min,
            max: extent.max,
            entrances,
            bench,
            bench_facing: if self.inward[0] > 0 { 3 } else { 1 },
            bench_stand,
            tree,
            tree_radius_dm: TREE_RADIUS_DM,
            cells,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use super::*;

    #[test]
    fn mirrored_compact_plots_keep_both_sidewalk_mouths_and_bench_clear() {
        for inward in INWARD {
            let plot = Plot {
                origin: Point::new(-29, 31),
                inward,
                width: 9,
                depth: 7,
            };
            let mut sidewalks = BTreeSet::new();
            let fit = plot
                .fit(731, 4, &mut |p, ground| {
                    if ground == Ground::Sidewalk {
                        sidewalks.insert(p);
                    }
                    Some(41)
                })
                .unwrap();
            assert_eq!(sidewalks.len(), 8);
            assert!(
                fit.entrances
                    .iter()
                    .all(|p| sidewalks.contains(p) && fit.tile(*p).is_none())
            );
            assert_eq!(fit.tile(fit.bench), Some(CornerCommonsTile::Bench));
            assert_eq!(fit.tile(fit.tree), Some(CornerCommonsTile::Tree));
            assert_eq!(fit.tile(fit.bench_stand), Some(CornerCommonsTile::Paving));
            assert!(
                fit.cells()
                    .any(|(_, tile)| tile == CornerCommonsTile::Planting)
            );
            assert!(fit.cells().all(|(p, _)| {
                Rect {
                    min: fit.min,
                    max: fit.max,
                }
                .contains(p)
            }));

            let mut available = BTreeSet::from(fit.entrances);
            available.extend(
                fit.cells()
                    .filter_map(|(p, tile)| (tile == CornerCommonsTile::Paving).then_some(p)),
            );
            let mut visited = BTreeSet::from([fit.entrances[0]]);
            let mut queue = VecDeque::from([fit.entrances[0]]);
            while let Some(point) = queue.pop_front() {
                for (x, y) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let next = Point::new(point.x + x, point.y + y);
                    if available.contains(&next) && visited.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            assert_eq!(visited, available);
        }
    }

    #[test]
    fn an_occupied_clearance_cell_or_a_steep_sidewalk_rejects_the_whole_plot() {
        let plot = Plot {
            origin: Point::new(16, 16),
            inward: [1, 1],
            width: 12,
            depth: 9,
        };
        let blocked = plot.at(1, 1);
        assert!(
            plot.fit(42, 5, &mut |p, _| (p != blocked).then_some(40))
                .is_none()
        );
        assert!(
            plot.fit(42, 5, &mut |_, ground| Some(
                if ground == Ground::Sidewalk { 42 } else { 40 }
            ))
            .is_none()
        );
    }
}
