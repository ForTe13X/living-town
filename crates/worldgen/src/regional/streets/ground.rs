//! Ownership of the old district ground under an organic town.
//! A compact, immutable mask replaces separate renderer and routing tests.
//! Surveyed regional approaches overlie retained highways at the outer end.
use super::{ChunkCoord, Point, RegionalWorld, Terrain, tile_inside_non_grid_footprint_padded};
use crate::CHUNK_SIZE;
use std::sync::Arc;

const WORDS: usize = (CHUNK_SIZE as usize * CHUNK_SIZE as usize).div_ceil(64);

#[derive(Default)]
pub struct StreetFootprint {
    footprint: [u64; WORDS],
    hardscape: [u64; WORDS],
}

impl StreetFootprint {
    /// Query points in this chunk using integer tile centres.
    pub fn covers(&self, point: Point, terrain: Terrain) -> bool {
        let x = point.x.rem_euclid(CHUNK_SIZE);
        let z = point.y.rem_euclid(CHUNK_SIZE);
        let i = (z * CHUNK_SIZE + x) as usize;
        let bits = if matches!(terrain, Terrain::Road | Terrain::Pavement | Terrain::Floor) {
            &self.hardscape
        } else {
            &self.footprint
        };
        bits[i / 64] & (1 << (i % 64)) != 0
    }

    fn build(region: &RegionalWorld, coord: ChunkCoord) -> Self {
        let mut cover = Self::default();
        if !region.features().non_grid_towns {
            return cover;
        }
        let mut roads = region.non_grid_road_edges_in_chunk(coord);
        let mut parcels = region.non_grid_parcels_in_chunk(coord);
        let active = !roads.is_empty() || !parcels.is_empty();
        let core = region.chunk_inside_non_grid_town_core(coord);
        if !active && !core {
            return cover;
        }
        // At the outer edge an adjoining parcel can still cover the
        // legacy road shoulder. Adjacent chunks may repeat a street.
        if !active {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let cc = ChunkCoord::new(coord.x + dx, coord.y + dz);
                    roads.extend(region.non_grid_road_edges_in_chunk(cc));
                    parcels.extend(region.non_grid_parcels_in_chunk(cc));
                }
            }
            if roads.is_empty() && parcels.is_empty() {
                return cover;
            }
        }
        let origin = coord.origin();
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let i = (z * CHUNK_SIZE + x) as usize;
                let p = Point::new(origin.x + x, origin.y + z);
                let bit = 1 << (i % 64);
                if active && tile_inside_non_grid_footprint_padded(p, &roads, &parcels, 0., 0.) {
                    cover.footprint[i / 64] |= bit;
                    cover.hardscape[i / 64] |= bit;
                } else if core
                    && (active
                        || tile_inside_non_grid_footprint_padded(p, &roads, &parcels, 2.4, 1.6))
                {
                    cover.hardscape[i / 64] |= bit;
                }
            }
        }
        cover
    }
}

impl RegionalWorld {
    pub fn street_footprint(&self, coord: ChunkCoord) -> Arc<StreetFootprint> {
        self.street_cache
            .footprints
            .get_or_init(coord, || Arc::new(StreetFootprint::build(self, coord)))
    }
}
