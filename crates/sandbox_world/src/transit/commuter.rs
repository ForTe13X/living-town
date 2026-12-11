use super::{Circuit, METRES_PER_TICK, region};
use crate::Sandbox;
use worldgen::{Point, regional::BusStop};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BusCommuterActivity {
    Walking,
    Waiting,
    Aboard,
    Visiting,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusCommuter {
    pub id: u64,
    pub home: Point,
    pub position: [f32; 2],
    pub forward: [f32; 2],
    pub activity: BusCommuterActivity,
    pub walked_metres: f32,
}

impl Sandbox {
    pub fn bus_commuter(&self, line: Point) -> Option<BusCommuter> {
        let run = Circuit::new(region(self.worldgen())?.bus_loop(line)?);
        let phase = self.transit.phase(run, self.inhabitant_tick());
        let yielding = self.riding_bus().is_none()
            && self.riding_airport_link().is_none()
            && self.riding_airport_coach().is_none()
            && self.player_level == 0
            && run.yields_to(phase, self.player);
        Some(self.commuter_for(run, yielding))
    }

    pub(super) fn commuter_for(&self, run: Circuit<'_>, yielding: bool) -> BusCommuter {
        let circuit = run.cycle / METRES_PER_TICK;
        let destination_offset = run.second_arrival / METRES_PER_TICK;
        let [home, destination] = &run.line.stops;
        // Leave time for both signed walks and a visit. The resident uses a later bus
        // if the earliest return would cut the visit or either walking leg short.
        let stay = |stop: &BusStop| (2 * stop.walk.len() as u64 + 12).div_ceil(circuit) * circuit;
        let home_stay = stay(home);
        let destination_stay = stay(destination);
        let period = home_stay + destination_stay + circuit;
        let home_board = home_stay + 3;
        let destination_alight = home_stay + destination_offset + 2;
        let destination_board = home_stay + destination_stay + destination_offset + 3;
        let served = self
            .transit
            .service_clock(run.line.id, self.inhabitant_tick());
        let whole = (served % period + home_stay) % period;
        let fraction = if yielding { 0.0 } else { self.tick_fraction() };
        let tick = whole as f32 + fraction;
        let (position, forward, activity, walked_metres) = if (2..home_board).contains(&whole) {
            land(run, home, tick - 2.0, home_board as f32 - tick)
        } else if (destination_alight..destination_board).contains(&whole) {
            land(
                run,
                destination,
                tick - destination_alight as f32,
                destination_board as f32 - tick,
            )
        } else {
            let phase = self.transit.phase(run, self.inhabitant_tick());
            let (center, forward) = run.frame(phase, fraction);
            // The passenger stays behind the forward door while the vehicle is in motion.
            (
                [center[0] + forward[0] * 1.8, center[1] + forward[1] * 1.8],
                forward,
                BusCommuterActivity::Aboard,
                0.0,
            )
        };
        BusCommuter {
            id: crate::inhabitants::bus_commuter_identity(self.seed(), home.destination),
            home: home.destination,
            position,
            forward,
            activity,
            walked_metres,
        }
    }
}

fn land(
    run: Circuit<'_>,
    stop: &BusStop,
    since_alight: f32,
    until_board: f32,
) -> ([f32; 2], [f32; 2], BusCommuterActivity, f32) {
    let path = &stop.walk;
    let length = (path.len() - 1) as f32;
    let pose = run.line.pose(stop.lane_index);
    let seat = [
        pose.center[0] + pose.forward[0] * 1.8,
        pose.center[1] + pose.forward[1] * 1.8,
    ];
    let curb = at(stop.boarding);
    let transfer = (seat[0] - curb[0]).hypot(seat[1] - curb[1]);
    if since_alight < 1.0 || until_board <= 1.0 {
        return if since_alight < 1.0 {
            walk_frame(seat, curb, since_alight, 0.0)
        } else {
            walk_frame(curb, seat, 1.0 - until_board, transfer + 2.0 * length)
        };
    }
    if since_alight < length + 1.0 {
        let step = since_alight - 1.0;
        let i = path.len() - 1 - step.floor() as usize;
        return walk_frame(
            at(path[i]),
            at(path[i - 1]),
            step.fract(),
            transfer + step.floor(),
        );
    }
    if until_board <= length + 3.0 {
        let waiting_index = path.len() - 2;
        // Keep the curb contact open for boarding and alighting until the door approach.
        if (2.0..=4.0).contains(&until_board) {
            return (
                at(path[waiting_index]),
                stop.forward.map(|axis| axis as f32),
                BusCommuterActivity::Waiting,
                transfer + 2.0 * length - 1.0,
            );
        }
        let step = if until_board < 2.0 {
            length + 1.0 - until_board
        } else {
            length + 3.0 - until_board
        };
        let i = step.floor() as usize;
        return walk_frame(
            at(path[i]),
            at(path[i + 1]),
            step.fract(),
            transfer + length + step.floor(),
        );
    }
    (
        at(stop.destination),
        stop.forward.map(|axis| axis as f32),
        BusCommuterActivity::Visiting,
        transfer + length,
    )
}

fn at(point: Point) -> [f32; 2] {
    [point.x as f32, point.y as f32]
}

#[cfg(test)]
pub(super) fn assert_signed_walk(run: Circuit<'_>, stop: &BusStop) {
    let length = (stop.walk.len() - 1) as f32;
    for (index, &point) in stop.walk.iter().enumerate() {
        let index = index as f32;
        let on_return = if index == length {
            1.0
        } else {
            length + 3.0 - index
        };
        assert_eq!(land(run, stop, 2.0 + length, on_return).0, at(point));
        assert_eq!(
            land(run, stop, 1.0 + length - index, length * 5.0 + 20.0).0,
            at(point)
        );
    }
    for time in [2.0, 3.0, 4.0] {
        let frame = land(run, stop, 2.0 + length, time);
        assert_eq!(frame.0, at(stop.walk[stop.walk.len() - 2]));
        assert_eq!(frame.2, BusCommuterActivity::Waiting);
    }
}

fn walk_frame(
    from: [f32; 2],
    to: [f32; 2],
    fraction: f32,
    walked: f32,
) -> ([f32; 2], [f32; 2], BusCommuterActivity, f32) {
    let [dx, dy] = [to[0] - from[0], to[1] - from[1]];
    let length = dx.hypot(dy);
    (
        [from[0] + dx * fraction, from[1] + dy * fraction],
        [dx / length, dy / length],
        BusCommuterActivity::Walking,
        walked + length * fraction,
    )
}
