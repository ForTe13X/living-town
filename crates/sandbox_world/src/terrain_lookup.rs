//! Read-only parcel and surface queries for a single world. A resident
//! can cross thousands of cells beyond the player's streamed chunks.
//! Pages are populated per question and evict as a unit. The live world
//! still applies doors, parked vehicles, occupancy and taken supplies.
use crate::{Sandbox, Tile, WorldSource, nav::BoundedLru};
use parking_lot::Mutex;
use std::hash::Hash;
use std::sync::{Arc, OnceLock};
use worldgen::{
    Point,
    storeys::{FloorEdge, StoreyPosition},
};

const SIDE: i32 = 8;
const SHARDS: usize = 32;
const PAGES: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    block: Point,
    pinned: Option<Point>,
}

#[derive(Default)]
struct Cell {
    owner: OnceLock<Option<Point>>,
    town: OnceLock<bool>,
    // Streamed chunks and point queries are independent generator entry
    // points. Warming either must never override the other's projection.
    terrain: [OnceLock<Tile>; 2],
}

type Page = [Cell; (SIDE * SIDE) as usize];
type Pages = Mutex<BoundedLru<Key, Arc<Page>>>;

const EDGES: usize = 16_384;
const LATCHES: usize = 2_048;
type Link = (StoreyPosition, Point, Option<Point>);
type Memo<K, V> = OnceLock<Mutex<BoundedLru<K, V>>>;

/// The absence of a wall or latch is as reusable as a hit. Never hold
/// the index lock while entering another generator or a floor plan.
fn remember<K: Copy + Eq + Hash, V: Copy>(
    memo: &Memo<K, V>,
    capacity: usize,
    key: K,
    lookup: impl FnOnce() -> V,
) -> V {
    let index = memo.get_or_init(|| Mutex::new(BoundedLru::new(capacity)));
    if let Some(&answer) = index.lock().get(&key) {
        return answer;
    }
    let answer = lookup();
    index.lock().insert(key, answer);
    answer
}

#[derive(Default)]
pub(super) struct TerrainLookup {
    pub(super) routes: OnceLock<crate::transit::watch::RouteMap>,
    pages: OnceLock<Box<[Pages]>>,
    edges: [Memo<Link, Option<FloorEdge>>; SHARDS],
    latches: Memo<StoreyPosition, Option<Point>>,
}

impl TerrainLookup {
    // Keep direction. A signed plan is selected at the origin, and a
    // neighbouring parcel can supply a different floor at the same level.
    pub(super) fn edge(
        &self,
        from: Point,
        to: Point,
        level: i8,
        pinned: Option<Point>,
        lookup: impl FnOnce() -> Option<FloorEdge>,
    ) -> Option<FloorEdge> {
        let key = (StoreyPosition { point: from, level }, to, pinned);
        let shard = (from.x as usize ^ (from.y as usize).wrapping_mul(17)) % SHARDS;
        remember(&self.edges[shard], EDGES / SHARDS, key, lookup)
    }

    /// Only the generated private side. Access, key holders and lock
    /// state remain live and are checked after resolving this position.
    pub(super) fn remote_latch(
        &self,
        at: StoreyPosition,
        lookup: impl FnOnce() -> Option<Point>,
    ) -> Option<Point> {
        remember(&self.latches, LATCHES, at, lookup)
    }

    #[inline]
    fn query<T>(&self, at: Point, pinned: Option<Point>, get: impl FnOnce(&Cell) -> T) -> T {
        let pages = self.pages.get_or_init(|| {
            (0..SHARDS)
                .map(|_| Mutex::new(BoundedLru::new(PAGES / SHARDS)))
                .collect()
        });
        let block = Point::new(at.x.div_euclid(SIDE), at.y.div_euclid(SIDE));
        let key = Key { block, pinned };
        let shard = (block.x as usize ^ (block.y as usize).wrapping_mul(17)) % SHARDS;
        let page = {
            let mut list = pages[shard].lock();
            match list.get(&key) {
                Some(page) => Arc::clone(page),
                None => {
                    let page = Arc::new(std::array::from_fn(|_| Cell::default()));
                    list.insert(key, Arc::clone(&page));
                    page
                }
            }
        };
        // Generation may enter another page or block on another reader.
        // It runs after releasing the index lock.
        get(&page[(at.y.rem_euclid(SIDE) * SIDE + at.x.rem_euclid(SIDE)) as usize])
    }
}

impl Sandbox {
    pub(super) fn generated_owner(&self, at: Point) -> Option<Point> {
        if matches!(self.worldgen(), WorldSource::Expedition(_)) {
            return self.generator.building_id_at(at);
        }
        self.terrain_lookup.query(at, None, |cell| {
            *cell.owner.get_or_init(|| self.generator.building_id_at(at))
        })
    }

