//! Town transfer platforms for airports served by the same municipality.
mod bay;
mod circuit;
mod reciprocal;
mod road;
mod town_approach;
mod town_loop;

use std::collections::{BTreeMap, BTreeSet};

use crate::{ChunkCoord, Point, Terrain, Tile};

use super::{
    AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION, AIRPORT_COACH_STREET_REGION_GENERATOR_VERSION,
    AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION, AirportLinkGatewayHandoff, AirportLinkLine,
    RegionalWorld,
};

pub use bay::{CoachBay, CoachBayShelter, CoachBaySurface};
pub use circuit::{AirportCoachCircuit, AirportCoachStop};
#[allow(unused_imports)]
pub use road::{
    J4500_HALF_LENGTH, J4500_HALF_WIDTH, J4500_MIN_TURN_RADIUS, RoadFailure as CoachRoadFailure,
    RoadFit as CoachRoadFit, RoadRejection as CoachRoadRejection, coach_envelope,
};

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct AirportCoachAtlas {
    bays: BTreeMap<Point, CoachBay>,
    airport_buses: BTreeMap<Point, Point>,
    cells: BTreeMap<ChunkCoord, BTreeMap<Point, CoachBaySurface>>,
    blockers: BTreeSet<Point>,
    pavement_crossings: BTreeSet<Point>,
    town_approaches: BTreeMap<Point, [Option<CoachRoadFit>; 2]>,
    drive_substrate: BTreeMap<Point, Terrain>,
    circuits: BTreeMap<Point, AirportCoachCircuit>,
}

impl AirportCoachAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut transfers = Self::default();
        for airport in world.airport_links() {
            let gateway = airport.stops[0].destination;
            let mut buses: Vec<_> = world
                .urban_districts()
                .iter()
                .filter(|district| district.settlement == airport.municipality)
                .filter_map(|district| Some((district, world.bus_loop(district.id)?)))
                .collect();
            buses.sort_by_key(|(_, bus)| (distance(bus.id, gateway), bus.id));
            for (district, bus) in buses {
                if transfers.bays.contains_key(&bus.id) {
                    transfers.airport_buses.insert(airport.id, bus.id);
                    break;
                }
                let Some(bay) = bay::fit(world, bus) else {
                    continue;
                };
                if bay
                    .surfaces
                    .keys()
                    .any(|&point| transfers.surface(point).is_some())
                {
                    continue;
                }
                for (&point, &surface) in &bay.surfaces {
                    transfers
                        .cells
                        .entry(point.chunk())
                        .or_default()
                        .insert(point, surface);
                    if bay.blocks(point) {
                        transfers.blockers.insert(point);
                    }
                    if surface == CoachBaySurface::Crossing
                        && world.tile(point).terrain == Terrain::Pavement
                    {
                        transfers.pavement_crossings.insert(point);
                    }
                    if world.version >= AIRPORT_COACH_STREET_REGION_GENERATOR_VERSION
                        && surface == CoachBaySurface::Drive
                    {
                        let previous = world.tile(point).terrain;
                        if matches!(previous, Terrain::Grass | Terrain::Field) {
                            transfers.drive_substrate.insert(point, previous);
                        }
                    }
                }
                if world.version >= AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION {
                    transfers.town_approaches.insert(
                        bus.id,
                        [0, 1].map(|tap| town_approach::fit(world, district, tap)),
                    );
                }
                transfers.bays.insert(bus.id, bay);
                transfers.airport_buses.insert(airport.id, bus.id);
                break;
            }
        }
        transfers
    }

    fn surface(&self, point: Point) -> Option<CoachBaySurface> {
        self.cells.get(&point.chunk())?.get(&point).copied()
    }

    pub(super) fn tile(&self, point: Point, elevation: u16) -> Option<Tile> {
        let terrain = match self.surface(point)? {
            CoachBaySurface::Crossing if self.pavement_crossings.contains(&point) => {
                Terrain::Pavement
            }
            CoachBaySurface::Drive | CoachBaySurface::Crossing => Terrain::Road,
            CoachBaySurface::Landing
            | CoachBaySurface::Walk
            | CoachBaySurface::Shelter
            | CoachBaySurface::Marker => Terrain::Pavement,
        };
        Some(Tile {
            terrain,
            feature: None,
            elevation: elevation.min(255) as u8,
        })
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.blockers.contains(&point)
    }
}

