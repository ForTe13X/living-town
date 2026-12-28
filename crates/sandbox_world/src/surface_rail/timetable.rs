//! One timetable and one chainage sample for motion, boarding and saves.
use super::{Point, WorldSource};
use worldgen::regional::RailLineKind;

const DWELL_TICKS: u64 = 10;
const METRES_PER_TICK: u64 = 8;
/// Smooth departure acceleration and arrival deceleration ramp duration (world ticks, 9.1 s).
const RAMP_TICKS: f64 = 14.0;
const FALLBACK_SPAN_M: i32 = 48;

/// Normalized `[0.0, 1.0]` trapezoidal velocity progress over `travel_ticks` with fixed
/// departure acceleration and arrival deceleration ramps (`RAMP_TICKS`). Unlike global cubic
/// smoothstep (which produces near-zero acceleration on 100 km regional legs), this accelerates
/// smoothly to full cruise speed (`~12.3 m/s`) within seconds and stops with zero speed.
fn trapezoidal_progress(elapsed_travel: f64, travel_ticks: f64) -> f64 {
    let total = travel_ticks.max(1e-6);
    let x = elapsed_travel.clamp(0.0, total);
    let ramp = (total * 0.5).clamp(1e-6, RAMP_TICKS);
    let area = (total - ramp).max(1e-6);
    let frac = if x < ramp {
        (0.5 * x * x / ramp) / area
    } else if x <= total - ramp {
        (x - 0.5 * ramp) / area
    } else {
        let rem = (total - x).max(0.0);
        1.0 - (0.5 * rem * rem / ramp) / area
    };
    frac.clamp(0.0, 1.0)
}

/// A service has a fixed key even where several lines use one platform.
/// Shared-platform slots recur on both halves of the timetable. A slot
/// separates two trains by 48 ticks, beyond both switch leads at cruise.
const SLOT_TICKS: u64 = 48;

#[derive(Clone, Copy)]
pub(super) struct SurfaceTrip<'a> {
    pub(super) stops: [Point; 2],
    travel_ticks: u64,
    pub(super) service: Option<&'a worldgen::regional::PassengerService>,
    shift: u64,
}

/// A route planner pays the same running time and dwell as a passenger.
/// Staggering both directions needs an integral number of complete slots.
pub(crate) fn service_ticks(length_m: f64, count: usize) -> u64 {
    let travel = (length_m.ceil() as u64).div_ceil(METRES_PER_TICK);
    (travel + DWELL_TICKS).next_multiple_of(SLOT_TICKS * count.max(1) as u64)
}

impl<'a> SurfaceTrip<'a> {
    pub(super) fn resolve(world: &'a WorldSource, line: Point) -> Option<Self> {
        if let WorldSource::Region(w) = world {
            if !w.passenger_services().is_empty() {
                let service = w.passenger_service(line)?;
                let routes = w.passenger_services();
                let slot = routes.iter().position(|s| s.id == service.id)? as u64;
                let half = service_ticks(service.length_m, routes.len());
                return Some(Self {
                    stops: service.stops,
                    travel_ticks: half - DWELL_TICKS,
                    service: Some(service),
                    shift: slot * SLOT_TICKS,
                });
            }
            let segs = w.surface_rail_showcase_segments();
            let seg = segs
                .iter()
                .find(|s| s.kind == RailLineKind::Mainline && (s.from == line || s.to == line))
                .or_else(|| segs.iter().find(|s| s.from == line || s.to == line))?;
            return Some(Self::new([seg.from, seg.to]));
        }
        Some(Self::new([
            line,
            Point::new(line.x + FALLBACK_SPAN_M, line.y),
        ]))
    }

    pub(super) fn key(self, line: Point) -> Point {
        self.service.map_or(line, |s| s.id)
    }

    pub(super) fn new(stops: [Point; 2]) -> Self {
        let dx = u64::from(stops[0].x.abs_diff(stops[1].x));
        let dy = u64::from(stops[0].y.abs_diff(stops[1].y));
        let dist = dx
            .saturating_mul(dx)
            .saturating_add(dy.saturating_mul(dy))
            .isqrt()
            .max(1);
        Self {
            stops,
            travel_ticks: dist.div_ceil(METRES_PER_TICK).max(1),
            service: None,
            shift: 0,
        }
    }

    fn half_cycle(self) -> u64 {
        self.travel_ticks + DWELL_TICKS
    }

    fn phase(self, clock: u64) -> u64 {
        let cycle = 2 * self.half_cycle();
        (clock % cycle + cycle - self.shift + 1) % cycle
    }

