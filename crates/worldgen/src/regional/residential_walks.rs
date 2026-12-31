//! Short paths from retained district front doors to their public sidewalk.

use super::{
    Block, BuildingLot, District, Ground, RegionSample, RegionalWorld, RiverStreetEndTile,
    Settlement,
};
use crate::{
    BuildingKind, Point, RoomKind, Terrain, Tile, design::DesignSchool, district::SourceFrontage,
    storeys::FloorCellKind,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};

const MAX_WALK_DEPTH: i32 = 10;
const MAX_STREET_BORDER: u32 = 6;
const MAX_BEND: i32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResidentialWalkFinish {
    BroomConcrete,
    Limestone,
}

impl ResidentialWalkFinish {
    pub const fn for_school(school: DesignSchool) -> Self {
        match school {
            DesignSchool::ArtsAndCrafts => Self::Limestone,
            DesignSchool::ArtDeco | DesignSchool::Bauhaus => Self::BroomConcrete,
        }
    }
}

/// A private paving cell between the signed door and the unmodified public sidewalk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResidentialWalkCell {
    pub door: Point,
    /// The cardinal neighbor toward the house, inclusive of the threshold.
    pub previous: Point,
    /// The cardinal neighbor toward the street, inclusive of the public sidewalk.
    pub next: Point,
    pub finish: ResidentialWalkFinish,
}

type WalkBlock = BTreeMap<Point, ResidentialWalkCell>;
pub(super) type FrontWalkCache = super::block_cache::BlockCache<Arc<[WalkGroup]>>;

/// Only the private cells of an earlier path can obstruct a later one.
/// Doors farther apart than two opposing doglegs never share those cells.
/// Keep the original door order inside every connected group.
pub(super) struct WalkGroup {
    first: i32,
    last: i32,
    cells: OnceLock<WalkBlock>,
}

impl WalkGroup {
    fn partition(mut doors: Vec<i32>) -> Option<Arc<[Self]>> {
        if doors.is_empty() {
            return None;
        }
        doors.sort_unstable();
        Some(
            doors
                .chunk_by(|a, b| a.abs_diff(*b) <= 2 * MAX_BEND as u32)
                .map(|band| Self {
                    first: band[0],
                    last: band[band.len() - 1],
                    cells: OnceLock::new(),
                })
                .collect(),
        )
    }

    fn reaches(&self, x: i32) -> bool {
        (self.first - MAX_BEND..=self.last + MAX_BEND).contains(&x)
    }
}

impl RegionalWorld {
    pub fn residential_front_walk_at(&self, point: Point) -> Option<ResidentialWalkCell> {
        self.residential_walk_cell(point, self.atlas.catchment_at(point)?)
    }

    pub(super) fn finished_district_tile(
        &self,
        point: Point,
        sample: RegionSample,
        ground: Tile,
    ) -> Tile {
        let tile = self.with_frontage_surface(point, sample, ground);
        if tile.feature.is_none()
            && matches!(tile.terrain, Terrain::Road | Terrain::Pavement)
            && let Some(anchor) = sample.settlement
            && let Some(end) = self.river_street_end_in_district_at(anchor, point)
            && let Some(surface) = end.tile_at(point)
        {
            return Tile {
                terrain: match surface {
                    RiverStreetEndTile::Road => Terrain::Road,
                    RiverStreetEndTile::Walk => Terrain::Pavement,
                    RiverStreetEndTile::Bank => {
                        self.atlas.riparian_ground(point).unwrap_or(Terrain::Grass)
                    }
                },
                ..tile
            };
        }
        if tile.terrain == Terrain::Grass
            && tile.feature.is_none()
            && sample
                .settlement
                .is_some_and(|anchor| self.residential_walk_cell(point, anchor).is_some())
        {
            Tile {
                terrain: Terrain::Pavement,
                ..tile
            }
        } else {
            tile
        }
    }

    fn residential_walk_cell(
        &self,
        point: Point,
        anchor: Settlement,
    ) -> Option<ResidentialWalkCell> {
        let cache = self.residential_front_walks.as_ref()?;
        let district = self.district(anchor);
        let block = district.block_at(point);
        let border = point
            .y
            .abs_diff(block.rect.min.y)
            .min(point.y.abs_diff(block.rect.max.y));
        if border > MAX_WALK_DEPTH as u32 + MAX_STREET_BORDER
            || district.ground(block, point) != Ground::Yard
        {
            return None;
        }
        let groups = cache.fit((anchor.id, block.key), || {
            WalkGroup::partition(
                self.live_lots_in(district, block, anchor, block.rect.min, block.rect.max)
                    .filter(|lot| lot.frontage.is_some())
                    .map(|lot| lot.door.x)
                    .collect(),
            )
        })?;
        let group = groups.iter().find(|g| g.reaches(point.x))?;
        group
            .cells
            .get_or_init(|| FrontWalkSite::new(self, district, block, anchor).fit(group))
            .get(&point)
            .copied()
    }
}

