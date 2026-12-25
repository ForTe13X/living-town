//! Buildings and shared delivery lanes around a fitted working wood mill.
use super::{IndustrialSite, IndustryTile, RegionalWorld, WorksTenant, WorksTenantKind};
use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile, sample, storeys::FloorCellKind,
};
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};
mod fence;
mod loading_bay;
mod passage;
mod secondary_bay;
mod warehouse;
pub use loading_bay::WorksLoadingBay;
pub use passage::WorksPedestrianPassage;
pub use secondary_bay::WorksReceivingRoute;
pub use warehouse::{WorksWarehouseDock, WorksWarehouseLayout, WorksWarehouseZone};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum WorksDistrictKind {
    ArterialBlock,
    DepotEstate,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum WorksSurface {
    GravelShoulder,
    Footway,
    ServiceLane,
    Hardstand,
    PedestrianPassage,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct WorksAddress {
    pub tenant: WorksTenant,
    /// Road mouth through the shared public walk to the entrance.
    pub public_route: Vec<Point>,
    /// Road mouth through the service lane to the receiving door.
    pub service_route: Vec<Point>,
    /// The mill loading door, its apron, the shared lane and the tenant's receiving door.
    pub mill_delivery_route: Vec<Point>,
    building: BuildingPlan,
    loading_bay: Option<WorksLoadingBay>,
    secondary_receiving: Option<secondary_bay::SecondaryReceiving>,
    warehouse_layout: Option<WorksWarehouseLayout>,
}

impl WorksAddress {
    pub fn plan(&self) -> &BuildingPlan {
        &self.building
    }

    /// The signed shared receiving threshold and apron, when the site can fit one.
    pub fn loading_bay(&self) -> Option<&WorksLoadingBay> {
        self.loading_bay.as_ref()
    }

    pub fn warehouse_layout(&self) -> Option<&WorksWarehouseLayout> {
        self.warehouse_layout.as_ref()
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct WorksDistrict {
    pub mill: Point,
    pub road: Point,
    pub kind: WorksDistrictKind,
    pub tenants: Vec<WorksAddress>,
    pub passages: Vec<WorksPedestrianPassage>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct WorksAtlas {
    districts: Vec<WorksDistrict>,
    chunks: FxHashMap<ChunkCoord, WorksChunk>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct WorksChunk {
    floors: BTreeMap<Point, (usize, usize, FloorCellKind)>,
    addresses: BTreeSet<(usize, usize)>,
    surfaces: BTreeMap<Point, (usize, WorksSurface)>,
    fences: BTreeMap<Point, [i32; 2]>,
    passages: BTreeMap<Point, (usize, usize)>,
}

impl RegionalWorld {
    pub(super) fn fit_warehouse_layouts(&mut self) {
        for address in self
            .works
            .districts
            .iter_mut()
            .flat_map(|site| &mut site.tenants)
        {
            warehouse::install(address);
        }
    }

    pub(super) fn fit_secondary_loading_bays(&mut self) {
        let candidates = self.works.propose_secondary_bays(self);
        self.works.add_secondary_bays(candidates);
    }

    pub fn works_districts(&self) -> &[WorksDistrict] {
        &self.works.districts
    }

    /// Discover a walkable street entrance to the best-fitted example available in this region.
    pub fn works_visit(&self, kind: WorksDistrictKind) -> Option<&WorksDistrict> {
        self.works_districts()
            .iter()
            .filter(|d| d.kind == kind)
            .max_by_key(|d| {
                let size = match kind {
                    WorksDistrictKind::ArterialBlock => d.tenants.len() as u32,
                    WorksDistrictKind::DepotEstate => {
                        d.road.x.abs_diff(d.mill.x) + d.road.y.abs_diff(d.mill.y)
                    }
                };
                (size, d.mill)
            })
    }

    pub fn works_tenant_at(&self, p: Point) -> Option<&WorksAddress> {
        let &(d, t, _) = self.works.chunks.get(&p.chunk())?.floors.get(&p)?;
        Some(&self.works.districts[d].tenants[t])
    }

    pub fn works_surface_at(&self, p: Point) -> Option<WorksSurface> {
        self.works
            .chunks
            .get(&p.chunk())?
            .surfaces
            .get(&p)
            .map(|item| item.1)
    }

    pub fn works_fence_at(&self, p: Point) -> Option<[i32; 2]> {
        self.works.chunks.get(&p.chunk())?.fences.get(&p).copied()
    }

    pub fn works_passage_at(&self, p: Point) -> Option<&WorksPedestrianPassage> {
        let &(district, passage) = self.works.chunks.get(&p.chunk())?.passages.get(&p)?;
        self.works.districts[district].passages.get(passage)
    }

    pub fn works_fences_in_chunk(
        &self,
        c: ChunkCoord,
    ) -> impl Iterator<Item = (Point, [i32; 2])> + '_ {
        self.works
            .chunks
            .get(&c)
            .into_iter()
            .flat_map(|chunk| chunk.fences.iter().map(|(&p, &t)| (p, t)))
    }

    pub fn works_surfaces_in_chunk(
        &self,
        c: ChunkCoord,
    ) -> impl Iterator<Item = (Point, WorksSurface)> + '_ {
        self.works
            .chunks
            .get(&c)
            .into_iter()
            .flat_map(|chunk| chunk.surfaces.iter().map(|(&p, &(_, s))| (p, s)))
    }
}

impl WorksAtlas {
    pub(super) fn buildings_in_chunk(
        &self,
        c: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        self.chunks.get(&c).into_iter().flat_map(|chunk| {
            chunk
                .addresses
                .iter()
                .map(|&(d, t)| self.districts[d].tenants[t].building.clone())
        })
    }

    pub(super) fn tile(&self, p: Point, elevation_m: u16) -> Option<Tile> {
        let chunk = self.chunks.get(&p.chunk())?;
        let (terrain, feature) = if let Some(&(_, _, cell)) = chunk.floors.get(&p) {
            (
                Terrain::Floor,
                match cell {
                    FloorCellKind::Wall => Some(Feature::Wall),
                    FloorCellKind::Door => Some(Feature::Door),
                    _ => None,
                },
            )
        } else {
            let &(_, surface) = chunk.surfaces.get(&p)?;
            (
                if surface == WorksSurface::ServiceLane {
                    Terrain::Road
                } else {
                    Terrain::Pavement
                },
                chunk.fences.contains_key(&p).then_some(Feature::Wall),
            )
        };
        Some(Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        })
    }

    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        for &mill in world
            .industrial_sites()
            .iter()
            .filter(|s| s.mill_gallery().is_some())
        {
            if !world.atlas.roads().iter().any(|l| {
                l.class >= crate::region::RoadClass::Collector
                    && world.road_link_covers(l.from, l.to, mill.access)
            }) {
                continue;
            }
            let index = atlas.districts.len();
            let kind = if mill.depot() {
                WorksDistrictKind::DepotEstate
            } else {
                WorksDistrictKind::ArterialBlock
            };
            let mut district = WorksDistrict {
                mill: mill.id,
                road: mill.access,
                kind,
                tenants: Vec::new(),
                passages: Vec::new(),
            };
            let roll = sample(world.seed, 0x521f_90a4, mill.access.x, mill.access.y);
            let first = if roll & 1 == 0 { 1 } else { -1 };
            for side in [first, -first] {
                if kind == WorksDistrictKind::DepotEstate && !district.tenants.is_empty() {
                    break;
                }
                let uses = frontages(kind, side == first, roll);
                let mut start = 1;
                let outer_depth = uses.iter().map(|u| u.2).max().unwrap_or(0);
                for (use_kind, width, depth) in uses {
                    let row = start + width / 2;
                    start += width + 2;
                    if let Some((address, surfaces)) = atlas.propose(
                        world,
                        mill,
                        side,
                        row,
                        outer_depth,
                        (use_kind, width, depth),
                    ) {
                        let tenant = district.tenants.len();
                        if let Some(floor) = address
                            .building
                            .resolved_storeys
                            .as_ref()
                            .and_then(|storeys| storeys.floor(0))
                        {
                            for cell in &floor.cells {
                                let chunk = atlas.chunks.entry(cell.point.chunk()).or_default();
                                chunk.floors.insert(cell.point, (index, tenant, cell.kind));
                                chunk.addresses.insert((index, tenant));
                            }
                        }
                        for (p, surface) in surfaces {
                            atlas
                                .chunks
                                .entry(p.chunk())
                                .or_default()
                                .surfaces
                                .entry(p)
                                .and_modify(|s| s.1 = s.1.max(surface))
                                .or_insert((index, surface));
                        }
                        district.tenants.push(address);
                    }
                }
            }
            if !district.tenants.is_empty() {
                if kind == WorksDistrictKind::ArterialBlock {
                    atlas.fence_road_front(world, mill, &district, index);
                }
                atlas.districts.push(district);
            }
        }
        let version = world.version();
        // Only the original warehouse branch and the integrated line use the
        // shared aperture. Versions 78–80 retain their published grade plans.
        if version == super::WAREHOUSE_LOADING_BAY_REGION_GENERATOR_VERSION
            || version >= super::WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION
        {
            atlas.fit_loading_bays(world);
        }
        atlas
    }

    fn propose(
        &self,
        world: &RegionalWorld,
        mill: IndustrialSite,
        side: i32,
        row: i32,
        outer_depth: i32,
        size: (WorksTenantKind, i32, i32),
    ) -> Option<(WorksAddress, BTreeMap<Point, WorksSurface>)> {
        let (kind, width, depth) = size;
        let foot = mill.half_width() + 3;
        let facade = foot + 2;
        let lane = facade + outer_depth + 3;
        let at = |x, y| mill.frontage(side * x, y);
        let inward = [side * mill.forward[1], -side * mill.forward[0]];
        let tenant = WorksTenant::new(kind, at(facade, row), inward, width, depth)
            .with_region_version(world.version());
        let building = tenant.plan();
        let floor = building.resolved_storeys.as_ref()?.floor(0)?;
        let back = tenant.service_door();
        if floor.cell(tenant.door) != Some(FloorCellKind::Door)
            || floor.cell(back) != Some(FloorCellKind::Door)
        {
            return None;
        }
        let cells: BTreeSet<_> = floor.cells.iter().map(|c| c.point).collect();
        let mut low = u16::MAX;
        let mut high = 0;
        for &p in &cells {
            let height = bare(world, p)?;
            if self
                .chunks
                .get(&p.chunk())
                .is_some_and(|c| c.floors.contains_key(&p) || c.surfaces.contains_key(&p))
            {
                return None;
            }
            low = low.min(height);
            high = high.max(height);
        }
        if high - low > 4 {
            return None;
        }
        let cross = -4;
        let route = |spine, end| {
            path(&[
                mill.access,
                at(0, cross),
                at(spine, cross),
                at(spine, row),
                end,
            ])
        };
        let public_route = route(foot, tenant.door);
        let service_route = route(lane, back);
        let mill_delivery_route = path(&[
            mill.loading_door,
            Point::new(
                mill.loading_door.x + cross * mill.forward[0],
                mill.loading_door.y + cross * mill.forward[1],
            ),
            at(lane, cross),
            at(lane, row),
            back,
        ]);
        let mut paved = BTreeMap::new();
        let mut mark = |p: Point, s| {
            paved
                .entry(p)
                .and_modify(|old: &mut WorksSurface| *old = (*old).max(s))
                .or_insert(s);
        };
        for &p in public_route.iter().skip(1).take(public_route.len() - 2) {
            mark(p, WorksSurface::Footway);
        }
        for route in [&service_route, &mill_delivery_route] {
            for &p in route.iter().skip(1).take(route.len() - 2) {
                mark(p, WorksSurface::ServiceLane);
            }
        }
        // A three-tile service lane reaches a separate receiving apron behind each employer.
        for v in cross..=row {
            for offset in -1..=1 {
                mark(at(lane + offset, v), WorksSurface::ServiceLane);
            }
        }
        for x in foot..=lane {
            for v in cross - 1..=cross + 1 {
                mark(at(x, v), WorksSurface::ServiceLane);
            }
        }
        // The warehouse bays share a maneuvering court spanning the receiving face.
        let apron_half_width = if kind == WorksTenantKind::Warehouse {
            width / 2 - 1
        } else {
            1
        };
        for x in facade + depth..=lane - 2 {
            for v in row - apron_half_width..=row + apron_half_width {
                mark(at(x, v), WorksSurface::Hardstand);
            }
        }
        for &p in paved.keys() {
            if cells.contains(&p)
                || self.chunks.get(&p.chunk()).is_some_and(|c| {
                    c.floors.contains_key(&p)
                        || c.fences.contains_key(&p)
                        || c.surfaces
                            .get(&p)
                            .is_some_and(|s| s.0 != self.districts.len())
                })
            {
                return None;
            }
            if let Some((site, role)) = world.industry.at(p) {
                if site.id != mill.id || !matches!(role, IndustryTile::Drive | IndustryTile::Yard) {
                    return None;
                }
            } else {
                bare(world, p)?;
            }
        }
        for route in [&public_route, &service_route, &mill_delivery_route] {
            let mut prev = world.atlas.sample(route[0])?.elevation_m;
            for &p in &route[1..] {
                let h = world.atlas.sample(p)?.elevation_m;
                if prev.abs_diff(h) > 1 {
                    return None;
                }
                prev = h;
            }
        }
        paved.retain(|p, _| mill.tile(*p).is_none());
        Some((
            WorksAddress {
                tenant,
                building,
                loading_bay: None,
                secondary_receiving: None,
                warehouse_layout: None,
                public_route,
                service_route,
                mill_delivery_route,
            },
            paved,
        ))
    }
}

fn bare(world: &RegionalWorld, p: Point) -> Option<u16> {
    let sample = world.atlas.sample(p)?;
    if sample.settlement.is_some()
        || !world.atlas.is_dry_ground(p)
        || world
            .farmsteads
            .as_ref()
            .is_some_and(|a| a.tile(p).is_some())
        || world.industry.at(p).is_some()
        || world.medical_campus_at(p).is_some()
        || world.civic_site_at(p).is_some()
        || world.fringe_site_at(p).is_some()
        || world.estates.at(p).is_some()
        || world.settlement_tract_at(p).is_some()
        || world.urban_district_at(p).is_some()
    {
        return None;
    }
    let tile = world.tile(p);
    (tile.feature.is_none() && matches!(tile.terrain, Terrain::Grass | Terrain::Field))
        .then_some(sample.elevation_m)
}

fn frontages(kind: WorksDistrictKind, first: bool, roll: u64) -> Vec<(WorksTenantKind, i32, i32)> {
    use WorksTenantKind::{Office, Retail, Service, Warehouse};
    if kind == WorksDistrictKind::DepotEstate {
        return vec![if roll & 8 == 0 {
            (Warehouse, 24, 31)
        } else {
            (Service, 13, 14)
        }];
    }
    if first {
        vec![
            (Office, 19, 14),
            (Retail, 18, 28),
            (Service, 11, 9),
            (Office, 13, 10),
        ]
    } else if roll & 4 == 0 {
        vec![
            (Warehouse, 24, 31),
            (Office, 15, 12),
            (Service, 9, 11),
            (Retail, 13, 16),
        ]
    } else {
        vec![
            (Office, 13, 12),
            (Warehouse, 19, 24),
            (Service, 9, 10),
            (Office, 29, 20),
        ]
    }
}

fn path(corners: &[Point]) -> Vec<Point> {
    let Some(&first) = corners.first() else {
        return Vec::new();
    };
    let mut points = vec![first];
    let mut p = first;
    for &target in &corners[1..] {
        debug_assert!(p.x == target.x || p.y == target.y);
        while p != target {
            p = Point::new(
                p.x + (target.x - p.x).signum(),
                p.y + (target.y - p.y).signum(),
            );
            points.push(p);
        }
    }
    points
}
