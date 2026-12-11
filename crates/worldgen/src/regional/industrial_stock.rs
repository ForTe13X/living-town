//! Fit permanent industrial carriers to existing, usable shelf addresses.
use super::{
    FactorySector, INDUSTRIAL_STOCK_RACK_REGION_GENERATOR_VERSION, RegionalWorld, StockistZone,
    WorksTenantKind, WorksWarehouseZone,
};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet};

const FACINGS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum IndustrialRackKind {
    Receiving,
    Bulk,
    Timber,
    Textile,
    Food,
    SteelCradle,
    SleeveDispatch,
}

impl IndustrialRackKind {
    /// Clear deck planes, measured from the rack's feet in the modular asset.
    pub fn deck_heights_mm(self) -> &'static [u16] {
        match self {
            Self::Receiving | Self::SteelCradle | Self::SleeveDispatch => &[235, 770],
            Self::Bulk | Self::Timber | Self::Textile | Self::Food => &[250, 780, 1310],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndustrialStockRack {
    pub slot: PropSlot,
    pub stand: Point,
    pub kind: IndustrialRackKind,
    /// Adjacent same-facing bulk bays, left and right relative to the working direction.
    pub joins: [bool; 2],
    /// A waybill's signed receiving address. Staging shelves also use the low edition.
    pub dock: bool,
}

impl RegionalWorld {
    pub fn industrial_stock_racks(
        &self,
        building: &BuildingPlan,
        floor: &FloorPlan,
    ) -> Vec<IndustrialStockRack> {
        use IndustrialRackKind::*;
        if self.version() < INDUSTRIAL_STOCK_RACK_REGION_GENERATOR_VERSION
            || floor.level != 0
            || building.kind != BuildingKind::Workshop
        {
            return Vec::new();
        }
        let warehouse = self.works_tenant_at(building.id).filter(|a| {
            a.tenant.door == building.id && a.tenant.kind == WorksTenantKind::Warehouse
        });
        let industry = self
            .industrial_site_at(building.id)
            .filter(|site| site.id == building.id);
        let sector = industry.and_then(|site| site.factory);
        let stockist = industry.filter(|site| site.has_stockist_floor());
        if warehouse.is_none() && sector.is_none() && stockist.is_none() {
            return Vec::new();
        }
        let steel = stockist.and_then(|site| site.stockist_steel_contacts());

        let solids: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
        let receivers: BTreeSet<_> = warehouse
            .into_iter()
            .flat_map(|a| a.receiving_routes().map(|r| r.receiver))
            .collect();
        let mut racks: BTreeMap<_, _> = floor
            .props
            .iter()
            .copied()
            .filter_map(|slot| {
                if slot.role != PropRole::Shelf {
                    return None;
                }
                let p = slot.point;
                let (dx, dy) = *FACINGS.get(usize::from(slot.facing))?;
                let stand = Point::new(p.x + dx, p.y + dy);
                let room = floor.cell(p)?;
                let stand_room = floor.cell(stand)?;
                let working_aisle = (sector.is_some() || stockist.is_some())
                    && stand_room == FloorCellKind::Room(RoomKind::Circulation);
                if (stand_room != room && !working_aisle)
                    || solids.contains(&stand)
                    || floor.edge_between(p, stand).is_some()
                {
                    return None;
                }
                let dock = receivers.contains(&p);
                let kind = if let Some(address) = warehouse {
                    if room != FloorCellKind::Room(RoomKind::Storage) {
                        return None;
                    }
                    if dock
                        || address.warehouse_layout().and_then(|fit| fit.zone_at(p))
                            == Some(WorksWarehouseZone::Receiving)
                    {
                        Receiving
                    } else {
                        Bulk
                    }
                } else if let Some(site) = stockist {
                    match (steel, site.stockist_zone(p)?) {
                        (Some([raw, _]), _) if p == raw => SteelCradle,
                        (Some([_, finished]), _) if p == finished => SleeveDispatch,
                        (_, StockistZone::Receiving | StockistZone::Dispatch) => Receiving,
                        (_, StockistZone::Bulk | StockistZone::Reserve) => Bulk,
                        _ => return None,
                    }
                } else {
                    if !matches!(
                        room,
                        FloorCellKind::Room(
                            RoomKind::Storage | RoomKind::Workshop | RoomKind::Kitchen
                        )
                    ) {
                        return None;
                    }
                    match sector? {
                        FactorySector::WoodProducts => Timber,
                        FactorySector::TextileMill => Textile,
                        FactorySector::FoodProcessing => Food,
                        FactorySector::Metalworking => Bulk,
                    }
                };
                Some((
                    p,
                    IndustrialStockRack {
                        slot,
                        stand,
                        kind,
                        joins: [false; 2],
                        dock,
                    },
                ))
            })
            .collect();
        let bulk: BTreeMap<_, _> = racks
            .values()
            .filter(|r| r.kind == Bulk)
            .map(|r| (r.slot.point, (r.slot.facing, r.stand)))
            .collect();
        for rack in racks.values_mut().filter(|r| r.kind == Bulk) {
            let p = rack.slot.point;
            let (dx, dy) = FACINGS[usize::from(rack.slot.facing)];
            rack.joins = [1, -1].map(|sign| {
                let q = Point::new(p.x + sign * dy, p.y - sign * dx);
                bulk.get(&q).is_some_and(|&(facing, stand)| {
                    facing == rack.slot.facing
                        && floor.edge_between(p, q).is_none()
                        && floor.edge_between(rack.stand, stand).is_none()
                })
            });
        }
        racks.into_values().collect()
    }
}
