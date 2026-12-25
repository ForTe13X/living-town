//! Reserve hardware receiving at the end of an accepted side approach.

use super::TractCompound;
use crate::{
    Point, PropRole, RoomKind,
    regional::TractParcel,
    storeys::{FloorCellKind, FloorEdgeKind},
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HardwareFit {
    /// The signed 2 × 2 staging rectangle, with an exclusive maximum.
    pub loading_min: Point,
    pub loading_max: Point,
    /// Clear handling position on the receiving route beside the staging.
    pub loading_approach: Point,
    /// Cardinal approach from the side sidewalk, through the goods door to the stock shelf side.
    pub receiving_route: Vec<Point>,
}

pub(super) fn fit(compound: &TractCompound, second: &TractParcel) -> Option<HardwareFit> {
    let side = compound.side_receiving.as_ref()?;
    let [dx, dy] = compound.forward;
    // The existing HighStreet fitter reserves east and west curb frontages.
    // Eight metres leaves room for the existing shelving and the bulk stock aisle.
    if compound.is_compact() || dx != 0 || second.max.x - second.min.x < 8 {
        return None;
    }
    let shop = compound.stationery;
    let floor = second.plan_ref()?.resolved_storeys.as_ref()?.floor(0)?;
    if floor.cell(shop.receiving) != Some(FloorCellKind::Door)
        || floor.cell(shop.stock) != Some(FloorCellKind::Room(RoomKind::Storage))
        || !floor
            .props
            .iter()
            .any(|p| p.point == shop.stock && p.role == PropRole::Shelf)
    {
        return None;
    }
    let rear_aisle = Point::new(shop.receiving.x, shop.stock_side.y);
    let inside: Vec<_> = axis(shop.receiving, rear_aisle)
        .chain(axis(rear_aisle, shop.stock_side).skip(1))
        .collect();
    if inside.iter().skip(1).any(|&p| {
        floor.cell(p) != Some(FloorCellKind::Room(RoomKind::Storage))
            || floor.props.iter().any(|slot| slot.point == p)
    }) || inside.windows(2).any(|step| {
        floor
            .edge_between(step[0], step[1])
            .is_some_and(|edge| !matches!(edge.kind, FloorEdgeKind::Door { .. }))
    }) {
        return None;
    }

    let apron_turn = Point::new(shop.receiving.x, side.apron.y);
    let outdoor: Vec<_> = axis(side.sidewalk, side.apron)
        .chain(axis(side.apron, apron_turn).skip(1))
        .chain(axis(apron_turn, shop.receiving).skip(1))
        .collect();
    if outdoor[1..outdoor.len() - 1].iter().any(|&p| {
        !side.paved(p)
            && compound.receiving_apron.binary_search(&p).is_err()
            && compound.service_lane.binary_search(&p).is_err()
    }) {
        return None;
    }

    let mut bays = Vec::new();
    for aisle in outdoor.windows(2).filter(|p| p[0].y == p[1].y) {
        for outward in [dy, -dy] {
            let x = aisle[0].x.min(aisle[1].x);
            let y = (aisle[0].y + outward).min(aisle[0].y + 2 * outward);
            let min = Point::new(x, y);
            let max = Point::new(x + 2, y + 2);
            let legal = |p: Point| {
                let keeps_thresholds_clear = [shop.receiving, compound.produce.receiving]
                    .into_iter()
                    .all(|door| {
                        p.x.abs_diff(door.x) > 1 || !(1..=3).contains(&((p.y - door.y) * dy))
                    });
                compound.receiving_apron.binary_search(&p).is_ok()
                    && keeps_thresholds_clear
                    && !outdoor.contains(&p)
                    && (p.x != side.apron.x || p.y.abs_diff(side.apron.y) > 1)
            };
            if min.x > second.min.x
                && max.x < second.max.x
                && (min.x..max.x).all(|x| (min.y..max.y).all(|y| legal(Point::new(x, y))))
            {
                let approach = aisle[0];
                let travel =
                    approach.x.abs_diff(shop.receiving.x) + approach.y.abs_diff(shop.receiving.y);
                bays.push((travel, min, max, approach));
            }
        }
    }
    let (_, loading_min, loading_max, loading_approach) = bays.into_iter().min()?;
    let receiving_route = outdoor
        .into_iter()
        .chain(inside.into_iter().skip(1))
        .collect();
    Some(HardwareFit {
        loading_min,
        loading_max,
        loading_approach,
        receiving_route,
    })
}

fn axis(from: Point, to: Point) -> impl Iterator<Item = Point> {
    debug_assert!(from.x == to.x || from.y == to.y);
    let dx = (to.x - from.x).signum();
    let dy = (to.y - from.y).signum();
    let steps = from.x.abs_diff(to.x) + from.y.abs_diff(to.y);
    (0..=steps).map(move |i| Point::new(from.x + i as i32 * dx, from.y + i as i32 * dy))
}
