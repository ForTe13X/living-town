//! Clear space is owned by the threshold, even when the vehicle's
//! centre belongs to another chunk. The same reservation applies to
//! generation, a proposed stop, and a bicycle left after a commute.
use super::RegionalWorld;
use crate::{ChunkCoord, OrientedBox, Point, obb_overlaps_sat};
use std::sync::Arc;

impl RegionalWorld {
    fn entry_clearances(&self, coord: ChunkCoord, pinned: Option<Point>) -> Arc<[OrientedBox]> {
        self.street_cache
            .thresholds
            .get_or_init((coord, pinned), || {
                let mut clearances = Vec::new();
                // Every legal approach on the older grid touches a cardinal
                // neighbour of the door. Some facades have a separate shop.
                let mut grid = |door: Point| {
                    if door.chunk() == coord {
                        clearances.push(OrientedBox {
                            center: [f64::from(door.x), f64::from(door.y)],
                            half_extents: [1.35; 2],
                            angle_rad: 0.,
                        });
                    }
                };
                for plan in self.active_buildings_in_chunk(coord, pinned) {
                    grid(plan.door);
                    if let Some(front) = plan.storefront {
                        grid(front.entrance);
                    }
                }
                // The renderer owns each building by its centre. Its door can
                // be in another chunk, so query the intersecting spatial bins.
                self.non_grid_towns.for_each_building_near(
                    coord.origin(),
                    crate::CHUNK_SIZE + 2,
                    |b| {
                        let door = b.door_world;
                        if door.chunk() != coord
                            || b.use_kind == crate::regional::ParcelUse::PocketPark
                            || pinned
                                .is_some_and(|id| self.non_grid_building_overlaps_legacy(b, id))
                        {
                            return;
                        }
                        let dx = f64::from(b.approach_world.x - door.x) * 0.5;
                        let dz = f64::from(b.approach_world.y - door.y) * 0.5;
                        clearances.push(OrientedBox {
                            center: [f64::from(door.x) + dx, f64::from(door.y) + dz],
                            half_extents: [dx.hypot(dz) + 0.4, 0.5],
                            angle_rad: dz.atan2(dx),
                        });
                    },
                );
                clearances.into()
            })
    }

    /// The whole parked footprint must leave the walk from the door to
    /// the public side clear for a pedestrian in both directions.
    pub fn obstructs_entrance(&self, body: OrientedBox, pinned: Option<Point>) -> bool {
        let [x, z] = body.center;
        let reach = body.half_extents[0].hypot(body.half_extents[1]) + 2.;
        let lo = Point::new((x - reach).floor() as i32, (z - reach).floor() as i32).chunk();
        let hi = Point::new((x + reach).ceil() as i32, (z + reach).ceil() as i32).chunk();
        (lo.y..=hi.y).any(|y| {
            (lo.x..=hi.x).any(|x| {
                self.entry_clearances(ChunkCoord::new(x, y), pinned)
                    .iter()
                    .any(|&entry| obb_overlaps_sat(body, entry, 0.))
            })
        })
    }
}
