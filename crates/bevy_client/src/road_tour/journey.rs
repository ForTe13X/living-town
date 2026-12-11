use super::super::journey_metrics::AllocationReport;
use super::{ARTERIAL_AND_BRIDGE_SPEED, COUNTRY_SPEED, Sandbox, TOWN_SPEED};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use worldgen::{
    IndustryTile, Point, Terrain,
    regional::{JourneyStop, RegionalJourney, SurveyRoute},
};

pub(super) struct JourneyRun {
    pub(super) rate: f32,
    pub(super) hold: Option<f32>,
    pub(super) elapsed: Option<f32>,
    pub(super) allocations: Option<AllocationReport>,
    pub(super) clamped_metres: f32,
    pub(super) peak_steps_per_update: usize,
    settlements: [u32; 2],
    stops: BTreeMap<usize, JourneyStop>,
}

impl JourneyRun {
    pub(super) fn from_plan(
        plan: RegionalJourney,
        rate: f32,
    ) -> (SurveyRoute, Self, BTreeMap<usize, &'static str>) {
        let stops: BTreeMap<_, _> = plan
            .waypoints
            .iter()
            .map(|waypoint| (waypoint.index, waypoint.kind))
            .collect();
        debug_assert_eq!(stops.get(&0), Some(&JourneyStop::Departure));
        debug_assert_eq!(
            stops.get(&(plan.route.points.len() - 1)),
            Some(&JourneyStop::Arrival)
        );
        let markers = stops
            .iter()
            .map(|(&index, &stop)| (index, image(stop)))
            .collect();
        (
            plan.route,
            Self {
                rate: playback_rate(rate),
                hold: None,
                elapsed: None,
                allocations: None,
                clamped_metres: 0.0,
                peak_steps_per_update: 0,
                settlements: plan.settlements,
                stops,
            },
            markers,
        )
    }

    pub(super) fn stop(&self, index: usize) -> Option<JourneyStop> {
        self.stops.get(&index).copied()
    }

    pub(super) fn stop_status(&self, index: usize) -> Option<&'static str> {
        self.stop(index).map(|stop| match stop {
            JourneyStop::Departure => "Departing the first settlement on its regional road.",
            JourneyStop::Gateway => "Turning off the arterial toward the industrial yard.",
            JourneyStop::Apron => {
                "Reached the loading apron. The journey returns to the arterial here."
            }
            JourneyStop::Fields => "Fields flank this stretch of regional road.",
            JourneyStop::Bridge => "Crossing the river on the regional bridge.",
            JourneyStop::Arrival => "Arrived in the second settlement.",
        })
    }

    pub(super) fn speed_limit(&self, world: &Sandbox, cursor: usize, road: Terrain) -> f32 {
        let point = world.player();
        let driving_yard = world
            .industrial_site_at(point)
            .is_some_and(|site| site.tile(point) == Some(IndustryTile::Drive));
        let approach = self
            .stops
            .range(cursor..=cursor.saturating_add(42))
            .any(|(_, stop)| matches!(stop, JourneyStop::Gateway | JourneyStop::Apron));
        if driving_yard || approach {
            8.0
        } else if world
            .atlas()
            .and_then(|atlas| atlas.sample(point))
            .is_some_and(|sample| sample.settlement.is_some())
        {
            TOWN_SPEED
        } else if road == Terrain::Bridge {
            ARTERIAL_AND_BRIDGE_SPEED
        } else {
            COUNTRY_SPEED
        }
    }

    pub(super) fn annotate_capture(
        &self,
        world: &Sandbox,
        cursor: usize,
        allocations: Option<AllocationReport>,
        report: &mut Value,
    ) {
        let Some(stop) = self.stop(cursor) else {
            return;
        };
        let point = world.player();
        report["waypoint"] = json!(label(stop));
        report["terrain"] = json!(world.tile(point).terrain);
        if let Some(counts) = allocations {
            report["cumulativeRustAllocationTraffic"] = json!(counts);
        }
        if stop == JourneyStop::Apron {
            report["industrialSite"] = industrial_record(world, point).unwrap_or(Value::Null);
        }
        if stop == JourneyStop::Fields {
            report["fieldBearingOffsets"] = json!(field_sides(world, point));
        }
    }

    pub(super) fn report(
        &self,
        world: &Sandbox,
        route: &SurveyRoute,
        captures: &[Value],
        bridge_steps: usize,
    ) -> Result<Value, String> {
        let last = route.points.len() - 1;
        let allocated = self
            .allocations
            .ok_or("missing journey allocation window")?;
        let elapsed = self.elapsed.ok_or("missing measured journey duration")?;
        if self.stops.len() != captures.len()
            || self.stop(0) != Some(JourneyStop::Departure)
            || self.stop(last) != Some(JourneyStop::Arrival)
            || world.player() != route.end
            || world.player_level() != 0
            || self.settlements[0] == self.settlements[1]
        {
            return Err("the journey did not complete its waypoint sequence".into());
        }
        let atlas = world.atlas().ok_or("journey requires a regional atlas")?;
        for index in 0..2 {
            let point = [route.start, route.end][index];
            let settlement = atlas.sample(point).and_then(|sample| sample.settlement);
            if !settlement.is_some_and(|site| site.id == self.settlements[index]) {
                return Err(
                    "the departure or arrival did not belong to its selected settlement".into(),
                );
            }
        }
        for ((&index, &stop), capture) in self.stops.iter().zip(captures) {
            let point = route.points[index];
            let terrain = world.tile(point).terrain;
            let valid_stop = match stop {
                JourneyStop::Gateway => point == route.edge,
                JourneyStop::Apron => industrial_record(world, point).is_some(),
                JourneyStop::Fields => !field_sides(world, point).is_empty(),
                JourneyStop::Bridge => {
                    route.bridge == Some(point) && terrain == Terrain::Bridge && bridge_steps > 0
                }
                JourneyStop::Departure => index == 0 && point == route.start,
                JourneyStop::Arrival => index == last && point == route.end,
            };
            if !valid_stop
                || !matches!(terrain, Terrain::Road | Terrain::Bridge)
                || capture["position"] != json!(point)
                || capture["routeMetres"] != json!(index)
                || capture["image"] != image(stop)
            {
                return Err(format!(
                    "journey waypoint {} did not match its live capture and terrain",
                    label(stop)
                ));
            }
        }
        let index_of = |kind| {
            self.stops
                .iter()
                .find(|&(_, &stop)| stop == kind)
                .map(|(&index, _)| index)
        };
        let industrial_spur = match (index_of(JourneyStop::Gateway), index_of(JourneyStop::Apron)) {
            (Some(gateway), Some(apron)) => {
                let metres = apron
                    .checked_sub(gateway)
                    .filter(|&metres| metres > 0)
                    .ok_or("invalid industrial spur indices")?;
                let returned = apron + metres;
                if returned > last
                    || !route.points[gateway..=apron]
                        .iter()
                        .eq(route.points[apron..=returned].iter().rev())
                {
                    return Err("the industrial spur did not return continuously to the same arterial junction".into());
                }
                Some(
                    json!({"gatewayIndex": gateway, "apronIndex": apron, "returnIndex": returned, "roundTripMetres": metres * 2}),
                )
            }
            (None, None) => None,
            _ => return Err("incomplete industrial spur evidence".into()),
        };
        Ok(json!({
            "settlements": self.settlements,
            "playbackRate": self.rate,
            "accelerationScope": "Driving clock only. Frame rendering and stream updates use native wall time.",
            "elapsedNativeSeconds": elapsed,
            "elapsedIncludesWaypointSettling": true,
            "averageRouteMetresPerNativeSecond": (last as f32) / elapsed.max(0.001),
            "travelCreditClampedMetres": self.clamped_metres,
            "maxMovementStepsPerUpdate": 4,
            "observedPeakMovementStepsPerUpdate": self.peak_steps_per_update,
            "saveBytesRoundTrip": true,
            "industrialSpur": industrial_spur,
            "rustAllocationTraffic": allocated,
            "allocationWindow": "Process-wide Rust allocator requests from travel start through arrival settling. Intermediate waypoint capture work is included. Warmup, arrival capture and final save/report are outside the window.",
        }))
    }
}