struct FrontWalkSite<'a> {
    world: &'a RegionalWorld,
    district: District,
    block: Block,
    anchor: Settlement,
    lots: Vec<BuildingLot>,
}

impl<'a> FrontWalkSite<'a> {
    fn new(world: &'a RegionalWorld, district: District, block: Block, anchor: Settlement) -> Self {
        let mut lots: Vec<_> = world
            .live_lots_in(district, block, anchor, block.rect.min, block.rect.max)
            .collect();
        lots.sort_unstable_by_key(|lot| lot.door);
        Self {
            world,
            district,
            block,
            anchor,
            lots,
        }
    }

    fn fit(&self, group: &WalkGroup) -> WalkBlock {
        let mut cells = WalkBlock::new();
        for &lot in &self.lots {
            if !(group.first..=group.last).contains(&lot.door.x) {
                continue;
            }
            let Some(route) = self.route(lot, &cells) else {
                continue;
            };
            let finish = ResidentialWalkFinish::for_school(self.world.design_school_at(lot.door));
            for points in route.windows(3) {
                cells.insert(
                    points[1],
                    ResidentialWalkCell {
                        door: lot.door,
                        previous: points[0],
                        next: points[2],
                        finish,
                    },
                );
            }
        }
        cells
    }

    fn route(&self, lot: BuildingLot, cells: &WalkBlock) -> Option<Vec<Point>> {
        let source = lot.frontage?;
        let [0, inward @ (-1 | 1)] = source.inward else {
            return None;
        };
        let side_row = if inward > 0 {
            self.block.rect.min.y
        } else {
            self.block.rect.max.y
        };
        let house = matches!(
            lot.frontage_kind(),
            BuildingKind::House | BuildingKind::Apartment
        ) && lot.storefront().is_none();
        let shop = lot.frontage_kind() == BuildingKind::Shop
            && self.world.commercial_street_run_at(lot.door).is_some();
        if source.block != self.block.key
            || source.street_y != side_row
            || !(house || shop)
            || !source_slot_contains(source, lot.door)
            || lot.outward_from_door(1) != Point::new(lot.door.x, lot.door.y - inward)
        {
            return None;
        }
        let at_depth = |depth| Point::new(lot.door.x, lot.door.y - inward * depth);
        let sidewalk_depth = (1..=MAX_WALK_DEPTH)
            .find(|&depth| self.district.ground(self.block, at_depth(depth)) == Ground::Sidewalk)?;
        if sidewalk_depth == 1 {
            return None;
        }

        let inside = at_depth(-1);
        let datum = self.world.atlas.sample(lot.door)?;
        if datum.water
            || datum.settlement?.id != self.anchor.id
            || self
                .world
                .projected_site_tile(lot.door, datum.elevation_m)
                .is_some()
            || self.world.studio_at_envelope(lot.door).is_some()
            || !self
                .world
                .atlas
                .sample(inside)
                .is_some_and(|s| s.elevation_m == datum.elevation_m && !s.water)
        {
            return None;
        }
        let route = fit_route(lot.door, inward, sidewalk_depth, |route| {
            let Some(&sidewalk) = route.last() else {
                return false;
            };
            let private = if route.len() >= 2 {
                &route[1..route.len() - 1]
            } else {
                &[]
            };
            private.iter().all(|&point| {
                !cells.contains_key(&point)
                    && self.clear(
                        point,
                        source,
                        datum.elevation_m,
                        Ground::Yard,
                        Terrain::Grass,
                    )
            }) && self.clear(
                sidewalk,
                source,
                datum.elevation_m,
                Ground::Sidewalk,
                Terrain::Pavement,
            ) && self
                .world
                .urban_verges
                .intersecting(&private.iter().copied().collect::<BTreeSet<_>>())
                .is_empty()
        })?;

        // Only fit rooms and furnishings once there is a clear route from the street.
        let plan = self.world.plan_lot(lot, self.world.select_cellar(lot));
        let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
        let outside = at_depth(1);
        let entry_room = match floor.cell(inside) {
            Some(FloorCellKind::Room(RoomKind::Circulation | RoomKind::Reception)) => true,
            Some(FloorCellKind::Room(RoomKind::Living)) => house,
            Some(FloorCellKind::Room(RoomKind::Retail)) => shop,
            _ => false,
        };
        if plan.door != lot.door
            || house && plan.storefront.is_some()
            || floor.cell(lot.door) != Some(FloorCellKind::Door)
            || floor.cell(outside).is_some()
            || floor.edge_between(outside, lot.door).is_some()
            || floor.edge_between(lot.door, inside).is_some()
            || !entry_room
            || [-1, 1].into_iter().any(|dx| {
                let flank = Point::new(lot.door.x + dx, lot.door.y);
                if floor.is_thin_edge_only() {
                    !matches!(
                        floor.edge_between(lot.door, flank).map(|edge| edge.kind),
                        Some(crate::storeys::FloorEdgeKind::Wall)
                    )
                } else {
                    floor.cell(flank) != Some(FloorCellKind::Wall)
                }
            })
            || floor.props.iter().any(|prop| prop.point == inside)
            || plan.domestic_blocks_at(0, inside)
        {
            return None;
        }
        Some(route)
    }