    pub(super) fn town_cell(&self, point: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        let pin = self.pinned_legacy_building();
        region.features().non_grid_towns
            && self.terrain_lookup.query(point, pin, |cell| {
                *cell
                    .town
                    .get_or_init(|| region.active_town_building_at(point, pin).is_some())
            })
    }

    pub(super) fn projected_tile(&self, point: Point) -> Tile {
        let WorldSource::Region(region) = self.worldgen() else {
            return self.raw_base_tile(point);
        };
        let streamed = self
            .resident
            .get(&point.chunk())
            .and_then(|chunk| chunk.tile(point));
        let pin = self.pinned_legacy_building();
        self.terrain_lookup.query(point, pin, |cell| {
            *cell.terrain[usize::from(streamed.is_some())].get_or_init(|| {
                if region.features().non_grid_towns || region.features().megaprojects {
                    match streamed {
                        Some(tile) => region.project_ground(point, tile, pin).0,
                        None => region.projected_ground_at(point, pin),
                    }
                } else {
                    streamed.unwrap_or_else(|| region.tile(point))
                }
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Feature;
    use worldgen::regional::RegionalWorld;

    #[test]
    fn static_partitions_keep_direction_storey_and_pinned_plan_separate() {
        use worldgen::storeys::FloorEdgeKind;
        let table = TerrainLookup::default();
        let a = Point::new(-17, 49);
        let b = Point::new(-16, 49);
        let door = FloorEdge {
            a,
            b,
            kind: FloorEdgeKind::Door { anchor: b },
        };
        assert_eq!(table.edge(a, b, 1, None, || Some(door)), Some(door));
        for (start, end, level, pin) in [
            (b, a, 1, None),
            (a, b, 1, Some(b)),
            (a, b, -1, None),
            (a, b, 0, None),
            (a, Point::new(-17, 48), 1, None),
        ] {
            assert_eq!(table.edge(start, end, level, pin, || None), None);
            assert_eq!(table.edge(start, end, level, pin, || Some(door)), None);
        }
        assert_eq!(table.edge(a, b, 1, None, || None), Some(door));
        let at = StoreyPosition { point: b, level: 1 };
        assert_eq!(table.remote_latch(at, || Some(a)), Some(a));
        assert_eq!(
            table.remote_latch(StoreyPosition { level: 2, ..at }, || None),
            None
        );
        assert_eq!(table.remote_latch(at, || None), Some(a));
    }

    #[test]
    fn distant_reads_streaming_and_pinned_scenery_keep_their_own_surfaces() {
        for seed in [42, 573114, 99173] {
            let region = RegionalWorld::load_or_build_cached(seed, 400).expect("region");
            let at = region.non_grid_start_point();
            let door = (-90..=90)
                .flat_map(|y| (-90..=90).map(move |x| Point::new(at.x + x, at.y + y)))
                .filter_map(|p| region.building_id_at(p))
                .find(|&d| {
                    region.is_legacy_building_suppressed(d, None)
                        && region.tile(d).feature == Some(Feature::Door)
                        && region.fitted_deck_at(d).is_none()
                })
                .expect("replaced legacy entrance");
            let mut world = Sandbox::from_source(WorldSource::Region(Box::new(region)));
            let plain = world.projected_tile(door);
            assert_ne!(plain.feature, Some(Feature::Door));
            assert_eq!(world.effective_building_id_at(door), None);
            let distant = world.scenery_snapshot();
            world.pinned_legacy_building = Some(door);
            assert_eq!(world.effective_building_id_at(door), Some(door));
            assert_eq!(world.tile(door).feature, Some(Feature::Door));
            assert_eq!(distant.projected_tile(door), plain);
            let chunk = world.generator.chunk(door.chunk());
            world.resident.insert(door.chunk(), chunk);
            let streamed = world.tile(door);
            assert_eq!(streamed.feature, Some(Feature::Door));
            world.pinned_legacy_building = None;
            assert_eq!(world.projected_tile(door), plain);
            assert_eq!(world.scenery_snapshot().projected_tile(door), plain);
            world.resident.clear();
            assert_eq!(world.projected_tile(door), plain);
        }
    }

    #[test]
    fn a_page_fills_only_the_requested_cells_and_evicts_within_its_shard() {
        let table = TerrainLookup::default();
        let p = Point::new(-1, -SIDE);
        let owner = |at, id| table.query(at, None, |cell| *cell.owner.get_or_init(|| id));
        assert_eq!(owner(p, Some(p)), Some(p));
        assert_eq!(owner(Point::new(-2, -SIDE), None), None);
        assert_eq!(owner(p, None), Some(p));
        for i in 1..=PAGES / SHARDS {
            let remote = Point::new(p.x + (i * SHARDS) as i32 * SIDE, p.y);
            assert_eq!(owner(remote, Some(remote)), Some(remote));
        }
        assert_eq!(owner(p, None), None);
    }
}
