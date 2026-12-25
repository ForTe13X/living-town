//! Keep the dispatch aisle fixed while fitting a wider shell around a second dock.
use super::{
    RegionalWorld, WorksAddress, WorksAtlas, WorksLoadingBay, WorksTenant, WorksTenantKind, bare,
    loading_bay::{grade_band, open_aperture},
};
use crate::{BuildingPlan, Point, PropRole, PropSlot, RoomKind, storeys::FloorCellKind};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
pub struct WorksReceivingRoute<'a> {
    pub receiver: Point,
    pub route: &'a [Point],
    pub bay: Option<&'a WorksLoadingBay>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct SecondaryReceiving {
    rack: PropSlot,
    bay: WorksLoadingBay,
    route: Vec<Point>,
}

impl WorksAddress {
    /// The canonical freight bay remains first for existing callers.
    pub fn loading_bays(&self) -> impl Iterator<Item = &WorksLoadingBay> {
        self.loading_bay
            .iter()
            .chain(self.secondary_receiving.iter().map(|r| &r.bay))
    }

    pub fn receiving_routes(&self) -> impl Iterator<Item = WorksReceivingRoute<'_>> {
        std::iter::once(WorksReceivingRoute {
            receiver: self.tenant.receiving_rack(),
            route: &self.mill_delivery_route,
            bay: self.loading_bay(),
        })
        .chain(
            self.secondary_receiving
                .iter()
                .map(|r| WorksReceivingRoute {
                    receiver: r.rack.point,
                    route: &r.route,
                    bay: Some(&r.bay),
                }),
        )
    }

    pub fn receiving_route(&self, rack: Point) -> Option<WorksReceivingRoute<'_>> {
        self.receiving_routes().find(|route| route.receiver == rack)
    }
}

pub(super) struct Proposal {
    district: usize,
    address: usize,
    tenant: WorksTenant,
    building: BuildingPlan,
    receiving: SecondaryReceiving,
}

impl WorksAtlas {
    pub(super) fn propose_secondary_bays(&self, world: &RegionalWorld) -> Vec<Proposal> {
        let routes: BTreeSet<_> = self
            .districts
            .iter()
            .flat_map(|d| &d.tenants)
            .flat_map(|a| {
                a.public_route
                    .iter()
                    .chain(&a.service_route)
                    .chain(&a.mill_delivery_route)
            })
            .copied()
            .collect();
        let mut reserved: BTreeSet<_> = self
            .districts
            .iter()
            .flat_map(|district| &district.tenants)
            .filter_map(WorksAddress::loading_bay)
            .flat_map(apron_reserve)
            .collect();
        let mut claimed = BTreeSet::new();
        let mut proposals = Vec::new();
        for (district, site) in self.districts.iter().enumerate() {
            for (index, address) in site.tenants.iter().enumerate() {
                let tenant = address.tenant;
                if tenant.kind != WorksTenantKind::Warehouse || tenant.width != 24 {
                    continue;
                }
                let Some(primary) = address.loading_bay() else {
                    continue;
                };
                let clear_apron = |p: Point| {
                    self.chunks
                        .get(&p.chunk())
                        .is_some_and(|c| c.owns_loading_apron(district, p))
                        && !routes.contains(&p)
                        && !reserved.contains(&p)
                };
                for side in [1, -1] {
                    let column = if side < 0 {
                        -tenant.left_of_aisle - 1
                    } else {
                        tenant.width - tenant.left_of_aisle
                    };
                    let extension = || (0..tenant.depth).map(|y| tenant.point(column, y));
                    if !extension().all(|p| {
                        !claimed.contains(&p) && !routes.contains(&p) && bare(world, p).is_some()
                    }) {
                        continue;
                    }
                    let mut wider = tenant;
                    wider.width += 1;
                    wider.left_of_aisle += i32::from(side < 0);
                    let mut building = wider.plan();
                    if !grade_band(world, building.tiles.iter().copied(), 4) {
                        continue;
                    }
                    open_aperture(&mut building, primary.leaves);
                    let Some(receiving) = [6, -6, 5, -5]
                        .into_iter()
                        .find_map(|center| fit_bay(world, address, &building, center, clear_apron))
                    else {
                        continue;
                    };
                    open_aperture(&mut building, receiving.bay.leaves);
                    building.props.push(receiving.rack);
                    building.props.sort_unstable_by_key(|slot| slot.point);
                    if let Some(floor) = building
                        .resolved_storeys
                        .as_mut()
                        .and_then(|storeys| storeys.floor_mut(0))
                    {
                        floor.props = building.props.clone();
                    }
                    claimed.extend(extension());
                    reserved.extend(apron_reserve(&receiving.bay));
                    reserved.extend(
                        receiving
                            .route
                            .iter()
                            .copied()
                            .filter(|p| !routes.contains(p)),
                    );
                    proposals.push(Proposal {
                        district,
                        address: index,
                        tenant: wider,
                        building,
                        receiving,
                    });
                    break;
                }
            }
        }
        proposals
    }

