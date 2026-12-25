use super::{RegionalWorld, WorksAddress, WorksAtlas, WorksChunk, WorksSurface, WorksTenantKind};
use crate::{Point, PropRole, RoomKind, storeys::FloorCellKind};
use std::collections::BTreeSet;

/// A three-cell warehouse threshold controlled by one roll-up door.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorksLoadingBay {
    pub anchor: Point,
    /// Ordered along the wall in the tenant's signed lateral coordinates.
    pub leaves: [Point; 3],
    /// Cardinal direction from the apron into the warehouse.
    pub inward: [i32; 2],
    /// One apron cell per leaf in matching order.
    pub approaches: [Point; 3],
    /// A two-by-two hardstand reserve, with the wall row before the access row.
    pub staging: [Point; 4],
    /// The original indoor aisle cell beside the receiving rack.
    pub contact: Point,
    /// The solid rear wall cell for an exterior control, when a clear reach
    /// square is available one cell opposite the inward direction.
    pub control: Option<Point>,
}

impl WorksLoadingBay {
    /// The two wall-side cells, leaving the outer pedestrian branch open.
    pub const fn staging_wall_row(&self) -> [Point; 2] {
        [self.staging[0], self.staging[1]]
    }
}

impl RegionalWorld {
    /// Resolve a bay leaf through the existing chunk-local tenant floor index.
    pub fn works_loading_bay_at(&self, leaf: Point) -> Option<&WorksLoadingBay> {
        self.works_tenant_at(leaf)?
            .loading_bays()
            .find(|bay| bay.leaves.contains(&leaf))
    }

    /// Resolve a wall-mounted control through the existing tenant floor index.
    pub fn works_loading_control_at(&self, point: Point) -> Option<&WorksLoadingBay> {
        self.works_tenant_at(point)?
            .loading_bays()
            .find(|bay| bay.control == Some(point))
    }

    /// The persistent door address for a grade door cell.
    pub fn works_door_anchor(&self, leaf: Point) -> Point {
        self.works_loading_bay_at(leaf)
            .map_or(leaf, |bay| bay.anchor)
    }
}

impl WorksAtlas {
    pub(super) fn fit_loading_bays(&mut self, world: &RegionalWorld) {
        // Siting has finished. No bay is allowed to reroute a shipment, consume
        // another address's aisle, or change where an existing tenant fits.
        let routes: BTreeSet<_> = self
            .districts
            .iter()
            .flat_map(|district| &district.tenants)
            .flat_map(|address| {
                address
                    .public_route
                    .iter()
                    .chain(&address.service_route)
                    .chain(&address.mill_delivery_route)
                    .copied()
            })
            .collect();
        let mut reserved = BTreeSet::new();
        for (owner, district) in self.districts.iter_mut().enumerate() {
            for address in &mut district.tenants {
                let is_apron = |p: Point| {
                    !reserved.contains(&p)
                        && self
                            .chunks
                            .get(&p.chunk())
                            .is_some_and(|chunk| chunk.owns_loading_apron(owner, p))
                };
                let Some(bay) = fit_bay(world, address, is_apron, |p| routes.contains(&p)) else {
                    continue;
                };
                address.install_loading_bay(bay);
                for leaf in bay.leaves {
                    if let Some(cell) = self
                        .chunks
                        .get_mut(&leaf.chunk())
                        .and_then(|chunk| chunk.floors.get_mut(&leaf))
                    {
                        cell.2 = FloorCellKind::Door;
                    }
                }
                reserved.extend(bay.staging);
            }
        }

        // Accumulate every bay's approach before choosing optional controls,
        // so a control cannot change another bay's accepted layout.
        reserved.extend(
            self.districts
                .iter()
                .flat_map(|district| &district.tenants)
                .filter_map(WorksAddress::loading_bay)
                .flat_map(|bay| bay.approaches),
        );
        for (owner, district) in self.districts.iter_mut().enumerate() {
            for address in &mut district.tenants {
                let Some(mut bay) = address.loading_bay else {
                    continue;
                };
                let is_apron = |p: Point| {
                    !reserved.contains(&p)
                        && self
                            .chunks
                            .get(&p.chunk())
                            .is_some_and(|chunk| chunk.owns_loading_apron(owner, p))
                };
                if let Some((control, stand)) =
                    fit_control(world, address, is_apron, |p| routes.contains(&p))
                {
                    bay.control = Some(control);
                    address.loading_bay = Some(bay);
                    reserved.insert(stand);
                }
            }
        }
    }
}