    pub(super) fn stop_and_elapsed(self, clock: u64) -> (usize, u64) {
        let phase = self.phase(clock);
        let half = self.half_cycle();
        (usize::from(phase >= half), phase % half)
    }

    pub(super) fn berth(self, clock: u64) -> Option<usize> {
        let (stop, elapsed) = self.stop_and_elapsed(clock);
        (1..DWELL_TICKS - 1).contains(&elapsed).then_some(stop)
    }

    pub(super) fn arrival_ticks(self, clock: u64, stop: usize) -> u64 {
        let phase = self.phase(clock);
        let opens = stop as u64 * self.half_cycle() + 1;
        if (opens..opens + DWELL_TICKS - 2).contains(&phase) {
            return 0;
        }
        let cycle = 2 * self.half_cycle();
        (opens + cycle - phase) % cycle
    }

    pub(super) fn progress(self, clock: u64, fraction: f32) -> f64 {
        let (stop, elapsed) = self.stop_and_elapsed(clock);
        let t = if elapsed < DWELL_TICKS {
            0.
        } else {
            trapezoidal_progress(
                (elapsed - DWELL_TICKS) as f64 + f64::from(fraction),
                self.travel_ticks as f64,
            )
        };
        if stop == 0 { t } else { 1. - t }
    }

    pub(super) fn pose(self, clock: u64, fraction: f32) -> ([f64; 2], [f32; 2]) {
        let t = self.progress(clock, fraction);
        let sign = if self.stop_and_elapsed(clock).0 == 0 {
            1.
        } else {
            -1.
        };
        if let Some(path) = self.service {
            let pose = path.position(t * path.length_m);
            return (pose.point, pose.tangent.map(|v| (v * sign) as f32));
        }
        let [a, b] = self.stops;
        let dx = f64::from(b.x - a.x);
        let dz = f64::from(b.y - a.y);
        let len = dx.hypot(dz).max(1.);
        (
            [f64::from(a.x) + dx * t, f64::from(a.y) + dz * t],
            [(dx * sign / len) as f32, (dz * sign / len) as f32],
        )
    }

    #[cfg(test)]
    fn position(self, clock: u64, fraction: f32) -> [f32; 2] {
        self.pose(clock, fraction).0.map(|x| x as f32)
    }

    pub(super) fn anchor(self, clock: u64) -> Point {
        let [x, z] = self.pose(clock, 0.).0;
        if self.service.is_none() {
            // Preserve the rounding of stored straight-line rides.
            return Point::new((x as f32).round() as i32, (z as f32).round() as i32);
        }
        Point::new(x.round() as i32, z.round() as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trapezoidal_profile_cruises_realistically_on_long_regional_legs() {
        let a = Point::new(0, 0);
        let b = Point::new(0, 100_000);
        let trip = SurfaceTrip::new([a, b]);
        assert!(trip.travel_ticks >= 12_000);

        // Endpoints and midpoint remain exact and monotonic.
        assert!((trapezoidal_progress(0.0, trip.travel_ticks as f64) - 0.0).abs() < 1e-12);
        assert!(
            (trapezoidal_progress(trip.travel_ticks as f64 * 0.5, trip.travel_ticks as f64) - 0.5)
                .abs()
                < 1e-9
        );
        assert!(
            (trapezoidal_progress(trip.travel_ticks as f64, trip.travel_ticks as f64) - 1.0).abs()
                < 1e-12
        );

        // During dwell (`clock = 0..9`) train holds at origin station.
        let p_dwell = trip.position(0, 0.0);
        assert!((p_dwell[1] - 0.0).abs() < 1e-3);

        // After departing for 32 ticks (~21 s), train accelerates to cruise speed (~12.3 m/s)
        // and covers >= 180 m rather than crawling ~1.6 m under cubic smoothstep.
        let p_departed = trip.position(DWELL_TICKS + 31, 0.0);
        assert!(
            p_departed[1] >= 180.0,
            "expected >= 180 m travel after 32 departure ticks, got {:.2} m",
            p_departed[1]
        );
        // Short fallback trip also stays strictly monotonic.
        let short = SurfaceTrip::new([Point::new(0, 0), Point::new(48, 0)]);
        let mut prev = 0.0_f32;
        for step in 0..=short.travel_ticks {
            let x = short.position(DWELL_TICKS - 1 + step, 0.0)[0];
            assert!(x >= prev - 1e-4);
            prev = x;
        }
    }
}