    fn clear(
        &self,
        point: Point,
        source: SourceFrontage,
        grade: u16,
        ground: Ground,
        terrain: Terrain,
    ) -> bool {
        if !source_slot_contains(source, point)
            || !self.block.rect.contains(point)
            || self.district.ground(self.block, point) != ground
            || self.lots.iter().any(|lot| lot.contains(point))
        {
            return false;
        }
        let Some(sample) = self.world.atlas.sample(point) else {
            return false;
        };
        if sample.water
            || sample.elevation_m != grade
            || sample
                .settlement
                .is_none_or(|anchor| anchor.id != self.anchor.id)
            || self
                .world
                .projected_site_tile(point, sample.elevation_m)
                .is_some()
            || self.world.studio_at_envelope(point).is_some()
            || self.world.parking_pavement_at(point)
            || self.world.frontage_yard_at(point).is_some()
            || self.world.residential_front_garden_at(point).is_some()
        {
            return false;
        }
        // Read the completed older surfaces without entering the new walk cache.
        let base = self.world.compose(point, sample, None);
        if self.world.driveway_tile(point, sample, base).is_some() {
            return false;
        }
        let tile = self.world.with_frontage_surface(point, sample, base);
        tile.terrain == terrain && tile.feature.is_none()
    }
}

fn source_slot_contains(source: SourceFrontage, point: Point) -> bool {
    (source.left..source.right).contains(&point.x)
        && (point.y - source.street_y).signum() == source.inward[1]
}

fn fit_route(
    door: Point,
    inward: i32,
    sidewalk_depth: i32,
    accepts: impl Fn(&[Point]) -> bool,
) -> Option<Vec<Point>> {
    let route = |bend, lateral: i32| {
        let at = |across, depth| Point::new(door.x + across, door.y - inward * depth);
        (0..=bend)
            .map(|depth| at(0, depth))
            .chain((1..=lateral.abs()).map(|x| at(x * lateral.signum(), bend)))
            .chain((bend + 1..=sidewalk_depth).map(|depth| at(lateral, depth)))
            .collect::<Vec<_>>()
    };
    std::iter::once(route(sidewalk_depth, 0))
        .chain((1..=MAX_BEND).flat_map(|n| [-n, n]).flat_map(|lateral| {
            (1..sidewalk_depth)
                .rev()
                .map(move |bend| route(bend, lateral))
        }))
        .find(|path| accepts(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn possible_doglegs_share_one_decision_across_a_chain_of_doors() {
        let gap = MAX_BEND * 2;
        let doors = [7, -1, -1 - gap, -1 + gap, 8 + gap];
        let groups = WalkGroup::partition(doors.to_vec()).unwrap();
        assert_eq!(groups.len(), 2);
        for x in -10..=18 {
            let owners = groups.iter().filter(|g| g.reaches(x)).count();
            let possible = doors.iter().any(|&d| d.abs_diff(x) <= MAX_BEND as u32);
            assert_eq!(owners, usize::from(possible), "private path at {x}");
        }
        // The centre door ties together candidates that cannot reach each other.
        assert!(groups[0].reaches(7 + MAX_BEND));
        assert!(groups[0].reaches(-1 - gap - MAX_BEND));
    }

    #[test]
    fn a_dogleg_keeps_the_signed_landing_and_bends_around_blocked_ground() {
        let door = Point::new(5, -5);
        let landing = Point::new(5, -4);
        let blocked = Point::new(5, -3);
        let same_parcel = |p: Point| (5..=6).contains(&p.x);
        let route = fit_route(door, -1, 4, |path| {
            !path.contains(&blocked) && path.iter().copied().all(same_parcel)
        })
        .unwrap();
        assert_eq!(route[0], door);
        assert_eq!(route[1], landing);
        assert_eq!(route.last(), Some(&Point::new(6, -1)));
        assert!(
            route
                .windows(2)
                .all(|edge| { edge[0].x.abs_diff(edge[1].x) + edge[0].y.abs_diff(edge[1].y) == 1 })
        );
        assert!(fit_route(door, -1, 4, |path| !path.contains(&landing)).is_none());
    }
}
