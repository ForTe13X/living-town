//! Live passenger information for fitted bus-to-subway forecourts.
use crate::{Sandbox, WorldSource};
use serde::Serialize;
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct SubwayTransferDeparture {
    pub line: Point,
    pub stop: usize,
    pub boarding: StoreyPosition,
    /// The opposite station ID for rail, or the opposite curb's signed destination for bus.
    pub destination: Point,
    /// The scheduled doors are fully open at this boarding contact.
    pub open: bool,
    pub ticks_until_boarding: u64,
    /// The bus is currently yielding to someone in its path.
    pub yielding: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct SubwayTransferService {
    pub station: Point,
    pub bus: SubwayTransferDeparture,
    pub rail: Option<SubwayTransferDeparture>,
}

impl Sandbox {
    fn bus_transfer_departure(
        &self,
        line: Point,
        stop_index: usize,
    ) -> Option<SubwayTransferDeparture> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let line = region.bus_loop(line)?;
        let stop = line.stops.get(stop_index)?;
        let other = line.stops.get(1 - stop_index)?;
        let bus_pose = self.bus_pose(line.id)?;
        Some(SubwayTransferDeparture {
            line: line.id,
            stop: stop_index,
            boarding: StoreyPosition {
                point: stop.boarding,
                level: 0,
            },
            destination: other.destination,
            open: bus_pose.berth == Some(stop_index),
            ticks_until_boarding: self.bus_arrival_ticks(line.id, stop_index)?,
            yielding: bus_pose.yielding,
        })
    }

    /// Read the live local bus at the town interchange's signed boarding contact.
    pub fn airport_coach_bus_departure(&self, bus: Point) -> Option<SubwayTransferDeparture> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let bay = region.airport_coach_bay(bus)?;
        self.bus_transfer_departure(bus, bay.stop)
    }

    /// Project both services from their current clocks and the court's signed transfer.
    pub fn subway_transfer_service(&self, station: Point) -> Option<SubwayTransferService> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let court = region.subway_transfer_court(station)?;
        let bus = self.bus_transfer_departure(court.line, court.stop)?;
        let rail = region.subway_rail_lines().find_map(|line| {
            let stop = line.stops.iter().position(|stop| stop.station == station)?;
            let pose = self.train_pose(line.id)?;
            Some(SubwayTransferDeparture {
                line: line.id,
                stop,
                boarding: line.stops[stop].boarding,
                destination: line.stops[1 - stop].station,
                open: pose.berth == Some(stop),
                ticks_until_boarding: self.train_arrival_ticks(line.id, stop)?,
                yielding: false,
            })
        });
        Some(SubwayTransferService { station, bus, rail })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WORLD_TICK;
    use worldgen::regional::RegionalWorld;

    #[test]
    fn the_fitted_board_follows_the_live_berths_after_a_missed_train_and_save() {
        let region = RegionalWorld::new(42).unwrap();
        let station = region
            .subway_rail_lines()
            .map(|line| line.stops[0].station)
            .find(|&station| region.subway_transfer_court(station).is_some())
            .expect("an ordinary rail origin has a fitted transfer court");
        let mut world = Sandbox::from_region_at(region, station).unwrap();
        let first = world.subway_transfer_service(station).unwrap();
        let train = first.rail.unwrap();
        assert!(train.open);
        assert_eq!(train.ticks_until_boarding, 0);
        assert_eq!(
            world.train_pose(train.line).unwrap().berth,
            Some(train.stop)
        );

        let closed = (0..24)
            .find_map(|_| {
                world.advance_time(WORLD_TICK);
                let forecast = world.subway_transfer_service(station)?;
                let rail = forecast.rail?;
                (!rail.open).then_some(forecast)
            })
            .expect("the missed train's doors close on the scheduled cycle");
        let upcoming = closed.rail.unwrap();
        assert_eq!(upcoming.boarding, train.boarding);
        assert!(upcoming.ticks_until_boarding > 0);
        assert_eq!(
            world.train_arrival_ticks(train.line, train.stop),
            Some(upcoming.ticks_until_boarding)
        );
        let bus_pose = world.bus_pose(closed.bus.line).unwrap();
        assert_eq!(closed.bus.open, bus_pose.berth == Some(closed.bus.stop));
        assert_eq!(closed.bus.yielding, bus_pose.yielding);
        assert_eq!(
            world.bus_arrival_ticks(closed.bus.line, closed.bus.stop),
            Some(closed.bus.ticks_until_boarding)
        );

        let save = world.to_json().unwrap();
        let mut restored = world.restore_json(&save).unwrap();
        assert_eq!(restored.to_json().unwrap(), save);
        assert_eq!(restored.subway_transfer_service(station), Some(closed));
        restored.advance_time(WORLD_TICK * u32::try_from(upcoming.ticks_until_boarding).unwrap());
        let returned = restored
            .subway_transfer_service(station)
            .unwrap()
            .rail
            .unwrap();
        assert!(returned.open);
        assert_eq!(returned.ticks_until_boarding, 0);
    }
}
