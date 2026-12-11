use worldgen::regional::AirportCoachCircuit;

/// A scheduled tick is 650 ms. These speeds are about 61 and 17 km/h.
pub(super) const CRUISE_MM_PER_TICK: u64 = 11_000;
const APPROACH_MM_PER_TICK: u64 = 3_000;
const GATEWAY_APPROACH_MM: u64 = 72_000;
const TOWN_APPROACH_MM: u64 = 85_000;
pub(super) const DWELL_TICKS: u64 = 12;
const BODY_MARGIN_MM: u64 = 4_000;

#[derive(Clone, Copy)]
struct Leg {
    from_berth: u64,
    cruise: u64,
    to_berth: u64,
}

impl Leg {
    fn new(length: u64, from_berth: u64, to_berth: u64) -> Self {
        let from_berth = length.min(from_berth);
        let to_berth = (length - from_berth).min(to_berth);
        Self {
            from_berth,
            cruise: length - from_berth - to_berth,
            to_berth,
        }
    }

    fn spans(self) -> [(u64, u64); 3] {
        [
            (self.from_berth, APPROACH_MM_PER_TICK),
            (self.cruise, CRUISE_MM_PER_TICK),
            (self.to_berth, APPROACH_MM_PER_TICK),
        ]
    }

    fn ticks(self) -> u64 {
        self.spans()
            .iter()
            .map(|&(length, speed)| length.div_ceil(speed))
            .sum()
    }