impl WorksChunk {
    pub(super) fn owns_loading_apron(&self, owner: usize, point: Point) -> bool {
        self.surfaces.get(&point) == Some(&(owner, WorksSurface::Hardstand))
            && !self.fences.contains_key(&point)
            && !self.floors.contains_key(&point)
    }
}

impl WorksAddress {
    fn install_loading_bay(&mut self, bay: WorksLoadingBay) {
        open_aperture(&mut self.building, bay.leaves);
        self.loading_bay = Some(bay);
    }
}

pub(super) fn open_aperture(building: &mut crate::BuildingPlan, leaves: [Point; 3]) {
    let Some(floor) = building
        .resolved_storeys
        .as_mut()
        .and_then(|storeys| storeys.floor_mut(0))
    else {
        return;
    };
    for leaf in leaves {
        if let Ok(index) = floor.cells.binary_search_by_key(&leaf, |cell| cell.point)
            && floor.cells[index].kind == FloorCellKind::Wall
        {
            floor.cells[index].kind = FloorCellKind::Door;
            building.room_tiles.push((leaf, RoomKind::Circulation));
        }
    }
    building
        .room_tiles
        .sort_unstable_by_key(|(p, _)| (p.y, p.x));
}

fn fit_bay(
    world: &RegionalWorld,
    address: &WorksAddress,
    is_apron: impl Fn(Point) -> bool,
    on_route: impl Fn(Point) -> bool,
) -> Option<WorksLoadingBay> {
    let tenant = address.tenant;
    if tenant.kind != WorksTenantKind::Warehouse {
        return None;
    }
    let floor = address.plan().resolved_storeys.as_ref()?.floor(0)?;
    let at = |across, out| tenant.point(across, tenant.depth - 1 + out);
    let leaves = [-1, 0, 1].map(|lateral| at(lateral, 0));
    let approaches = [-1, 0, 1].map(|lateral| at(lateral, 1));
    let anchor = tenant.service_door();
    let rack = tenant.receiving_rack();
    let contact = at(0, -1);
    use FloorCellKind::{Door, Room, Wall};
    if leaves.map(|p| floor.cell(p)) != [Some(Wall), Some(Door), Some(Wall)]
        || !floor
            .props
            .iter()
            .any(|prop| prop.point == rack && prop.role == PropRole::Shelf)
        || address.service_route.iter().rev().nth(1) != Some(&approaches[1])
        || address.mill_delivery_route.iter().rev().nth(1) != Some(&approaches[1])
    {
        return None;
    }

    // The original rack sits just inside the negative leaf. It keeps its
    // address and is served from the center; both other inbound tracks stay
    // open for two metres behind the threshold.
    for lateral in -1..=1 {
        for depth in [-1, -2] {
            let p = at(lateral, depth);
            if floor.cell(p) != Some(Room(RoomKind::Storage))
                || !grade_band(world, [at(lateral, 0), p], 1)
                || (p != rack && floor.props.iter().any(|prop| prop.point == p))
            {
                return None;
            }
        }
    }
    let access_strip = (1..=2).flat_map(|depth| (-1..=1).map(move |lateral| at(lateral, depth)));
    if !access_strip.clone().all(&is_apron) || !grade_band(world, access_strip.chain(leaves), 1) {
        return None;
    }

    for side in [-1, 1] {
        let staging = [
            at(4 * side, 1),
            at(5 * side, 1),
            at(4 * side, 2),
            at(5 * side, 2),
        ];
        let branch = (1..=5).map(|across| at(across * side, 2));
        if staging.iter().copied().all(|p| is_apron(p) && !on_route(p))
            && grade_band(world, staging, 0)
            && branch.clone().all(&is_apron)
            && grade_band(world, branch, 1)
        {
            return Some(WorksLoadingBay {
                anchor,
                leaves,
                inward: tenant.inward.map(|v| -v),
                approaches,
                staging,
                contact,
                control: None,
            });
        }
    }
    None
}

