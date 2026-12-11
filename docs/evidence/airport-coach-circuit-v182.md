# Scheduled Prairie Transfer coach, v182

Connect Transit runs its Tan route between Uptown Station and Central Illinois Regional Airport. Prairie Transfer uses that relationship by linking a town interchange with the existing airport gateway shuttle. The stop and road geometry come from the generated town and the airport's retained ground transport. [Connect Transit Tan route](https://connect-transit.com/routes/timetables/route/tan-route) · [Airport ground transportation](https://cira.com/parking-transportation/public-transportation/)

## A coach circuit needs two checked road legs

The route fitter can reuse a checked trunk in the opposite direction. A new continuous lead joins the exact departure position and heading on the gateway road to that trunk. Near town the fitter leaves the reversed trunk on the actual town street, turns on retained asphalt, and joins the mouth of the existing bay in its driving direction. It measures the complete linked parts against the original body, curve and grade requirements. The two gateway approaches and the town's existing pull-through complete the circuit. [Gateway fit](../../crates/worldgen/src/regional/airport_coach/reciprocal.rs) · [Town ingress](../../crates/worldgen/src/regional/airport_coach/town_loop.rs) · [Closed geometry](../../crates/worldgen/src/regional/airport_coach/circuit.rs)

The coach and the local Airport Link reserve their shared approach where the swept corridors overlap. The first vehicle to enter the shared section keeps its turn through the existing berth. At the town end a local bus waits at a stop whose full rectangle clears the coach's entire sweep. The coach starts at a curb that clears the full local bus circuit. Both holds use the saved vehicle delays. Passengers use the same signed stops and clock in interactive and headless worlds. [Saved coach schedule](../../crates/sandbox_world/src/airport_coach_service.rs) · [Local shuttle interlock](../../crates/sandbox_world/src/airport_link.rs) · [Town bus clock](../../crates/sandbox_world/src/transit.rs)

## Vehicle and wayfinding

The regional body uses the same measured minibus envelope, curbside sliding door, seating and removable roof as the fitted airport vehicle. A cream and teal finish, roof lettering, side sign and amber display distinguish the town coach. The animation uses the same sill and seat contacts as the measured model. The three parts preserve the original position and normal geometry and rebuild byte for byte. [Coach asset builder](../../tools/art_pipeline/build_airport182.py)

## Trip and save checks

Seed 42 fits a 38.928 km circuit. The airport gateway is 19.459 km along the circuit from the town in one direction and 19.469 km in the other, including the two signed turnouts. A regular simulation boarded at the town, alighted at the gateway on tick 2,240, and boarded again for the return to the original curb on tick 4,102. The nearest sampled centre gaps were 9.317 m to the town bus and 13.140 m to Airport Link. Body rectangles cleared at every sampled tick. The dispatchers used one of the town bus's two stops as a safe refuge.

The local terminal shuttle opened its doors 480 ticks after the coach arrived in the tested transfer. The gateway stays exclusive while the coach travels along the shared stretch. Seed 731 retained its signed town bay and local bus. Its regional road fell short of a complete coach circuit, so the clock did not dispatch a coach. [Ordinary-seed coverage](..\..\crates\worldgen\tests\transport\airport_coach_circuit.rs) · [Round-trip and saved ride test](..\..\crates\sandbox_world\tests\transit_facilities\airport_coach_service.rs)

## Native gameplay

Five in-game chapters record boarding, reload on the county road, airport arrival, the Airport Link transfer, and the return to town. The reel contains 1,385 native 1440 × 900 frames at 15 fps over 92.3 seconds. Chapter cuts skip long driving and waiting periods. Every recorded service checkpoint passed an exact save restore. Both reels keep the source H.264 frame packets and cadence. The lossless master also keeps all 2,216,000 native PCM samples. The docked RTX 4090 ran the five DX12 captures with no logged hardware or display alerts.

The airport gateway still shows stepped paint and pavement edges from the retained tile surface. The coach's clearance follows the continuous swept lane through that turnout.

## Archived town-bus replay

The v182 build replayed the seed 42 v181 town-bus outing on the same Radeon 8060S DX12 renderer as the original. The route events, all five save files, and all 1,040,000 PCM samples matched exactly. The shader frame and render pass matched across all 650 movie frames. Of those, 62 raw RGBA frames matched byte for byte. The six saved checkpoint images differed by 0 to 284 pixels each at 1440 × 900.

## Fitting a bus and subway interchange

Chicago's 95th/Dan Ryan station links two surface bus terminals across the street and offers elevator, escalator and stair access from the concourse to the rail platform. That layout gives an Illinois reference for a larger transfer complex. The existing compact forecourts already fit shorter signed walks between local bus stops and below-grade platforms. [CTA 95th/Dan Ryan terminal](https://www.transitchicago.com/95thTerminal/) · [Existing subway forecourts](subway-transfer-v177.md)

The seed 42 coach bay connects to local stop 0, and a fitted subway entrance connects to stop 1 on the same bus. The current operating subway lines serve other districts. Fit the street entrance and rail corridor together in a coach-served district, then use the existing bus between curbs or a covered pedestrian connection where a continuous public walk fits. A larger terminal needs room for separate bay circulation, sheltered public space and independent vertical access. Verify the signed walk on two ordinary seeds, then record a complete trip to the second rail station and a missed train followed by save and reload while waiting. [Subway rail fit](../../crates/worldgen/src/regional/subway/rail.rs) · [Subway transfer fit](../../crates/worldgen/src/regional/subway_transfer.rs)

## Airport terminal connections

The direct ground shuttle suits the current regional airfields. Airports with more terminal frontage can fit a sheltered passage from an adjacent rail station, as at Midway. A larger site can fit a shared lower concourse for several terminals, with a separate people mover connection where walking continuity runs out, as at O'Hare. An outlying ground transport building can hold regional bus bays and parking with its own shuttle contact. Each facility needs its own arrival and departure addresses before it can appear on an in-game sign. [CTA airport connections](https://www.transitchicago.com/airports/) · [O'Hare Multi-Modal Facility](https://www.flychicago.com/ohare/tofrom/MultimodalFacility/Pages/default.aspx)