    fn offset(self, mut ticks: u64) -> u64 {
        let mut distance = 0;
        for (length, speed) in self.spans() {
            let used = ticks.min(length.div_ceil(speed));
            distance += (used * speed).min(length);
            ticks -= used;
        }
        distance
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Schedule {
    outbound: Leg,
    inbound: Leg,
    town_arrival: u64,
    cycle: u64,
    start: u64,
    length: u64,
    gateway_exit: u64,
    gateway_entry: u64,
    town_traffic: Option<[u64; 2]>,
}

impl Schedule {
    pub(super) fn for_line(line: &AirportCoachCircuit) -> Option<Self> {
        Self::new(
            u64::from(line.length_mm()),
            line.stops
                .each_ref()
                .map(|stop| u64::from(stop.distance_mm)),
            line.gateway_shared_mm.map(u64::from),
            line.town_traffic_mm.map(u64::from),
        )
    }

    fn new(
        length: u64,
        stops: [u64; 2],
        gateway_shared: [u64; 2],
        town_traffic: [u64; 2],
    ) -> Option<Self> {
        let [start, town] = stops;
        let [gateway_exit, gateway_entry] = gateway_shared;
        if start >= length || town >= length || start == town {
            return None;
        }
        let ring_offset = |distance| (distance + length - start) % length;
        let outbound_mm = ring_offset(town);
        if gateway_exit >= length || gateway_entry >= length {
            return None;
        }
        let gateway_exit = ring_offset(gateway_exit).saturating_add(BODY_MARGIN_MM);
        let gateway_entry = ring_offset(gateway_entry).saturating_sub(BODY_MARGIN_MM);
        if !(gateway_exit < outbound_mm && outbound_mm < gateway_entry) {
            return None;
        }
        let town_traffic = if town_traffic == [0, 0] {
            None
        } else {
            let [entry, exit] = town_traffic;
            if entry >= length || exit >= length {
                return None;
            }
            let entry = ring_offset(entry).saturating_sub(BODY_MARGIN_MM);
            let exit = ring_offset(exit).saturating_add(BODY_MARGIN_MM);
            if !(gateway_exit < entry && entry <= exit && exit < gateway_entry) {
                return None;
            }
            Some([entry, exit])
        };
        let outbound = Leg::new(outbound_mm, GATEWAY_APPROACH_MM, TOWN_APPROACH_MM);
        let inbound = Leg::new(length - outbound_mm, TOWN_APPROACH_MM, GATEWAY_APPROACH_MM);
        let town_arrival = DWELL_TICKS + outbound.ticks();
        Some(Self {
            outbound,
            inbound,
            town_arrival,
            cycle: town_arrival + DWELL_TICKS + inbound.ticks(),
            start,
            length,
            gateway_exit,
            gateway_entry,
            town_traffic,
        })
    }

    pub(crate) fn phase(self, served: u64) -> u64 {
        // The existing airport shuttle starts at the gateway. The two-stop
        // coach starts fully open at the town, away from their shared approach.
        (served % self.cycle + self.town_arrival + 1) % self.cycle
    }

    pub(super) fn door(self, phase: u64) -> Option<(usize, u64)> {
        if phase < DWELL_TICKS {
            Some((0, phase))
        } else if (self.town_arrival..self.town_arrival + DWELL_TICKS).contains(&phase) {
            Some((1, phase - self.town_arrival))
        } else {
            None
        }
    }

    pub(super) fn berth(self, phase: u64) -> Option<usize> {
        self.door(phase)
            .filter(|&(_, ticks)| (1..DWELL_TICKS - 1).contains(&ticks))
            .map(|(stop, _)| stop)
    }

    pub(super) fn next_stop(self, phase: u64) -> usize {
        self.door(phase)
            .map_or_else(|| usize::from(phase < self.town_arrival), |(stop, _)| stop)
    }

    pub(super) fn arrival_ticks(self, phase: u64, stop: usize) -> u64 {
        if self.berth(phase) == Some(stop) {
            return 0;
        }
        let opens = 1 + self.town_arrival * stop as u64;
        (opens + self.cycle - phase) % self.cycle
    }

    pub(crate) fn offset(self, phase: u64) -> u64 {
        self.outbound.offset(phase.saturating_sub(DWELL_TICKS))
            + self
                .inbound
                .offset(phase.saturating_sub(self.town_arrival + DWELL_TICKS))
    }

    pub(crate) fn distance(self, offset: f64) -> f64 {
        (self.start as f64 + offset) % self.length as f64
    }

    pub(crate) fn gateway_reserved(self, phase: u64) -> bool {
        let offset = self.offset(phase);
        offset <= self.gateway_exit || offset >= self.gateway_entry
    }

    pub(crate) fn requests_town_clearance(self, phase: u64) -> bool {
        self.town_traffic.is_some_and(|[entry, exit]| {
            self.offset(phase) <= exit && self.offset(phase + 1) >= entry
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coach_starts_at_town_and_uses_distinct_stops_and_gateway_spans() {
        let schedule = Schedule::new(2_000_000, [0, 900_001], [70_000, 1_910_000], [0, 0]).unwrap();
        let town = schedule.phase(0);
        assert_eq!(schedule.berth(town), Some(1));
        assert_eq!(schedule.offset(town), 900_001);
        assert!(!schedule.gateway_reserved(town));

        let ticks = schedule.arrival_ticks(town, 0);
        let before = schedule.phase(ticks - 1);
        assert_eq!(schedule.door(before), Some((0, 0)));
        assert_eq!(schedule.berth(before), None);
        assert_eq!(schedule.berth(schedule.phase(ticks)), Some(0));
        assert!(schedule.gateway_reserved(before));
        assert_eq!(schedule.offset(schedule.phase(ticks)), 0);
        assert_eq!(schedule.offset(schedule.cycle), schedule.length);

        let arrival_gate = (0..schedule.cycle)
            .filter(|&phase| schedule.offset(phase) > 900_001)
            .find(|&phase| schedule.gateway_reserved(phase))
            .unwrap();
        assert!(!schedule.gateway_reserved(arrival_gate - 1));
        for phase in 0..schedule.cycle {
            let advance = schedule.offset(phase + 1) - schedule.offset(phase);
            assert!(advance <= CRUISE_MM_PER_TICK);
            assert_eq!(
                schedule.distance(schedule.offset(phase) as f64),
                schedule.offset(phase) as f64
            );
        }
        assert_eq!(schedule.distance(schedule.length as f64), 0.0);
    }

    #[test]
    fn rejects_open_or_overlapping_gateway_geometry() {
        assert!(Schedule::new(0, [0, 0], [0, 0], [0, 0]).is_none());
        assert!(Schedule::new(100_000, [0, 50_000], [60_000, 90_000], [0, 0]).is_none());
        assert!(Schedule::new(100_000, [0, 50_000], [5_000, 52_000], [0, 0]).is_none());
        assert!(Schedule::new(100_000, [0, 100_000], [5_000, 95_000], [0, 0]).is_none());
        assert!(Schedule::new(100_000, [0, 50_000], [5_000, 95_000], [4_000, 68_000]).is_none());
    }

    #[test]
    fn town_reservation_covers_the_first_entry_and_last_departure_ticks() {
        let schedule = Schedule::new(
            2_000_000,
            [0, 900_001],
            [70_000, 1_910_000],
            [820_000, 980_000],
        )
        .unwrap();
        assert!(schedule.requests_town_clearance(schedule.phase(0)));
        let entry = (0..schedule.cycle)
            .find(|&phase| schedule.requests_town_clearance(phase))
            .unwrap();
        assert!(schedule.offset(entry) < 816_000);
        assert!(schedule.offset(entry + 1) >= 816_000);
        let exit = (entry..schedule.cycle)
            .find(|&phase| !schedule.requests_town_clearance(phase))
            .unwrap();
        assert!(schedule.offset(exit - 1) <= 984_000);
        assert!(schedule.offset(exit) > 984_000);
    }

    #[test]
    fn stops_and_holds_use_integer_mm_even_at_partial_segments() {
        let travel = Leg::new(99_447, 15_121, 18_217);
        assert_eq!(travel.offset(6), 15_121);
        assert_eq!(travel.offset(7), 15_121 + CRUISE_MM_PER_TICK);
        assert_eq!(travel.offset(travel.ticks() - 1), 99_230);
        assert_eq!(travel.offset(travel.ticks()), 99_447);
        assert_eq!(travel.offset(travel.ticks() + 5), 99_447);
    }
}