impl RegionalWorld {
    pub(super) fn fit_airport_coach_circuits(&mut self) {
        use rayon::prelude::*;
        let airports: Vec<Point> = self.airport_coaches.airport_buses.keys().copied().collect();
        let measured: Vec<_> = airports
            .into_par_iter()
            .filter_map(|airport| {
                let [Ok(outward), Ok(returning)] = self.measure_coach_legs(airport, true)? else {
                    return None;
                };
                let bay = self.airport_coach_bay_for(airport)?;
                let circuit = circuit::assemble(
                    self.airport_link(airport)?,
                    self.bus_loop(bay.bus)?,
                    bay,
                    &outward,
                    &returning,
                )?;
                Some((airport, bay.bus, circuit))
            })
            .collect();
        let mut scheduled_bays = BTreeSet::new();
        self.airport_coaches.circuits = measured
            .into_iter()
            .filter_map(|(airport, bus, circuit)| {
                if scheduled_bays.contains(&bus) {
                    return None;
                }
                scheduled_bays.insert(bus);
                Some((airport, circuit))
            })
            .collect();
    }

    pub fn airport_coach_circuits(&self) -> impl Iterator<Item = &AirportCoachCircuit> {
        self.airport_coaches.circuits.values()
    }

    pub fn airport_coach_circuit(&self, airport: Point) -> Option<&AirportCoachCircuit> {
        self.airport_coaches.circuits.get(&airport)
    }

    pub fn airport_coach_bays(&self) -> impl Iterator<Item = &CoachBay> {
        self.airport_coaches.bays.values()
    }

    pub fn airport_coach_bay(&self, bus: Point) -> Option<&CoachBay> {
        self.airport_coaches.bays.get(&bus)
    }

    pub fn airport_coach_bay_for(&self, airport: Point) -> Option<&CoachBay> {
        self.airport_coach_bay(*self.airport_coaches.airport_buses.get(&airport)?)
    }

    pub fn airport_coach_surface_at(&self, point: Point) -> Option<CoachBaySurface> {
        self.airport_coaches.surface(point)
    }

    /// Pre-construction terrain for rendering the unpaved shoulder of the signed bay.
    pub fn airport_coach_soil_at(&self, point: Point) -> Option<Terrain> {
        self.airport_coaches.drive_substrate.get(&point).copied()
    }

    /// Measured road centerline spanning the joint from stitched road to town street.
    pub fn airport_coach_town_approach(&self, bus: Point, tap: usize) -> Option<&CoachRoadFit> {
        self.airport_coaches
            .town_approaches
            .get(&bus)?
            .get(tap)?
            .as_ref()
    }

    /// Fitted public street approaches ordered as inbound to the bay, then outbound.
    pub fn airport_coach_street_leads(&self, bus: Point) -> Option<[Vec<CoachRoadFit>; 2]> {
        if self.version < AIRPORT_COACH_STREET_REGION_GENERATOR_VERSION {
            return None;
        }
        Some(self.airport_coach_bay(bus)?.street_leads(self))
    }

    /// Survey the two road legs from the airport gateway to the town bay and back.
    pub fn survey_airport_coach_route(
        &self,
        airport: Point,
    ) -> Option<[Result<CoachRoadFit, CoachRoadRejection>; 2]> {
        self.measure_coach_legs(airport, false)
    }

