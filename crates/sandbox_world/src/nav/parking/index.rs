//! Read-side snapshots for streaming, play and navigation. A boarding,
//! drop-off or new space copies only the changed chunk and the directory
//! of shared chunk handles, and only when another reader holds a snapshot.
use super::{ParkedVehicle, ParkingBay, ParkingRecords, VehicleKind};
use rustc_hash::FxHashMap;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use worldgen::{ChunkCoord, Point};

#[derive(Clone, Debug, Default)]
struct ParkingChunk {
    bays: BTreeMap<(Point, VehicleKind), u32>,
    // Include the ID to preserve the lowest-ID tie break of older saves.
    parked: BTreeMap<(Point, u32), ParkedVehicle>,
}

#[derive(Clone, Debug, Default)]
pub struct ParkingIndex {
    chunks: Arc<FxHashMap<ChunkCoord, Arc<ParkingChunk>>>,
    // Keep only IDs here. The ledger owns the live poses. A movement tick
    // never touches the static obstacles or copies a reader's snapshot.
    active: Arc<BTreeSet<u32>>,
}

fn neighbor(center: ChunkCoord, n: usize) -> ChunkCoord {
    ChunkCoord::new(center.x + (n % 3) as i32 - 1, center.y + (n / 3) as i32 - 1)
}