    pub(super) fn add_secondary_bays(&mut self, proposals: Vec<Proposal>) {
        for p in proposals {
            if let Some(floor) = p
                .building
                .resolved_storeys
                .as_ref()
                .and_then(|storeys| storeys.floor(0))
            {
                for cell in &floor.cells {
                    let chunk = self.chunks.entry(cell.point.chunk()).or_default();
                    chunk
                        .floors
                        .insert(cell.point, (p.district, p.address, cell.kind));
                    chunk.addresses.insert((p.district, p.address));
                }
            }
            let address = &mut self.districts[p.district].tenants[p.address];
            address.tenant = p.tenant;
            address.building = p.building;
            address.secondary_receiving = Some(p.receiving);
        }
    }
}

fn apron_reserve(bay: &WorksLoadingBay) -> impl Iterator<Item = Point> {
    let control = bay
        .control
        .map(|wall| Point::new(wall.x - bay.inward[0], wall.y - bay.inward[1]));
    bay.approaches.into_iter().chain(bay.staging).chain(control)
}

fn fit_bay(
    world: &RegionalWorld,
    address: &WorksAddress,
    building: &BuildingPlan,
    center: i32,
    clear_apron: impl Fn(Point) -> bool,
) -> Option<SecondaryReceiving> {
    use FloorCellKind::{Room, Wall};
    let tenant = address.tenant;
    let floor = building.resolved_storeys.as_ref()?.floor(0)?;
    let side = center.signum();
    let at = |x, y| tenant.point(x, tenant.depth - 1 + y);
    let leaves = [-1, 0, 1].map(|x| at(center + x, 0));
    let approaches = [-1, 0, 1].map(|x| at(center + x, 1));
    let inside = (-1..=1).flat_map(|x| [-1, -2].map(move |y| at(center + x, y)));
    let outside = (-1..=1).flat_map(|x| [1, 2].map(move |y| at(center + x, y)));
    if !leaves.iter().all(|&p| floor.cell(p) == Some(Wall))
        || !inside.clone().all(|p| {
            floor.cell(p) == Some(Room(RoomKind::Storage))
                && !floor.props.iter().any(|slot| slot.point == p)
        })
        || !outside.clone().all(&clear_apron)
        || !grade_band(world, leaves.into_iter().chain(inside).chain(outside), 1)
    {
        return None;
    }
    // Branch onto the second apron row, ahead of either bay's unloading stand.
    let join = address
        .mill_delivery_route
        .iter()
        .position(|&p| p == at(0, 2))?;
    let leg = (1..=center.abs())
        .map(|x| at(x * side, 2))
        .chain([at(center, 1)]);
    if !leg.clone().all(&clear_apron)
        || !grade_band(world, std::iter::once(at(0, 2)).chain(leg.clone()), 1)
    {
        return None;
    }
    let staging = [
        at(center + 2 * side, 1),
        at(center + 3 * side, 1),
        at(center + 2 * side, 2),
        at(center + 3 * side, 2),
    ];
    if !staging.into_iter().all(&clear_apron) || !grade_band(world, staging, 0) {
        return None;
    }
    let control_x = center - 2 * side;
    let control = at(control_x, 0);
    let control_stand = at(control_x, 1);
    if floor.cell(control) != Some(Wall)
        || !clear_apron(control_stand)
        || !grade_band(world, [control_stand, at(center - side, 1)], 1)
    {
        return None;
    }
    let anchor = at(center, 0);
    let contact = at(center, -1);
    let rack = at(center + side, -1);
    let facing = [[0, -1], [1, 0], [0, 1], [-1, 0]]
        .iter()
        .position(|&axis| axis == [contact.x - rack.x, contact.y - rack.y])? as u8;
    Some(SecondaryReceiving {
        rack: PropSlot {
            point: rack,
            role: PropRole::Shelf,
            facing,
        },
        bay: WorksLoadingBay {
            anchor,
            leaves,
            inward: tenant.inward.map(|d| -d),
            approaches,
            staging,
            contact,
            control: Some(control),
        },
        route: address.mill_delivery_route[..=join]
            .iter()
            .copied()
            .chain(leg)
            .chain([anchor])
            .collect(),
    })
}
