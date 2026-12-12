//! Site reservations for the regional seed-time understory fit.

use super::*;
use std::sync::Arc;
use worldgen::ecology::{CanopyKind, CanopyStem, HabitatCover, HabitatGround, WoodlandShelter};
use worldgen::regional::{
    CornerCommons, FrontageYard, HABITAT_COVER_REGION_GENERATOR_VERSION, HighStreetCover,
    NeighborhoodPark, ParkPlant, PrimaryCrop, RoadSpan, WOODLAND_FLOOR_REGION_GENERATOR_VERSION,
};

impl Sandbox {
    /// Fit a continuous material weight field from nearby natural crowns.
    /// The returned field owns its samples and can be reused for all vertices.
    pub fn woodland_shelter_in_chunk(&self, coord: ChunkCoord) -> Option<WoodlandShelter> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < WOODLAND_FLOOR_REGION_GENERATOR_VERSION
            || !contains_regional_chunk(coord)
        {
            return None;
        }

        let halo = WoodlandShelter::STEM_HALO;
        let origin = coord.origin();
        let min = Point::new(origin.x - halo, origin.y - halo);
        let max = Point::new(
            origin.x + CHUNK_SIZE + halo - 1,
            origin.y + CHUNK_SIZE + halo - 1,
        );
        let canopy: Vec<_> = (-1..=1)
            .flat_map(|dy| {
                (-1..=1).flat_map(move |dx| {
                    let key = ChunkCoord::new(coord.x + dx, coord.y + dy);
                    self.canopy_in_rect(key, min, max)
                })
            })
            .collect();
        (!canopy.is_empty()).then(|| WoodlandShelter::from_canopy(coord, &canopy))
    }

    /// Regenerate the low layer from signed ground, climate, and adjacent crowns.
    /// The result belongs to the requested chunk and carries no saved state.
    pub fn habitat_cover_in_chunk(&self, coord: ChunkCoord) -> HabitatCover {
        let WorldSource::Region(region) = self.worldgen() else {
            return HabitatCover::default();
        };
        if region.version() < HABITAT_COVER_REGION_GENERATOR_VERSION
            || !contains_regional_chunk(coord)
        {
            return HabitatCover::default();
        }

        let origin = coord.origin();
        let neighbors = std::array::from_fn::<_, 9, _>(|i| {
            ChunkCoord::new(coord.x + (i % 3) as i32 - 1, coord.y + (i / 3) as i32 - 1)
        });
        let min = Point::new(origin.x - 5, origin.y - 5);
        let max = Point::new(origin.x + CHUNK_SIZE + 4, origin.y + CHUNK_SIZE + 4);
        let canopy: Vec<_> = neighbors
            .iter()
            .flat_map(|&key| {
                self.canopy_in_rect(key, min, max).into_iter().chain(
                    region
                        .public_canopy_in_chunk(key)
                        .iter()
                        .map(|plant| CanopyStem {
                            at: plant.at,
                            kind: if plant.kind == worldgen::regional::ParkPlantKind::Birch {
                                CanopyKind::Birch
                            } else {
                                CanopyKind::Oak
                            },
                            variant: plant.variant,
                            maturity: plant.height_dm.saturating_sub(40).saturating_mul(5),
                        }),
                )
            })
            .filter(|s| {
                (origin.x - 5..origin.x + CHUNK_SIZE + 5).contains(&s.at.x)
                    && (origin.y - 5..origin.y + CHUNK_SIZE + 5).contains(&s.at.y)
            })
            .collect();
        let reserved = neighbors.map(|key| Reservations::in_chunk(region, key));
        let mut districts = BTreeSet::new();
        let curves: BTreeSet<_> = neighbors
            .iter()
            .flat_map(|&key| region.urban_districts_in_chunk(key))
            .filter(|district| districts.insert(district.id))
            .flat_map(UrbanDistrict::approach_curves)
            .flat_map(|curve| curve.reserved_cells().iter().copied())
            .collect();
        let verge_plants: Vec<_> = neighbors
            .iter()
            .flat_map(|&key| region.urban_verge_plants_in_chunk(key))
            .collect();
        let plots = self.nearby_plots(origin, (CHUNK_SIZE + 12) as u16);
        let plot_cells: BTreeSet<_> = plots
            .iter()
            .filter(|plot| plot.crop != PrimaryCrop::Woodlot)
            .flat_map(|plot| plot.cells())
            .collect();
        let log_landings: Vec<_> = plots
            .iter()
            .filter(|plot| plot.crop == PrimaryCrop::Woodlot)
            .map(|plot| plot.anchor)
            .collect();
        let atlas = region.atlas();
        let geology_v3 = atlas.is_geology_v3();
        HabitatCover::generate_for_version(self.seed(), coord, &canopy, region.version(), |point| {
            if geology_v3 {
                let g = worldgen::region::geology::sample_geology(self.seed(), point);
                if g.elevation_m > 1_360.0
                    || matches!(
                        g.biome,
                        worldgen::region::geology::WhittakerBiome::AlpineGlacier
                            | worldgen::region::geology::WhittakerBiome::SandDesert
                            | worldgen::region::geology::WhittakerBiome::RedrockBadlands
                    )
                {
                    return None;
                }
            }
            let climate = atlas.climate_at(point)?;
            let tile = self.habitat_tile(point)?;
            let address = point.chunk();
            let i = ((address.y - coord.y + 1) * 3 + address.x - coord.x + 1) as usize;
            let natural = tile.feature.is_none()
                && matches!(
                    tile.terrain,
                    Terrain::Forest | Terrain::Grass | Terrain::Sand
                );
            let protected = natural
                && (reserved[i].covers(point)
                    || curves.contains(&point)
                    || verge_plants.iter().any(|plant| verge_covers(plant, point))
                    || region.medical_parking_island_at(point).is_some()
                    || plot_cells.contains(&point)
                    || log_landings
                        .iter()
                        .any(|&anchor| on_log_landing(anchor, point)));
            Some(HabitatGround {
                tile,
                climate,
                water: matches!(tile.terrain, Terrain::Water | Terrain::Bridge),
                reserved: protected,
            })
        })
    }
}

