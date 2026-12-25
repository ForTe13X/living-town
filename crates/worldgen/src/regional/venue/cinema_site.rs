//! Expand a connected town service address into a two-screen property when its block has room.
use super::{CivicVenue, twin};
use crate::{
    BuildingKind, BuildingPlan, Point, Terrain,
    region::SettlementKind,
    regional::{
        RegionalWorld, SettlementTract, TractParcel, TractParcelKind, TractTile,
        tract::site::within,
    },
    sample,
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TwinCinemaAccess {
    pub entrance: Point,
    pub inward: [i32; 2],
    pub settlement: u32,
    pub regional_road: [u32; 2],
    /// From the classified link through the local street to the curb nearest the main door.
    pub regional_curb_to_street: Vec<Point>,
    /// From that curb across the sidewalk and entrance walk to the main door.
    pub street_to_door: Vec<Point>,
}

impl RegionalWorld {
    pub fn twin_cinema_access(&self) -> Option<&TwinCinemaAccess> {
        self.twin_cinema_access.as_ref()
    }

    pub fn twin_cinemas(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.public_venues().filter(|plan| twin::is_twin(plan))
    }

    pub(in crate::regional) fn fit_twin_cinema(&mut self) {
        let mut candidates: Vec<_> = self
            .settlement_tracts()
            .iter()
            .filter(|tract| tract.tier >= SettlementKind::Town)
            .flat_map(|tract| {
                tract.parcels.iter().filter_map(move |parcel| {
                    let plan = parcel.plan_ref()?;
                    if parcel.kind != TractParcelKind::Service
                        || plan.kind != BuildingKind::Civic
                        || plan.civic_venue() == Some(CivicVenue::Bank)
                    {
                        return None;
                    }
                    Some((
                        tract,
                        parcel,
                        plan.civic_venue() == Some(CivicVenue::Cinema),
                    ))
                })
            })
            .collect();
        candidates.sort_unstable_by_key(|(tract, parcel, cinema)| {
            (
                !cinema,
                tract.tier,
                sample(self.seed, 0x9a84_2963, parcel.id.x, parcel.id.y),
                parcel.id,
            )
        });
        let choice = candidates.into_iter().find_map(|(tract, parcel, _)| {
            let plan = twin::build(self.seed, parcel.id, parcel.forward);
            let (min, max) = reserve(self, tract, parcel, &plan)?;
            let access = street(self, tract, parcel)?;
            Some((plan, min, max, access))
        });
        if let Some((plan, min, max, access)) = choice
            && let Some(parcel) = self
                .tracts
                .service_parcels_mut()
                .find(|p| p.id == access.entrance)
        {
            parcel.min = min;
            parcel.max = max;
            parcel.plan = Some(plan);
            self.twin_cinema_access = Some(access);
        }
    }
}

fn reserve(
    world: &RegionalWorld,
    tract: &SettlementTract,
    parcel: &TractParcel,
    plan: &BuildingPlan,
) -> Option<(Point, Point)> {
    let block = tract
        .blocks
        .iter()
        .find(|b| within(parcel.id, b.min, b.max))?;
    let (mut min, mut max) = (parcel.min, parcel.max);
    for &point in &plan.tiles {
        min.x = min.x.min(point.x);
        min.y = min.y.min(point.y);
        max.x = max.x.max(point.x + 1);
        max.y = max.y.max(point.y + 1);
    }
    if !within(min, block.min, block.max)
        || !within(Point::new(max.x - 1, max.y - 1), block.min, block.max)
        || tract.parcels.iter().any(|p| {
            p.id != parcel.id
                && min.x < p.max.x
                && p.min.x < max.x
                && min.y < p.max.y
                && p.min.y < max.y
        })
    {
        return None;
    }
    let mut low = u16::MAX;
    let mut high = 0;
    for y in min.y..max.y {
        for x in min.x..max.x {
            let q = Point::new(x, y);
            if !world.atlas().is_dry_ground(q) {
                return None;
            }
            let elevation = world.atlas().sample(q)?.elevation_m;
            low = low.min(elevation);
            high = high.max(elevation);
            if high - low > 3 {
                return None;
            }
            if !within(q, parcel.min, parcel.max) && tract.tile(q) != Some(TractTile::Meadow) {
                return None;
            }
        }
    }
    // A cross-street, park or retained access can lie within a block. No part of the
    // new floor may cover it, even if the unspecialized civic plan was smaller.
    plan.tiles
        .iter()
        .all(|&q| {
            parcel.floor_cell(q).is_some()
                || matches!(tract.tile(q), Some(TractTile::Lawn | TractTile::Meadow))
        })
        .then_some((min, max))
}

fn street(
    world: &RegionalWorld,
    tract: &SettlementTract,
    parcel: &TractParcel,
) -> Option<TwinCinemaAccess> {
    let door = parcel.id;
    let [dx, dy] = parcel.forward;
    let mut path = vec![door];
    for n in 1..=32 {
        let p = Point::new(door.x - n * dx, door.y - n * dy);
        path.push(p);
        match tract.tile(p)? {
            TractTile::Street => break,
            TractTile::Path | TractTile::Sidewalk => {}
            _ => return None,
        }
    }
    path.reverse();
    let curb = path[0];
    if tract.tile(curb) != Some(TractTile::Street)
        || !world.road_link_covers(tract.road[0], tract.road[1], tract.access)
    {
        return None;
    }
    let mut road = vec![tract.access];
    for p in tract.street_centerline() {
        road.push(p);
        let delta = (p.x - curb.x) * dy - (p.y - curb.y) * dx;
        if delta == 0 {
            break;
        }
    }
    let mut p = *road.last()?;
    if (p.x - curb.x) * dy != (p.y - curb.y) * dx {
        return None;
    }
    while p != curb {
        p = Point::new(p.x + (curb.x - p.x).signum(), p.y + (curb.y - p.y).signum());
        road.push(p);
    }
    if !road.iter().all(|&p| world.tile(p).terrain == Terrain::Road) {
        return None;
    }
    Some(TwinCinemaAccess {
        entrance: door,
        inward: parcel.forward,
        settlement: tract.settlement,
        regional_road: tract.road,
        regional_curb_to_street: road,
        street_to_door: path,
    })
}