fn fit_control(
    world: &RegionalWorld,
    address: &WorksAddress,
    is_clear_apron: impl Fn(Point) -> bool,
    on_route: impl Fn(Point) -> bool,
) -> Option<(Point, Point)> {
    let tenant = address.tenant;
    let floor = address.plan().resolved_storeys.as_ref()?.floor(0)?;
    [-1, 1].into_iter().find_map(|side| {
        let wall = tenant.point(2 * side, tenant.depth - 1);
        let stand = tenant.point(2 * side, tenant.depth);
        let adjacent_approach = tenant.point(side, tenant.depth);
        (floor.cell(wall) == Some(FloorCellKind::Wall)
            && floor.cell(stand).is_none()
            && is_clear_apron(stand)
            && !on_route(wall)
            && !on_route(stand)
            && grade_band(world, [stand, adjacent_approach], 1))
        .then_some((wall, stand))
    })
}

pub(super) fn grade_band(
    world: &RegionalWorld,
    points: impl IntoIterator<Item = Point>,
    tolerance: u16,
) -> bool {
    let mut min = u16::MAX;
    let mut max = 0;
    for p in points {
        let Some(sample) = world.atlas.sample(p) else {
            return false;
        };
        min = min.min(sample.elevation_m);
        max = max.max(sample.elevation_m);
    }
    max.saturating_sub(min) <= tolerance
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::{Feature, regional::HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION};

    #[test]
    fn blocked_throats_and_reserved_aprons_keep_the_original_receiving_door() {
        let world =
            RegionalWorld::with_version(170219, HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION)
                .unwrap();
        let address = world.works_tenant_at(Point::new(18992, 263983)).unwrap();
        let paved = |p| world.works_surface_at(p) == Some(WorksSurface::Hardstand);
        let bay = fit_bay(&world, address, paved, |_| false).unwrap();

        assert!(
            fit_bay(
                &world,
                address,
                |p| paved(p) && p != bay.approaches[2],
                |_| false
            )
            .is_none()
        );
        let tenant = address.tenant;
        let west = tenant.point(-4, tenant.depth);
        let east = tenant.point(4, tenant.depth);
        assert_eq!(bay.staging[0], west);
        let alternate = fit_bay(&world, address, paved, |p| p == west).unwrap();
        assert_eq!(alternate.staging[0], east);
        assert!(fit_bay(&world, address, paved, |p| p == west || p == east).is_none());
        let west_wall = tenant.point(-2, tenant.depth - 1);
        let west_stand = tenant.point(-2, tenant.depth);
        let east_wall = tenant.point(2, tenant.depth - 1);
        let east_stand = tenant.point(2, tenant.depth);
        assert_eq!(
            fit_control(&world, address, paved, |_| false),
            Some((west_wall, west_stand))
        );
        assert_eq!(
            fit_control(&world, address, |p| paved(p) && p != west_stand, |_| false),
            Some((east_wall, east_stand))
        );
        assert!(
            fit_control(
                &world,
                address,
                |p| paved(p) && p != west_stand,
                |p| p == east_stand
            )
            .is_none()
        );
        assert!(address.loading_bay().is_none());
        assert_eq!(
            bay.leaves.map(|p| world.tile(p).feature),
            [
                Some(Feature::Wall),
                Some(Feature::Door),
                Some(Feature::Wall)
            ]
        );
    }
}

#[cfg(test)]
mod hardening_tests {
    use super::*;
    use crate::{BuildingKind, BuildingPlan};

    #[test]
    fn open_aperture_is_noop_when_storeys_are_missing() {
        let p = Point::new(10, 20);
        let mut plan = BuildingPlan {
            id: p,
            kind: BuildingKind::Workshop,
            storeys: 1,
            door: p,
            supply: p,
            tiles: vec![p],
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        open_aperture(&mut plan, [p, p, p]);
        assert!(plan.room_tiles.is_empty());
    }
}