    fn measure_coach_legs(
        &self,
        airport: Point,
        require_closed: bool,
    ) -> Option<[Result<CoachRoadFit, CoachRoadRejection>; 2]> {
        let link = self.airport_link(airport)?;
        let bay = self.airport_coach_bay_for(airport)?;
        let district = self
            .urban_districts()
            .iter()
            .find(|district| district.id == bay.bus)?;
        let gateway = link.stops[0].destination;
        let [ingress, egress] = bay.joins;
        if self.version >= AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION {
            let seams = [0, 1].map(|tap| self.airport_coach_town_approach(bay.bus, tap));
            let endpoint = |point: Point| road::RoadEndpoint {
                point,
                position_mm: [point.x * 1000, point.y * 1000],
                forward_mm: bay.forward.map(|axis| axis * 1000),
            };
            // All leads and handoffs see the same finished ground, including
            // rejected cells. Keep the pavement survey local to this airport.
            let mut pavement = rustc_hash::FxHashMap::default();
            let mut survey = |start, end| {
                road::survey_directed_via(self, district, link, start, end, seams, &mut pavement)
            };
            let handoffs = link.gateway_handoffs();
            let leads = self.airport_coach_street_leads(bay.bus).unwrap_or_default();
            if self.version >= AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION {
                let returning = survey_from_handoffs(&handoffs.arrival, gateway, |handoff| {
                    survey_via_lead(
                        self,
                        handoff,
                        endpoint(egress),
                        &leads[1],
                        false,
                        &mut survey,
                    )
                });
                if require_closed && returning.is_err() {
                    return None;
                }
                let outward = returning
                    .as_ref()
                    .ok()
                    .and_then(|fit| measure_reciprocal(self, link, bay, fit))
                    .map_or_else(
                        || {
                            survey_from_handoffs(&handoffs.departure, gateway, |handoff| {
                                survey_via_lead(
                                    self,
                                    handoff,
                                    endpoint(ingress),
                                    &leads[0],
                                    true,
                                    &mut survey,
                                )
                            })
                        },
                        Ok,
                    );
                return Some([outward, returning]);
            }
            return Some([
                survey_from_handoffs(&handoffs.departure, gateway, |handoff| {
                    survey_via_lead(
                        self,
                        handoff,
                        endpoint(ingress),
                        &leads[0],
                        true,
                        &mut survey,
                    )
                }),
                survey_from_handoffs(&handoffs.arrival, gateway, |handoff| {
                    survey_via_lead(
                        self,
                        handoff,
                        endpoint(egress),
                        &leads[1],
                        false,
                        &mut survey,
                    )
                }),
            ]);
        }
        Some([
            road::survey(self, district, link, gateway, ingress),
            road::survey(self, district, link, egress, gateway),
        ])
    }
}

fn measure_reciprocal(
    world: &RegionalWorld,
    link: &AirportLinkLine,
    bay: &CoachBay,
    returning: &CoachRoadFit,
) -> Option<CoachRoadFit> {
    link.gateway_handoffs()
        .departure
        .iter()
        .find_map(|handoff| {
            let endpoint = road::RoadEndpoint {
                point: handoff.point,
                position_mm: handoff.position_mm,
                forward_mm: handoff.forward_mm,
            };
            let (lead, sample) = reciprocal::gateway_lead(world, endpoint, returning).ok()?;
            let reversed = reciprocal::reverse_span(world, returning, sample, 0).ok()?;
            let toward_town = town_loop::fit(world, bay, &reversed)?;
            road::join_fits(world, &lead, &toward_town).ok()
        })
}

fn survey_via_lead(
    world: &RegionalWorld,
    gateway: road::RoadEndpoint,
    bay: road::RoadEndpoint,
    leads: &[CoachRoadFit],
    arriving: bool,
    survey: &mut impl FnMut(
        road::RoadEndpoint,
        road::RoadEndpoint,
    ) -> Result<CoachRoadFit, CoachRoadRejection>,
) -> Result<CoachRoadFit, CoachRoadRejection> {
    let mut lead_failure = None;
    for lead in leads.iter().take(3) {
        let index = if arriving {
            0
        } else {
            lead.positions_mm.len() - 1
        };
        let Some(street) = lead.contact(index, false) else {
            continue;
        };
        let outcome = if arriving {
            survey(gateway, street).and_then(|fit| road::join_fits(world, &fit, lead))
        } else {
            survey(street, gateway).and_then(|fit| road::join_fits(world, lead, &fit))
        };
        match outcome {
            Ok(fit) => return Ok(fit),
            Err(failure) if lead_failure.is_none() && failure.candidate_metres.is_some() => {
                lead_failure = Some(failure);
            }
            Err(_) => {}
        }
    }
    let direct = if arriving {
        survey(gateway, bay)
    } else {
        survey(bay, gateway)
    };
    direct.map_err(|failure| lead_failure.unwrap_or(failure))
}

fn survey_from_handoffs(
    handoffs: &[AirportLinkGatewayHandoff],
    gateway: Point,
    mut attempt: impl FnMut(road::RoadEndpoint) -> Result<CoachRoadFit, CoachRoadRejection>,
) -> Result<CoachRoadFit, CoachRoadRejection> {
    let mut rejection = CoachRoadRejection {
        at: gateway,
        reason: CoachRoadFailure::NoSignedRoute,
        candidate_metres: None,
    };
    for handoff in handoffs {
        let endpoint = road::RoadEndpoint {
            point: handoff.point,
            position_mm: handoff.position_mm,
            forward_mm: handoff.forward_mm,
        };
        match attempt(endpoint) {
            Ok(fit) => return Ok(fit),
            Err(failure) if rejection.candidate_metres.is_none() => rejection = failure,
            Err(_) => {}
        }
    }
    Err(rejection)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
