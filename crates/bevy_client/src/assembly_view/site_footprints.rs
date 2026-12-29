//! Project the neighbouring streets and parcels once per chunk. Terrain,
//! grass, architecture and tree placement query the same signed cell centres.
use worldgen::{
    CHUNK_SIZE, ChunkCoord, OrientedBox, Point, RigidInteriorFrame, regional::RegionalWorld,
};

/// The meadow builder looks this far outside the chunk for banks and dunes.
pub(super) const MARGIN: i32 = 7;
const SIDE: usize = (CHUNK_SIZE + MARGIN * 2) as usize;
const _: () = assert!(SIDE <= u64::BITS as usize);

pub(crate) struct SiteFootprints {
    corner: Point,
    rows: [u64; SIDE],
}

impl SiteFootprints {
    pub(crate) fn collect(region: Option<&RegionalWorld>, coord: ChunkCoord) -> Self {
        let origin = coord.origin();
        let mut sites = Self {
            corner: Point::new(origin.x - MARGIN, origin.y - MARGIN),
            rows: [0; SIDE],
        };
        let Some(region) = region.filter(|r| r.features().pcg_v2) else {
            return sites;
        };
        for dz in -1..=1 {
            for dx in -1..=1 {
                let neighbour = ChunkCoord::new(coord.x + dx, coord.y + dz);
                for plan in region.rotated_interiors_in_chunk(neighbour) {
                    sites.building(plan.frame.obb, 1.8);
                    if let Some(patio) = plan.patio_obb {
                        sites.building(patio, 1.4);
                    }
                }
                for plan in region.outer_rural_interiors_in_chunk(neighbour) {
                    sites.building(plan.frame.obb, 2.6);
                    if let Some(porch) = plan.porch_obb {
                        sites.building(porch, 2.2);
                    }
                }
                for lane in region.outer_rural_lanes_in_chunk(neighbour) {
                    let radius = f64::from(lane.curb.half_width_m + 1.35);
                    for sample in &lane.samples {
                        sites.disk([sample.pos[0], sample.pos[2]], radius);
                    }
                }
                for plot in region.outer_rural_crop_plots_in_chunk(neighbour) {
                    sites.building(plot.plot_obb, 1.6);
                }
                for batch in region.sku_atlas_batches_in_chunk(neighbour) {
                    if batch.interior_class == worldgen::DefaultTownInteriorClass::CivicInterior
                        && (batch.building_id & 0xFFFF_FFFF) == 0xC171_C001
                    {
                        sites.dispensary(batch.anchor_tile);
                    }
                }
            }
        }
        sites
    }

    pub(crate) fn contains(&self, p: Point) -> bool {
        let x = (p.x - self.corner.x) as usize;
        let z = (p.y - self.corner.y) as usize;
        x < SIDE && z < SIDE && self.rows[z] & (1 << x) != 0
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.iter().all(|&row| row == 0)
    }

    fn dispensary(&mut self, anchor: Point) {
        self.building(
            OrientedBox {
                center: [f64::from(anchor.x) + 0.5, f64::from(anchor.y) + 0.5],
                half_extents: [8.2, 6.2],
                angle_rad: 0.,
            },
            0.,
        );
    }

    fn building(&mut self, obb: OrientedBox, pad: f64) {
        let frame = RigidInteriorFrame::new(obb);
        let [a, b] = obb.half_extents.map(|h| h + pad);
        self.mark(obb.center, a + b, |world| {
            let [u, v] = frame.world_to_local(world);
            u.abs() <= a && v.abs() <= b
        });
    }

    fn disk(&mut self, center: [f64; 2], r: f64) {
        self.mark(center, r, |[x, z]| {
            (x - center[0]).powi(2) + (z - center[1]).powi(2) <= r * r
        });
    }

    fn mark(&mut self, center: [f64; 2], extent: f64, inside: impl Fn([f64; 2]) -> bool) {
        // Round bounds outward. Only the exact centre test can claim a cell.
        let start = [
            f64::from(self.corner.x) + 0.5,
            f64::from(self.corner.y) + 0.5,
        ];
        let axis =
            |d: f64| (d - extent).floor() as usize..((d + extent + 1.).ceil() as usize).min(SIDE);
        let cols = axis(center[0] - start[0]);
        for z in axis(center[1] - start[1]) {
            for x in cols.clone() {
                let bit = 1 << x;
                if self.rows[z] & bit == 0 && inside([start[0] + x as f64, start[1] + z as f64]) {
                    self.rows[z] |= bit;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_chunk_and_halo_use_the_same_centres_for_lanes_buildings_and_civic_halls() {
        for c in [
            ChunkCoord::new(-4, -3),
            ChunkCoord::new(-1, 0),
            ChunkCoord::new(22, -52),
        ] {
            let start = c.origin();
            let x = f64::from(start.x);
            let z = f64::from(start.y);
            let hall = Point::new(start.x, start.y + CHUNK_SIZE);
            let plan = OrientedBox {
                center: [x + 22., z - 1.25],
                half_extents: [8.7, 3.],
                angle_rad: 0.55,
            };
            let mut sites = SiteFootprints::collect(None, c);
            assert!(sites.is_empty());
            sites.dispensary(hall);
            sites.building(plan, 2.6);
            sites.disk([x + 9., z + 8.5], 2.5);
            for j in -MARGIN..CHUNK_SIZE + MARGIN {
                for i in -MARGIN..CHUNK_SIZE + MARGIN {
                    let p = Point::new(start.x + i, start.y + j);
                    let world = [f64::from(p.x) + 0.5, f64::from(p.y) + 0.5];
                    let [a, b] = RigidInteriorFrame::new(plan).world_to_local(world);
                    let room = a.abs() <= 8.7 + 2.6 && b.abs() <= 3. + 2.6;
                    let civic = (p.x - hall.x).abs() <= 8 && (p.y - hall.y).abs() <= 6;
                    let lane = (f64::from(i) - 8.5).hypot(f64::from(j) - 8.) <= 2.5;
                    assert_eq!(sites.contains(p), room || civic || lane, "{p:?}");
                }
            }
        }
    }
}
