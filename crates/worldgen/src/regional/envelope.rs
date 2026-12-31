//! The skyline, the parcel survey and the visitor all need the same building.
//! Most queries can stop after the district has selected a live lot.
use super::{Block, BuildingLot, BuildingPlan, ChunkCoord, Point, RegionalWorld, end_of_chunk};

/// Exterior data of a generated plan, with its exact occupied ground tiles.
/// As with `buildings_in_chunk`, callers decide which legacy sites to retain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingEnvelope {
    pub id: Point,
    pub kind: crate::BuildingKind,
    pub storeys: u8,
    pub door: Point,
    pub tiles: Vec<Point>,
}

impl From<BuildingPlan> for BuildingEnvelope {
    fn from(plan: BuildingPlan) -> Self {
        Self {
            id: plan.id,
            kind: plan.kind,
            storeys: plan.storeys,
            door: plan.door,
            tiles: plan.tiles,
        }
    }
}

pub(super) fn touches(plan: &BuildingPlan, coord: ChunkCoord) -> bool {
    plan.tiles.iter().any(|point| point.chunk() == coord)
        || plan.resolved_storeys.as_ref().is_some_and(|s| {
            s.floors
                .iter()
                .any(|f| !f.edges.is_empty() && f.cells.iter().any(|c| c.point.chunk() == coord))
        })
}

pub(super) const REPLACEMENT_MARGIN_M: f64 = 4.;

/// The same padded survey rectangle bounds the block's signed addresses
/// before and after zoning and frontage changes.
pub(super) fn block_lot_bounds(block: Block) -> (Point, Point) {
    (
        Point::new(block.rect.min.x - 4, block.rect.min.y - 4),
        Point::new(block.rect.max.x + 4, block.rect.max.y + 4),
    )
}

impl RegionalWorld {
    /// Skip a legacy district only when one town replaces every possible
    /// address on this block. Special sites have their own projection.
    pub(super) fn block_replaced(&self, block: Block, pinned: Option<Point>) -> bool {
        if !self.features.non_grid_towns {
            return false;
        }
        let (min, max) = block_lot_bounds(block);
        if !self
            .non_grid_towns
            .bounds_inside_town_core(min, max, REPLACEMENT_MARGIN_M)
        {
            return false;
        }
        let here = |p: Point| (min.x..=max.x).contains(&p.x) && (min.y..=max.y).contains(&p.y);
        !pinned.is_some_and(here)
            && !self.non_grid_kept_ids.into_iter().flatten().any(here)
            && !self.third_places().iter().any(|s| here(s.id))
            && !self.modular_variants().iter().any(|s| here(s.id))
    }

    pub(super) fn district_lots_in_chunk(
        &self,
        coord: ChunkCoord,
        visit: impl Fn(Block) -> bool,
    ) -> Vec<BuildingLot> {
        let min = coord.origin();
        let max = end_of_chunk(min);
        let mut lots = Vec::new();
        for anchor in self.atlas.settlements_in_rect(min, max) {
            let district = self.district(anchor);
            for block in district.blocks_in_chunk(coord).filter(|&b| visit(b)) {
                lots.extend(self.live_lots_in(district, block, anchor, min, max));
            }
        }
        lots
    }

    /// Match the full plan selection and ordering without furnishing a house
    /// or fitting a roof to find its area, sill or floor count.
    pub fn building_envelopes_in_chunk(&self, coord: ChunkCoord) -> Vec<BuildingEnvelope> {
        let mut out: Vec<_> = self
            .district_lots_in_chunk(coord, |_| true)
            .into_iter()
            .filter_map(|lot| {
                let tiles: Vec<_> = lot.footprint_tiles().collect();
                if !tiles.iter().any(|p| p.chunk() == coord) {
                    // The bounding rectangle can cover a courtyard or a
                    // projecting upper floor. Consult the same full topology.
                    let plan = self.plan_lot(lot, self.select_cellar(lot));
                    return touches(&plan, coord).then(|| plan.into());
                }
                Some(BuildingEnvelope {
                    id: lot.door,
                    door: lot.door,
                    storeys: lot.storeys(),
                    kind: lot.frontage_kind(),
                    tiles,
                })
            })
            .collect();
        // Special sites have their own plan authorities and can span chunks.
        let mut sites = Vec::new();
        self.append_site_buildings(coord, &mut sites);
        out.extend(sites.into_iter().map(BuildingEnvelope::from));
        out.sort_unstable_by_key(|p| p.id);
        out
    }
}