fn playback_rate(rate: f32) -> f32 {
    if rate.is_finite() {
        rate.clamp(1.0, 6.0)
    } else {
        1.0
    }
}

fn industrial_record(world: &Sandbox, point: Point) -> Option<Value> {
    let site = world.industrial_site_at(point)?;
    (site.apron == point && site.tile(point) == Some(IndustryTile::Drive)).then(|| json!({
        "building": site.id, "kind": format!("{:?}", site.kind), "arterialAccess": site.access, "apron": site.apron,
    }))
}

fn field_sides(world: &Sandbox, point: Point) -> Vec<[i32; 2]> {
    [[-1, 0], [0, -1], [1, 0], [0, 1]]
        .into_iter()
        .filter(|&[dx, dy]| {
            [12, 20].into_iter().all(|metres| {
                world
                    .tile(Point::new(point.x + dx * metres, point.y + dy * metres))
                    .terrain
                    == Terrain::Field
            })
        })
        .collect()
}

fn label(stop: JourneyStop) -> &'static str {
    match stop {
        JourneyStop::Departure => "departure",
        JourneyStop::Gateway => "gateway",
        JourneyStop::Apron => "apron",
        JourneyStop::Fields => "fields",
        JourneyStop::Bridge => "bridge",
        JourneyStop::Arrival => "arrival",
    }
}

fn image(stop: JourneyStop) -> &'static str {
    match stop {
        JourneyStop::Departure => "01-journey-departure.png",
        JourneyStop::Gateway => "02-journey-gateway.png",
        JourneyStop::Apron => "03-journey-apron.png",
        JourneyStop::Fields => "04-journey-fields.png",
        JourneyStop::Bridge => "05-journey-bridge.png",
        JourneyStop::Arrival => "06-journey-arrival.png",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::JourneyWaypoint;

    #[test]
    fn repeated_gateway_is_captured_only_on_entering_the_spur() {
        let points = vec![
            Point::new(-1, 0),
            Point::new(0, 0),
            Point::new(1, 0),
            Point::new(0, 0),
            Point::new(0, 1),
        ];
        let plan = RegionalJourney {
            route: SurveyRoute {
                start: points[0],
                edge: points[1],
                end: points[4],
                points,
                label: "test journey".into(),
                settlement: 10,
                bridge: None,
            },
            waypoints: [
                (JourneyStop::Departure, 0),
                (JourneyStop::Gateway, 1),
                (JourneyStop::Apron, 2),
                (JourneyStop::Arrival, 4),
            ]
            .map(|(kind, index)| JourneyWaypoint { kind, index })
            .to_vec(),
            settlements: [10, 20],
        };
        let (route, run, markers) = JourneyRun::from_plan(plan, 2.5);
        assert_eq!(route.points[1], route.points[3]);
        assert_eq!(markers.len(), 4);
        assert_eq!(run.stop(1), Some(JourneyStop::Gateway));
        assert_eq!(run.stop(3), None);
        assert_eq!(run.rate, 2.5);
        assert_eq!(playback_rate(f32::NAN), 1.0);
        assert_eq!(playback_rate(9.0), 6.0);
    }
}
