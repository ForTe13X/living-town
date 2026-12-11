//! A traveler using the fitted walks and the same served clock as the minibus.
use super::{Circuit, Sandbox, covers, region};
use serde::Serialize;
use smallvec::SmallVec;
use worldgen::{
    Point,
    regional::{
        AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION, AirportLinkGeometryPose, AirportLinkStop,
    },
};

const WALK_METRES_PER_TICK: f32 = 0.8;
const CLEARANCE_TICKS: f32 = 1.25;
const WAIT_TICKS: f32 = 2.0;
const TRANSFER_TICKS: f32 = 4.0;
const ALIGHT_TICK: u64 = 2;
const BOARD_TICK: u64 = 8;
const VISIT_ALLOWANCE_TICKS: u64 = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AirportLinkTravelerActivity {
    Walking,
    Waiting,
    Boarding,
    Aboard,
    Alighting,
    Visiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct AirportLinkTraveler {
    pub id: u64,
    /// The current landing, or the destination stop while aboard.
    pub stop: usize,
    pub position: [f32; 2],
    pub forward: [f32; 2],
    pub activity: AirportLinkTravelerActivity,
    pub walked_metres: f32,
    /// Elevation blend from the ground to the vehicle deck during the door transfer.
    pub vehicle_fraction: f32,
}

impl Sandbox {
    pub fn airport_link_traveler(&self, line: Point) -> Option<AirportLinkTraveler> {
        let run = Circuit::new(region(self.worldgen())?.airport_link(line)?);
        let journey = self.airport_link_traveler_journey(run)?;
        let served = self.airport_link.served_ticks(line, self.inhabitant_tick());
        let phase = run.phase(served);
        let yielded = self.airport_link_ground_pedestrian() && run.yields_to(phase, self.player);
        let fraction = if yielded { 0.0 } else { self.tick_fraction() };
        let moment = journey.moment(served);
        let stop = moment.stop();
        let frame = match moment {
            Moment::Aboard { .. } => {
                let pose = run.geometry(phase, fraction);
                RunFrame {
                    position: cabin(pose),
                    forward: pose.forward,
                    activity: AirportLinkTravelerActivity::Aboard,
                    walked_metres: 0.0,
                    vehicle_fraction: 1.0,
                }
            }
            Moment::Landside {
                since_alight,
                until_board,
                ..
            } => land(
                run,
                &run.line.stops[stop],
                since_alight as f32 + fraction,
                until_board as f32 - fraction,
            ),
        };
        Some(AirportLinkTraveler {
            id: crate::inhabitants::bus_commuter_identity(
                self.seed() ^ 0xf401_d00c_5aff_891e,
                line,
            ),
            stop,
            position: frame.position,
            forward: frame.forward,
            activity: frame.activity,
            walked_metres: frame.walked_metres,
            vehicle_fraction: frame.vehicle_fraction,
        })
    }

    pub(super) fn airport_link_traveler_aboard(&self, run: Circuit<'_>, served: u64) -> bool {
        self.airport_link_traveler_journey(run)
            .is_some_and(|journey| matches!(journey.moment(served), Moment::Aboard { .. }))
    }

    fn airport_link_traveler_journey(&self, run: Circuit<'_>) -> Option<Journey> {
        if self.generation_version() < AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION {
            return None;
        }
        Journey::fit(run)
    }
}

struct Journey {
    initial: u64,
    gateway_board: u64,
    terminal_alight: u64,
    terminal_board: u64,
    period: u64,
}

enum Moment {
    Landside {
        stop: usize,
        since_alight: u64,
        until_board: u64,
    },
    Aboard {
        stop: usize,
    },
}

impl Moment {
    fn stop(&self) -> usize {
        match *self {
            Self::Landside { stop, .. } | Self::Aboard { stop } => stop,
        }
    }
}

impl Journey {
    fn fit(run: Circuit<'_>) -> Option<Self> {
        let stay = |stop: &AirportLinkStop| {
            // Use the signed walk as an upper bound. Loop erasure can make the
            // actual pedestrian walk shorter without changing the circuit used.
            let leg = ((stop.walk.len() - 1) as u64 * 5).div_ceil(4);
            (2 * leg + VISIT_ALLOWANCE_TICKS).div_ceil(run.cycle) * run.cycle
        };
        let [gateway, terminal] = &run.line.stops;
        for stop in [gateway, terminal] {
            let curb = stop
                .walk
                .iter()
                .rposition(|&point| point == stop.boarding)?;
            let queue = *stop.walk.get(curb + 1)?;
            if stop.walk.first() != Some(&stop.boarding)
                || covers(run.line.pose(stop.lane_index, 0.0), queue)
            {
                return None;
            }
        }
        let gateway_stay = stay(gateway);
        let terminal_stay = stay(terminal);
        Some(Self {
            initial: gateway_stay + 1,
            gateway_board: gateway_stay + BOARD_TICK,
            terminal_alight: gateway_stay + run.airport_arrival + ALIGHT_TICK,
            terminal_board: gateway_stay + terminal_stay + run.airport_arrival + BOARD_TICK,
            period: gateway_stay + terminal_stay + run.cycle,
        })
    }

    fn moment(&self, served: u64) -> Moment {
        let ticks = (served % self.period + self.initial) % self.period;
        if (ALIGHT_TICK..self.gateway_board).contains(&ticks) {
            Moment::Landside {
                stop: 0,
                since_alight: ticks - ALIGHT_TICK,
                until_board: self.gateway_board - ticks,
            }
        } else if (self.terminal_alight..self.terminal_board).contains(&ticks) {
            Moment::Landside {
                stop: 1,
                since_alight: ticks - self.terminal_alight,
                until_board: self.terminal_board - ticks,
            }
        } else {
            Moment::Aboard {
                stop: usize::from((self.gateway_board..self.terminal_alight).contains(&ticks)),
            }
        }
    }
}

struct RunFrame {
    position: [f32; 2],
    forward: [f32; 2],
    activity: AirportLinkTravelerActivity,
    walked_metres: f32,
    vehicle_fraction: f32,
}

fn land(run: Circuit<'_>, stop: &AirportLinkStop, since_alight: f32, until_board: f32) -> RunFrame {
    let berth = run.line.pose(stop.lane_index, 0.0);
    let door_walk = [
        at(stop.boarding),
        vehicle_point(berth, 1.04, 1.40),
        vehicle_point(berth, -0.08, 1.40),
        vehicle_point(berth, -0.08, -1.13),
        cabin(berth),
    ];
    if since_alight < TRANSFER_TICKS {
        return cross_door(door_walk, 1.0 - since_alight / TRANSFER_TICKS, false);
    }
    if until_board <= TRANSFER_TICKS {
        return cross_door(door_walk, 1.0 - until_board / TRANSFER_TICKS, true);
    }

    let path = erase_loops_inline(&stop.walk);
    let length = (path.len() - 1) as f32;
    let stride = (since_alight - TRANSFER_TICKS) * WALK_METRES_PER_TICK;
    if stride < length {
        return walk(&path, stride, true, stride);
    }

    let until_clearance = until_board - TRANSFER_TICKS - CLEARANCE_TICKS;
    if until_clearance <= 0.0 {
        let clearance = -until_clearance / CLEARANCE_TICKS;
        return walk(
            &path,
            1.0 - clearance,
            false,
            2.0 * length - 1.0 + clearance,
        );
    }
    if until_clearance <= WAIT_TICKS {
        return stopped(
            stop,
            path[1],
            AirportLinkTravelerActivity::Waiting,
            2.0 * length - 1.0,
        );
    }
    let return_distance = 1.0 + (until_clearance - WAIT_TICKS) * WALK_METRES_PER_TICK;
    if return_distance < length {
        return walk(
            &path,
            return_distance,
            false,
            2.0 * length - return_distance,
        );
    }
    stopped(
        stop,
        stop.destination,
        AirportLinkTravelerActivity::Visiting,
        length,
    )
}

fn cabin(pose: AirportLinkGeometryPose) -> [f32; 2] {
    vehicle_point(pose, -0.63, -1.13)
}

fn vehicle_point(pose: AirportLinkGeometryPose, across: f32, along: f32) -> [f32; 2] {
    let [x, y] = pose.forward;
    [
        pose.position[0] + x * along - y * across,
        pose.position[1] + y * along + x * across,
    ]
}

/// Zero-allocation loop erasure for ordinary stop walks (`<= 64` points on stack).
fn erase_loops_inline(walk: &[Point]) -> SmallVec<[Point; 64]> {
    let mut path = SmallVec::<[Point; 64]>::with_capacity(walk.len().min(64));
    if walk.len() <= 64 {
        for &point in walk {
            if let Some(prev) = path.iter().position(|&p| p == point) {
                path.truncate(prev + 1);
            } else {
                path.push(point);
            }
        }
        return path;
    }
    let mut indices =
        rustc_hash::FxHashMap::with_capacity_and_hasher(walk.len(), Default::default());
    for &point in walk {
        if let Some(&previous) = indices.get(&point) {
            for removed in path.drain(previous + 1..) {
                indices.remove(&removed);
            }
        } else {
            indices.insert(point, path.len());
            path.push(point);
        }
    }
    path
}

#[cfg(test)]
fn erase_loops(walk: &[Point]) -> Vec<Point> {
    let mut path = Vec::with_capacity(walk.len());
    let mut indices = std::collections::BTreeMap::new();
    for &point in walk {
        if let Some(&previous) = indices.get(&point) {
            for removed in path.drain(previous + 1..) {
                indices.remove(&removed);
            }
        } else {
            indices.insert(point, path.len());
            path.push(point);
        }
    }
    path
}

fn at(point: Point) -> [f32; 2] {
    [point.x as f32, point.y as f32]
}

fn cross_door(route: [[f32; 2]; 5], progress: f32, entering: bool) -> RunFrame {
    let lengths: [f32; 4] = std::array::from_fn(|leg| {
        let [x, y] = route[leg];
        let [next_x, next_y] = route[leg + 1];
        (next_x - x).hypot(next_y - y)
    });
    let total: f32 = lengths.iter().sum();
    let from_curb = total * progress;
    let mut remaining = from_curb;
    let mut leg = 0;
    while leg < lengths.len() - 1 && remaining > lengths[leg] {
        remaining -= lengths[leg];
        leg += 1;
    }
    let fraction = if lengths[leg] > 0.0 {
        (remaining / lengths[leg]).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let motion = if entering {
        AirportLinkTravelerActivity::Boarding
    } else {
        AirportLinkTravelerActivity::Alighting
    };
    let gait = if entering {
        from_curb
    } else {
        total - from_curb
    };
    let mut frame = moving(route[leg], route[leg + 1], fraction, entering, gait, motion);
    // Reach the sill as the traveler passes through the outside edge of the door.
    frame.vehicle_fraction = if leg == 0 { fraction } else { 1.0 };
    frame
}

fn walk(path: &[Point], position: f32, away: bool, walked: f32) -> RunFrame {
    let leg = (position as usize).min(path.len() - 2);
    moving(
        at(path[leg]),
        at(path[leg + 1]),
        position - leg as f32,
        away,
        walked,
        AirportLinkTravelerActivity::Walking,
    )
}

fn moving(
    [x, y]: [f32; 2],
    [next_x, next_y]: [f32; 2],
    fraction: f32,
    forward: bool,
    walked_metres: f32,
    activity: AirportLinkTravelerActivity,
) -> RunFrame {
    let dx = next_x - x;
    let dy = next_y - y;
    let direction = if forward { 1.0 } else { -1.0 };
    let distance = dx.hypot(dy);
    let forward = if distance > 0.0 {
        [direction * dx / distance, direction * dy / distance]
    } else {
        [0.0, -1.0]
    };
    RunFrame {
        position: [x + dx * fraction, y + dy * fraction],
        forward,
        activity,
        walked_metres,
        vehicle_fraction: 0.0,
    }
}

fn stopped(
    stop: &AirportLinkStop,
    point: Point,
    activity: AirportLinkTravelerActivity,
    walked_metres: f32,
) -> RunFrame {
    RunFrame {
        position: at(point),
        forward: stop.forward.map(|axis| axis as f32),
        activity,
        walked_metres,
        vehicle_fraction: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_erasure_keeps_the_cardinal_walk_between_its_signed_contacts() {
        let p = |x, y| Point::new(x, y);
        let walk = [
            p(3, 4),
            p(3, 5),
            p(3, 6),
            p(2, 6),
            p(3, 6),
            p(3, 5),
            p(4, 5),
            p(5, 5),
        ];
        assert_eq!(erase_loops(&walk), [p(3, 4), p(3, 5), p(4, 5), p(5, 5)]);
    }
}
