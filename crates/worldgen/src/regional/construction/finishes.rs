//! Outdoor surfacing derived after parcel geometry and access are signed.

use std::collections::BTreeMap;

use crate::Point;

use super::{ConstructionFinish, ConstructionTile, YardCells, layout::Layout};
use crate::regional::{
    RegionalWorld,
    feed_mills::site::{Frame, valid_grade},
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct FinishZones(BTreeMap<Point, ConstructionFinish>);

impl FinishZones {
    pub(super) fn fit(
        world: &RegionalWorld,
        frame: Frame,
        apron: i32,
        lane: i32,
        layout: &Layout,
        cells: &YardCells,
    ) -> Self {
        use ConstructionFinish::*;
        use ConstructionTile::{Ground, OutdoorFixture, Staff};

        let mut zones = BTreeMap::new();
        let grade = |point| world.atlas().sample(point).map(|land| land.elevation_m);
        let ground = |point| cells.get(&point) == Some(&Ground);
        let surface = |point| matches!(cells.get(&point), Some(Ground | OutdoorFixture));

        let open_yard = layout.building.is_none();
        if open_yard {
            let local = frame.local(layout.machine.point);
            let level = grade(layout.machine.point);
            for (left, right, front, back) in [(-2, 2, -2, 1), (-1, 2, -1, 0), (-1, 1, -1, 0)] {
                let pad: Vec<_> = (front..=back)
                    .flat_map(|y| (left..=right).map(move |x| frame.at(local.x + x, local.y + y)))
                    .collect();
                if pad.iter().all(|&p| surface(p) && grade(p) == level) {
                    zones.extend(pad.into_iter().map(|point| (point, CrusherPad)));
                    break;
                }
            }
            // Ground around the open bins supports handling without adding a
            // physical edge. The signed fixture cells remain blocked.
            for station in [layout.intake, layout.output, layout.auxiliary] {
                let local = frame.local(station.point);
                let level = grade(station.point);
                for y in -1..=1 {
                    for x in -1..=1 {
                        let p = frame.at(local.x + x, local.y + y);
                        if surface(p) && grade(p) == level {
                            zones.entry(p).or_insert(ServiceConcrete);
                        }
                    }
                }
            }
        }

        // Follow the signed freight path through the exterior court and leave
        // the enclosed grade floor on its own finish schedule.
        for &point in &layout.service {
            if !matches!(cells.get(&point), Some(Staff | Ground)) {
                continue;
            }
            zones.insert(point, ServiceConcrete);
            let local = frame.local(point);
            for side in [-1, 1] {
                let shoulder = frame.at(local.x, local.y + side);
                if ground(shoulder) && grade(shoulder) == grade(point) {
                    zones.entry(shoulder).or_insert(ServiceConcrete);
                }
            }
        }

        for &point in &layout.operating {
            if ground(point) {
                zones.entry(point).or_insert(PedestrianConcrete);
            }
        }

        // Residual frontage is flanked by the staff walk and the seven-metre
        // truck sweeps. Filter signed working routes even on unstamped ground.
        let frontage = |point| {
            ground(point) && !layout.operating.contains(&point) && !layout.service.contains(&point)
        };
        let across = 2..=lane - 4;
        let margin = |y, side| across.clone().map(move |x| frame.at(x * side, y));
        for y in apron..=apron + 2 {
            for side in [-1, 1] {
                for point in margin(y, side).filter(|&p| frontage(p)) {
                    zones.entry(point).or_insert(Verge);
                }
            }
        }

        // An uninterrupted shallow strip sits beside the planting. Signed
        // grade is reused without grading, excavating or blocking the cells.
        for (side, y) in [
            (1, apron + 2),
            (-1, apron + 2),
            (1, apron + 1),
            (-1, apron + 1),
        ] {
            let run: Vec<_> = margin(y, side).collect();
            if run.iter().all(|p| zones.get(p) == Some(&Verge)) && valid_grade(world, &run) {
                zones.extend(run.into_iter().map(|point| (point, Drainage)));
                break;
            }
        }
        Self(zones)
    }

    pub(super) fn get(&self, point: Point) -> Option<ConstructionFinish> {
        self.0.get(&point).copied()
    }
}
