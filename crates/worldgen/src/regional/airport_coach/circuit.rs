//! Assemble the surveyed road legs with the coach's two retained turnouts.
use rustc_hash::{FxHashMap, FxHashSet};

use crate::Point;

use super::{
    super::{
        AirportLinkGeometryPose, AirportLinkLine, BusLoop, BusPose,
        bus::{BODY_HALF_LENGTH, BODY_HALF_WIDTH},
    },
    CoachBay, CoachRoadFit,
    road::{HALF_LENGTH, HALF_WIDTH},
};

const HEADING_SCALE: f64 = 1_000_000.;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportCoachStop {
    pub boarding: Point,
    pub distance_mm: u32,
    pub forward: [i32; 2],
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct AirportCoachCircuit {
    pub airport: Point,
    pub bus: Point,
    /// Gateway followed by the town transfer bay.
    pub stops: [AirportCoachStop; 2],
    /// Distance at which a departing coach clears and a returning coach enters the shared approach.
    pub gateway_shared_mm: [u32; 2],
    /// The corresponding departure and arrival indices in the local shuttle's route.
    pub airport_link_gateway_shared: [usize; 2],
    /// The first and last distances that require the town bus to wait at a cleared stop.
    pub town_traffic_mm: [u32; 2],
    pub town_refuge_stops: [bool; 2],
    samples: Vec<Sample>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Sample {
    center: [i32; 2],
    heading: [i32; 2],
    distance_mm: u32,
}

impl AirportCoachCircuit {
    pub fn length_mm(&self) -> u32 {
        self.samples.last().map_or(0, |sample| sample.distance_mm)
    }

    pub fn pose(&self, distance_mm: f64) -> AirportLinkGeometryPose {
        let total_mm = self.length_mm();
        if self.samples.len() < 2 || total_mm == 0 {
            let position = self.samples.first().map_or([0.0, 0.0], |sample| {
                [
                    sample.center[0] as f32 / 1000.,
                    sample.center[1] as f32 / 1000.,
                ]
            });
            return AirportLinkGeometryPose {
                position,
                forward: [1.0, 0.0],
            };
        }
        let total = f64::from(total_mm);
        let distance = if distance_mm.is_finite() {
            let wrapped = distance_mm.rem_euclid(total);
            if wrapped >= total { 0.0 } else { wrapped }
        } else {
            0.
        };
        let next = self
            .samples
            .partition_point(|sample| f64::from(sample.distance_mm) <= distance)
            .clamp(1, self.samples.len() - 1);
        let [a, b] = [self.samples[next - 1], self.samples[next]];
        let span = f64::from(b.distance_mm.saturating_sub(a.distance_mm));
        let fraction = if span > 0.0 {
            ((distance - f64::from(a.distance_mm)) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let blend = |a: i32, b: i32| f64::from(a) + f64::from(b - a) * fraction;
        let [x, y] = [0, 1].map(|axis| blend(a.heading[axis], b.heading[axis]));
        let length = x.hypot(y);
        let forward = if length > 0.0 {
            [(x / length) as f32, (y / length) as f32]
        } else {
            [1.0, 0.0]
        };
        AirportLinkGeometryPose {
            position: [0, 1].map(|axis| (blend(a.center[axis], b.center[axis]) / 1000.) as f32),
            forward,
        }
    }
}

pub(super) fn assemble(
    local: &AirportLinkLine,
    bus: &BusLoop,
    bay: &CoachBay,
    outward: &CoachRoadFit,
    returning: &CoachRoadFit,
) -> Option<AirportCoachCircuit> {
    let handoffs = local.gateway_handoffs();
    let departure = handoffs
        .departure
        .iter()
        .find(|contact| outward.positions_mm.first() == Some(&contact.position_mm))?;
    let arrival = handoffs
        .arrival
        .iter()
        .find(|contact| returning.positions_mm.last() == Some(&contact.position_mm))?;
    let mut samples = Vec::with_capacity(outward.positions_mm.len() + returning.positions_mm.len());
    let gateway = &local.stops[0];
    append_local(
        &mut samples,
        local,
        gateway.lane_index,
        departure.lane_index,
    )?;
    let left_gateway = samples.last()?.distance_mm;
    append_road(&mut samples, outward)?;
    if samples.last()?.center != *bay.lane_mm.first()? {
        return None;
    }
    let direction = bay.forward.map(|axis| axis * HEADING_SCALE as i32);
    let mut berth = None;
    for (index, &center) in bay.lane_mm.iter().enumerate() {
        let heading = if index == 0 || index == bay.lane_mm.len() - 1 {
            direction
        } else {
            let [a, b] = [bay.lane_mm[index - 1], bay.lane_mm[index + 1]];
            heading([0, 1].map(|axis| f64::from(b[axis] - a[axis])))
        };
        append(&mut samples, center, heading, 300)?;
        if index == bay.berth_index {
            berth = samples.last().map(|sample| sample.distance_mm);
        }
    }
    append_road(&mut samples, returning)?;
    let reached_gateway = samples.last()?.distance_mm;
    append_local(&mut samples, local, arrival.lane_index, gateway.lane_index)?;
    if samples.first()?.center != samples.last()?.center
        || !same_heading(samples.first()?.heading, samples.last()?.heading)
    {
        return None;
    }
    let berth = berth?;
    let (gateway_shared_mm, airport_link_gateway_shared) = shared_approach(
        local,
        &samples,
        berth,
        [left_gateway, reached_gateway],
        [departure.lane_index, arrival.lane_index],
    )?;
    let (town_traffic_mm, town_refuge_stops) = town_traffic(bus, &samples, berth)?;
    Some(AirportCoachCircuit {
        airport: local.airport,
        bus: bay.bus,
        stops: [
            AirportCoachStop {
                boarding: gateway.boarding,
                distance_mm: 0,
                forward: gateway.forward,
            },
            AirportCoachStop {
                boarding: bay.boarding,
                distance_mm: berth,
                forward: bay.forward,
            },
        ],
        gateway_shared_mm,
        airport_link_gateway_shared,
        town_traffic_mm,
        town_refuge_stops,
        samples,
    })
}

fn town_traffic(bus: &BusLoop, samples: &[Sample], berth: u32) -> Option<([u32; 2], [bool; 2])> {
    // The coach's certified envelope fits within four metres of its centre. The
    // extra metre absorbs tile rounding and the spacing between surveyed poses.
    let mut swept = FxHashSet::default();
    for point in (0..bus.lane.len()).flat_map(|index| bus.road_footprint(index)) {
        for x in point.x - 5..=point.x + 5 {
            for y in point.y - 5..=point.y + 5 {
                swept.insert([x, y]);
            }
        }
    }
    let mut crossings = samples.iter().filter(|sample| {
        let tile = sample
            .center
            .map(|value| (f64::from(value) / 1000.).round() as i32);
        swept.contains(&tile)
    });
    let Some(first) = crossings.next() else {
        return Some(([0, 0], [false; 2]));
    };
    let last = crossings.next_back().unwrap_or(first);
    // At world start the coach is already at the town curb. Prove that the
    // bus can reach its refuge from any point on the loop while it waits there.
    let berth_pose = samples[samples
        .binary_search_by_key(&berth, |sample| sample.distance_mm)
        .ok()?];
    if (0..bus.lane.len()).any(|index| {
        (0..8)
            .any(|step| coach_intersects_bus(berth_pose, bus.sample_pose(index, step as f32 / 8.)))
    }) {
        return None;
    }
    let refuge = [0, 1].map(|index| {
        let pose = bus.pose(bus.stops[index].lane_index);
        !samples
            .iter()
            .any(|sample| coach_intersects_bus(*sample, pose))
    });
    if !refuge.contains(&true) {
        return None;
    }
    Some((
        [
            first.distance_mm.min(berth).saturating_sub(1_000),
            last.distance_mm.max(berth).saturating_add(1_000),
        ],
        refuge,
    ))
}

fn coach_intersects_bus(sample: Sample, bus: BusPose) -> bool {
    let delta =
        [0, 1].map(|axis| f64::from(sample.center[axis]) / 1000. - f64::from(bus.center[axis]));
    if delta[0].abs().max(delta[1].abs()) > 9. {
        return false;
    }
    let coach = sample.heading.map(|axis| f64::from(axis) / HEADING_SCALE);
    let bus = bus.forward.map(f64::from);
    let perpendicular = |[x, y]: [f64; 2]| [-y, x];
    let dot = |[x, y]: [f64; 2], [u, v]: [f64; 2]| x * u + y * v;
    let coach_right = perpendicular(coach);
    let bus_right = perpendicular(bus);
    // Separating axes for the two body rectangles, with spare room for sample
    // spacing, bus mirrors and normal boarding movements at the refuge.
    [coach, coach_right, bus, bus_right]
        .into_iter()
        .all(|axis| {
            dot(delta, axis).abs()
                <= HALF_LENGTH * dot(coach, axis).abs()
                    + HALF_WIDTH * dot(coach_right, axis).abs()
                    + f64::from(BODY_HALF_LENGTH) * dot(bus, axis).abs()
                    + f64::from(BODY_HALF_WIDTH) * dot(bus_right, axis).abs()
                    + 0.5
        })
}

fn shared_approach(
    local: &AirportLinkLine,
    samples: &[Sample],
    town: u32,
    mut coach_limits: [u32; 2],
    local_indices: [usize; 2],
) -> Option<([u32; 2], [usize; 2])> {
    let len = local.lane.len();
    let gateway = local.stops[0].lane_index;
    let relative = |index| (len + index - gateway) % len;
    let terminal = relative(local.stops[1].lane_index);
    let mut local_limits = local_indices.map(relative);
    let mut coverage: FxHashMap<Point, [Option<usize>; 2]> = FxHashMap::default();
    // Use a conservative halo for the two vehicle envelopes and metre-grid quantization.
    for (index, &center) in local.lane.iter().enumerate() {
        let index = relative(index);
        let branch = usize::from(index >= terminal);
        for y in center.y - 7..=center.y + 7 {
            for x in center.x - 7..=center.x + 7 {
                let at = coverage.entry(Point::new(x, y)).or_default();
                at[branch] = Some(at[branch].map_or(index, |earlier| {
                    if branch == 0 {
                        earlier.max(index)
                    } else {
                        earlier.min(index)
                    }
                }));
            }
        }
    }
    for sample in samples {
        let [x, y] = sample
            .center
            .map(|value| (f64::from(value) / 1000.).round() as i32);
        let Some(&[outward, inward]) = coverage.get(&Point::new(x, y)) else {
            continue;
        };
        if sample.distance_mm < town {
            coach_limits[0] = coach_limits[0].max(sample.distance_mm);
        } else {
            coach_limits[1] = coach_limits[1].min(sample.distance_mm);
        }
        if let Some(index) = outward {
            local_limits[0] = local_limits[0].max(index);
        }
        if let Some(index) = inward {
            local_limits[1] = local_limits[1].min(index);
        }
    }
    // Leave room for both reservation margins and at least one free local-shuttle position.
    if local_limits[0] + 30 >= local_limits[1]
        || coach_limits[0].saturating_add(20_000) >= coach_limits[1]
    {
        return None;
    }
    Some((
        coach_limits,
        local_limits.map(|index| (index + gateway) % len),
    ))
}

fn append_local(
    samples: &mut Vec<Sample>,
    local: &AirportLinkLine,
    start: usize,
    end: usize,
) -> Option<()> {
    let len = local.lane.len();
    let count = (len + end - start) % len;
    for offset in 0..=count {
        let index = (start + offset) % len;
        let center = local.lane_position_mm(index);
        let tangent = local.pose(index, 0.).forward;
        append(samples, center, heading(tangent.map(f64::from)), 1300)?;
    }
    Some(())
}

fn append_road(samples: &mut Vec<Sample>, road: &CoachRoadFit) -> Option<()> {
    if samples.last()?.center != *road.positions_mm.first()? {
        return None;
    }
    for (&center, &heading) in road.positions_mm.iter().zip(&road.headings) {
        append(samples, center, heading, 260)?;
    }
    Some(())
}

fn append(
    samples: &mut Vec<Sample>,
    center: [i32; 2],
    heading: [i32; 2],
    maximum_gap: u32,
) -> Option<()> {
    let distance_mm = if let Some(previous) = samples.last() {
        let [x, y] = [0, 1].map(|axis| f64::from(center[axis] - previous.center[axis]));
        let gap = x.hypot(y).round() as u32;
        if gap == 0 {
            return same_heading(previous.heading, heading).then_some(());
        }
        if gap > maximum_gap {
            return None;
        }
        previous.distance_mm.checked_add(gap)?
    } else {
        0
    };
    samples.push(Sample {
        center,
        heading,
        distance_mm,
    });
    Some(())
}

fn heading([x, y]: [f64; 2]) -> [i32; 2] {
    let length = x.hypot(y);
    [
        (x * HEADING_SCALE / length).round() as i32,
        (y * HEADING_SCALE / length).round() as i32,
    ]
}

fn same_heading(a: [i32; 2], b: [i32; 2]) -> bool {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| f64::from(a) * f64::from(b))
        .sum::<f64>()
        >= 0.999_99 * HEADING_SCALE * HEADING_SCALE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_circuit(samples: Vec<Sample>) -> AirportCoachCircuit {
        let stop = AirportCoachStop {
            boarding: Point::new(0, 0),
            distance_mm: 0,
            forward: [1, 0],
        };
        AirportCoachCircuit {
            airport: Point::new(0, 0),
            bus: Point::new(10, 0),
            stops: [stop, stop],
            gateway_shared_mm: [0, 0],
            airport_link_gateway_shared: [0, 0],
            town_traffic_mm: [0, 0],
            town_refuge_stops: [false, false],
            samples,
        }
    }

    #[test]
    fn coach_pose_handles_tiny_negative_non_finite_and_empty_circuits() {
        let circuit = sample_circuit(vec![
            Sample {
                center: [0, 0],
                heading: [1_000_000, 0],
                distance_mm: 0,
            },
            Sample {
                center: [10_000, 0],
                heading: [1_000_000, 0],
                distance_mm: 10_000,
            },
        ]);
        assert_eq!(circuit.length_mm(), 10_000);
        for d in [
            -1.0e-18_f64,
            0.0,
            5_000.0,
            10_000.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let pose = circuit.pose(d);
            assert!(pose.position[0].is_finite() && pose.position[1].is_finite());
            assert!(pose.forward[0].is_finite() && pose.forward[1].is_finite());
        }

        let empty = sample_circuit(Vec::new());
        assert_eq!(empty.length_mm(), 0);
        let pose = empty.pose(42.0);
        assert_eq!(pose.position, [0.0, 0.0]);
        assert_eq!(pose.forward, [1.0, 0.0]);
    }
}
