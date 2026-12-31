#[path = "support/surveys.rs"]
mod surveys;
use surveys::current as survey;

#[cfg(feature = "legacy-worldgen")]
#[path = "transport/airport_coach_bays.rs"]
mod airport_coach_bays;
#[path = "transport/airport_coach_circuit.rs"]
mod airport_coach_circuit;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/airport_coach_street_leads.rs"]
mod airport_coach_street_leads;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/airport_links.rs"]
mod airport_links;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/airport_passenger_halls.rs"]
mod airport_passenger_halls;
#[path = "transport/airport_road_handoffs.rs"]
mod airport_road_handoffs;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/bus_corridors.rs"]
mod bus_corridors;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/civic_crossings.rs"]
mod civic_crossings;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/coach_subway_interchange.rs"]
mod coach_subway_interchange;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/county_connections.rs"]
mod county_connections;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/grocery_delivery.rs"]
mod grocery_delivery;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/market_receiving.rs"]
mod market_receiving;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/regional_airports.rs"]
mod regional_airports;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/regional_parking.rs"]
mod regional_parking;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/residential_drives.rs"]
mod residential_drives;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/rounded_urban_approaches.rs"]
mod rounded_urban_approaches;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/side_receiving.rs"]
mod side_receiving;
#[path = "transport/stitched_routes.rs"]
mod stitched_routes;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/subway_stations.rs"]
mod subway_stations;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/subway_transfer.rs"]
mod subway_transfer;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/urban_approach_curves.rs"]
mod urban_approach_curves;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/urban_crossings.rs"]
mod urban_crossings;
#[cfg(feature = "legacy-worldgen")]
#[path = "transport/warehouse_loading_bays.rs"]
mod warehouse_loading_bays;