impl ParkingIndex {
    /// Checks whether cached local views can be reused without any refresh.
    pub fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.chunks, &other.chunks)
    }

    pub(super) fn from_records(records: &ParkingRecords) -> Self {
        let mut index = Self::default();
        for bay in records.bays.values() {
            index.insert_bay(*bay);
        }
        for vehicle in records.vehicles.values() {
            index.insert(*vehicle);
        }
        index
    }

    fn chunk_mut(&mut self, coord: ChunkCoord) -> &mut ParkingChunk {
        Arc::make_mut(Arc::make_mut(&mut self.chunks).entry(coord).or_default())
    }

    pub(super) fn insert_bay(&mut self, bay: ParkingBay) {
        self.chunk_mut(bay.at.chunk())
            .bays
            .entry((bay.at, bay.kind))
            .or_insert(bay.id);
    }

    pub(super) fn insert(&mut self, car: ParkedVehicle) {
        if car.in_use_by.is_none() {
            self.chunk_mut(car.parked_at.chunk())
                .parked
                .insert((car.parked_at, car.id), car);
        } else {
            Arc::make_mut(&mut self.active).insert(car.id);
        }
    }

    pub(super) fn remove(&mut self, car: ParkedVehicle) {
        if car.in_use_by.is_some() {
            Arc::make_mut(&mut self.active).remove(&car.id);
            return;
        }
        let coord = car.parked_at.chunk();
        let chunk = self.chunk_mut(coord);
        chunk.parked.remove(&(car.parked_at, car.id));
        if chunk.bays.is_empty() && chunk.parked.is_empty() {
            Arc::make_mut(&mut self.chunks).remove(&coord);
        }
    }

    pub(super) fn active_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.active.iter().copied()
    }

    pub fn bay_at(&self, point: Point, kind: VehicleKind) -> Option<u32> {
        self.chunks
            .get(&point.chunk())?
            .bays
            .get(&(point, kind))
            .copied()
    }

    pub fn any_bay_at(&self, p: Point) -> bool {
        self.chunks.get(&p.chunk()).is_some_and(|chunk| {
            chunk
                .bays
                .range((p, VehicleKind::Bicycle)..=(p, VehicleKind::Ferry))
                .next()
                .is_some()
        })
    }

    /// Avoid materialising a street merely to test an unoccupied field.
    pub(crate) fn may_have_parked_neighbor(&self, at: Point) -> bool {
        if self.chunks.is_empty() {
            return false;
        }
        let lo = Point::new(at.x - 3, at.y - 3).chunk();
        let hi = Point::new(at.x + 3, at.y + 3).chunk();
        (lo.y..=hi.y).any(|y| {
            (lo.x..=hi.x).any(|x| {
                self.chunks
                    .get(&ChunkCoord::new(x, y))
                    .is_some_and(|c| !c.parked.is_empty())
            })
        })
    }

    pub fn parked_at(&self, p: Point) -> impl Iterator<Item = &ParkedVehicle> {
        self.chunks
            .get(&p.chunk())
            .into_iter()
            .flat_map(move |chunk| chunk.parked.range((p, 0)..=(p, u32::MAX)).map(|(_, v)| v))
    }

    pub fn parked_in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = &ParkedVehicle> {
        self.chunks
            .get(&coord)
            .into_iter()
            .flat_map(|c| c.parked.values())
    }

    /// Deterministic local query. Iterates only the chunks in reach.
    pub fn parked_near(&self, center: Point, radius: u32) -> impl Iterator<Item = &ParkedVehicle> {
        let low = Point::new(
            center.x.saturating_sub_unsigned(radius),
            center.y.saturating_sub_unsigned(radius),
        )
        .chunk();
        let high = Point::new(
            center.x.saturating_add_unsigned(radius),
            center.y.saturating_add_unsigned(radius),
        )
        .chunk();
        // An unbounded radius is a legitimate "all known vehicles" query.
        // Never visit an empty world-sized rectangle for a sparse save.
        let direct = radius <= 256;
        let local = direct
            .then_some(low.y..=high.y)
            .into_iter()
            .flatten()
            .flat_map(move |y| (low.x..=high.x).map(move |x| ChunkCoord::new(x, y)));
        let mut sparse = Vec::new();
        if !direct {
            sparse.extend(
                self.chunks
                    .keys()
                    .copied()
                    .filter(|c| (low.y..=high.y).contains(&c.y) && (low.x..=high.x).contains(&c.x)),
            );
            sparse.sort_unstable_by_key(|c| (c.y, c.x));
        }
        local
            .chain(sparse)
            .flat_map(|coord| self.parked_in_chunk(coord))
            .filter(move |v| {
                v.parked_at
                    .x
                    .abs_diff(center.x)
                    .max(v.parked_at.y.abs_diff(center.y))
                    <= radius
            })
    }

    pub(crate) fn same_neighborhood(&self, current: &Self, center: ChunkCoord) -> bool {
        (0..9).all(|i| {
            let owner = neighbor(center, i);
            match (self.chunks.get(&owner), current.chunks.get(&owner)) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        })
    }

    /// Retain a cached neighborhood only while every contributing owner
    /// chunk has the same snapshot. Driving and steady frames are O(1).
    pub(crate) fn sync_cache<T>(
        &mut self,
        current: &Self,
        cache: &mut crate::nav::BoundedLru<ChunkCoord, T>,
    ) {
        if self.same_snapshot(current) {
            return;
        }
        cache.retain(|&center, _| self.same_neighborhood(current, center));
        *self = current.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        agents::AgentId,
        nav::{BoundedLru, ParkingLedger},
    };
    #[test]
    fn leaving_a_space_invalidates_only_its_neighborhood_and_driving_does_no_work() {
        let mut ledger = ParkingLedger::default();
        let at = Point::new(-1, 23);
        let id = ledger.ensure_curb_vehicle(at, 1, VehicleKind::Car);
        let mut before = ledger.index().clone();
        let mut view = BoundedLru::new(20);
        for cy in -1..=1 {
            for cx in -2..=0 {
                view.insert(ChunkCoord::new(cx, cy), 1);
            }
        }
        let remote = ChunkCoord::new(500, 500);
        view.insert(remote, 2);
        assert!(ledger.board_vehicle(id, AgentId(0)));
        assert_eq!(before.parked_at(at).count(), 1);
        before.sync_cache(ledger.index(), &mut view);
        assert_eq!(view.len(), 1);
        assert_eq!(view.get(&remote), Some(&2));
        assert!(before.parked_at(at).next().is_none());
        for dx in 0..1000 {
            assert!(ledger.update_vehicle_pose(id, Point::new(at.x + dx, at.y), 1));
            assert!(ledger.index().same_snapshot(&before));
        }
        let dest = remote.origin();
        assert!(ledger.alight_vehicle(id, dest, None));
        before.sync_cache(ledger.index(), &mut view);
        assert!(view.is_empty());
        assert_eq!(ledger.vehicle_at(dest).map(|v| v.id), Some(id));
    }

    #[test]
    fn spatial_queries_are_equivalent_to_ordered_records_through_moves_and_restore() {
        let mut records = ParkingLedger::default();
        for i in -75i32..=75 {
            let at = Point::new(i * 13, (i * i) % 43 - 21);
            records.discover_curb(at, 1, VehicleKind::Car, None);
        }
        for id in (0..150).step_by(3) {
            assert!(records.board_vehicle(id, AgentId(id)));
            if id % 2 == 0 {
                assert!(records.alight_vehicle(id, Point::new(-4, id as i32 - 73), None));
            }
        }
        let bytes = serde_json::to_vec(&records).expect("serialize");
        let restored: ParkingLedger = serde_json::from_slice(&bytes).expect("deserialize");
        assert_eq!(
            bytes,
            serde_json::to_vec(&restored).expect("stable records")
        );
        for ledger in [&records, &restored] {
            assert!(
                ledger
                    .active_vehicles()
                    .eq(ledger.vehicles.values().filter(|v| v.in_use_by.is_some()))
            );
            for center in [Point::new(0, 0), Point::new(-24, -24), Point::new(921, 5)] {
                for radius in [0, 1, 2, 23, 24, 25, 50, 108, 256, 257, u32::MAX] {
                    let mut indexed: Vec<_> = ledger
                        .index()
                        .parked_near(center, radius)
                        .map(|v| v.id)
                        .collect();
                    indexed.sort_unstable();
                    let expected: Vec<_> = ledger
                        .vehicles
                        .values()
                        .filter(|v| {
                            v.in_use_by.is_none()
                                && v.parked_at.x.abs_diff(center.x) <= radius
                                && v.parked_at.y.abs_diff(center.y) <= radius
                        })
                        .map(|v| v.id)
                        .collect();
                    assert_eq!(indexed, expected);
                }
            }
            for car in ledger.vehicles.values() {
                let at = car.parked_at;
                assert_eq!(
                    ledger.vehicle_at(at),
                    ledger
                        .vehicles
                        .values()
                        .find(|v| v.parked_at == at && v.in_use_by.is_none())
                );
            }
        }
    }
}