fn contains_regional_chunk(coord: ChunkCoord) -> bool {
    let columns = REGION_MIN_X.div_euclid(CHUNK_SIZE)
        ..=(REGION_MIN_X + REGION_WIDTH - 1).div_euclid(CHUNK_SIZE);
    let rows = REGION_MIN_Y.div_euclid(CHUNK_SIZE)
        ..=(REGION_MIN_Y + REGION_HEIGHT - 1).div_euclid(CHUNK_SIZE);
    columns.contains(&coord.x) && rows.contains(&coord.y)
}

pub(super) fn on_log_landing(anchor: Point, p: Point) -> bool {
    (anchor.x - 4..=anchor.x + 7).contains(&p.x) && (anchor.y - 4..=anchor.y + 6).contains(&p.y)
}

struct Reservations<'a> {
    parks: Vec<&'a NeighborhoodPark>,
    commons: Vec<Arc<CornerCommons>>,
    civic: Vec<CivicSite>,
    courts: Vec<PublicCourt>,
    frontage: Vec<FrontageYard>,
    highstreet: HighStreetCover,
    diagonal_roads: Vec<RoadSpan>,
}

impl<'a> Reservations<'a> {
    fn in_chunk(region: &'a RegionalWorld, coord: ChunkCoord) -> Self {
        Self {
            parks: region
                .settlement_tracts_in_chunk(coord)
                .into_iter()
                .filter_map(|site| site.park.as_ref())
                .chain(
                    region
                        .urban_districts_in_chunk(coord)
                        .into_iter()
                        .flat_map(UrbanDistrict::parks),
                )
                .collect(),
            civic: region.civic_sites_in_chunk(coord),
            commons: region.corner_commons_in_chunk(coord),
            courts: region.courts_in_chunk(coord),
            frontage: region.frontage_yards_in_chunk(coord),
            highstreet: region.highstreet_cover_in_chunk(coord),
            diagonal_roads: region.road_spans_in_chunk(coord),
        }
    }

    fn covers(&self, point: Point) -> bool {
        self.parks.iter().any(|park| park.tile(point).is_some())
            || self.commons.iter().any(|site| site.tile(point).is_some())
            || self.civic.iter().any(|site| site.tile(point).is_some())
            || self.courts.iter().any(|court| court.tile(point).is_some())
            || self
                .frontage
                .iter()
                .any(|yard| yard.surface(point).is_some())
            || self.highstreet.manages(point)
            || self
                .diagonal_roads
                .iter()
                .any(|span| arterial_shoulder(*span, point))
    }
}

fn verge_covers(plant: &ParkPlant, point: Point) -> bool {
    if plant.kind.is_tree() {
        return plant.at == point;
    }
    let radius = i32::from(plant.radius_dm) + 4;
    let dx = (point.x - plant.at.x) * 10;
    let dy = (point.y - plant.at.y) * 10;
    dx * dx + dy * dy <= radius * radius
}

fn arterial_shoulder(span: RoadSpan, point: Point) -> bool {
    let dx = i128::from(span.end.x - span.start.x);
    let dy = i128::from(span.end.y - span.start.y);
    let x = i128::from(point.x - span.start.x);
    let y = i128::from(point.y - span.start.y);
    let length_squared = dx * dx + dy * dy;
    // The Bevy shoulder extends by the projection of a half-tile corner.
    // Include the candidate's full tile footprint in the same projection.
    let corners = dx.abs() + dy.abs();
    let along = 2 * (dx * x + dy * y);
    let across = ((dy * x - dx * y).abs() - corners).max(0);
    let width = i128::from(span.half_width);
    (-corners..=2 * length_squared + corners).contains(&along)
        && across * across <= width * width * length_squared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_shoulder_reservation_includes_overlapping_natural_tile_corners() {
        let road = RoadSpan {
            start: Point::new(-20, -20),
            end: Point::new(20, 20),
            half_width: 3,
        };
        assert!(arterial_shoulder(road, Point::new(0, 6)));
        assert!(arterial_shoulder(road, Point::new(6, 0)));
        assert!(!arterial_shoulder(road, Point::new(0, 7)));
        assert!(!arterial_shoulder(road, Point::new(-22, -22)));
    }
}
