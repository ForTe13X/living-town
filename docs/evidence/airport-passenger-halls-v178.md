# Airport passenger halls, v178

Central Illinois Regional Airport puts ticketing, baggage claim, ground services and public amenities on its main level. Peoria puts ticket counters by the main entrance and directs arriving passengers through the gate area to a separate claim lobby. These relationships inform the landside retrofit. The original Prairie Air interiors place a ground transport waiting area on the arrival side of the public hall and sign the approach to the existing check-in counter. [CIRA terminal map](https://cira.com/terminal-map/) · [CIRA carts and ground service](https://cira.com/at-the-airport/services/) · [Peoria baggage layout](https://www.flypia.com/services/baggage/) · [FAA terminal planning](https://www.faa.gov/airports/resources/advisory_circulars/index.cfm/go/document.current/documentnumber/150_5360-13)

## Floor and fixtures

The fitter reads existing terminal rooms, openings, fixture blocks and signed contacts. The municipal program fits a smaller waiting area and shorter check-in guide. The regional program fits more seats and a longer guide. It validates the paths between the ticket desk, arrival corridor, claim, gate, terminal doors and shuttle information board. [Floor and fixture fitter](../../crates/worldgen/src/regional/airport_passenger_hall.rs) · [Geometry checks](..\..\crates\worldgen\tests\transport\airport_passenger_halls.rs)

The first survey found a waiting area in all eight generated airports on seeds 42 and 731, split evenly between municipal and regional terminals. The municipal waiting areas covered 27 m² and the regional areas covered 51 m². The check-in guides occupied three and nine cells respectively. The airport layouts on these two seeds exercised three inward orientations.

| Original model | Width × depth × height | Contact |
| --- | --- | --- |
| Lounge seat and side table | 1.833 × 0.765 × 1.088 m | Two signed floor cells, seat top 0.551 m |
| Ground transport information board | 0.944 × 0.471 × 2.201 m | Single floor cell, signed reading spot in front |
| Nested baggage carts | 1.851 × 0.808 × 1.062 m | Two signed floor cells beside the public aisle |
| Wheeled carry-on | 0.422 × 0.305 × 0.820 m | Wheels at grade, hand aligned to the handle |

The source builder validates scale and grade contact. All four GLBs passed Khronos validation with zero messages and rebuilt to identical SHA-256 digests. Bronze queue inlays and blue-green waiting tiles follow the generated floor zones. [Asset builder](../../tools/art_pipeline/build_airport178.py)

## Shuttle and traveler

The lounge board reads the same timetable as the terminal curb. The traveler walks the signed approaches, queues beside the boarding contact, steps through the right-hand door, and takes a measured seat in the moving minibus. The carry-on follows the hand on foot and rests in the rear restraint bay during the ride. The traveler takes up one seat while aboard. Pose, visit time and occupancy derive from the existing saved clock and service delay state. [Traveler simulation](../../crates/sandbox_world/src/airport_link/traveler.rs) · [Native projection](../../crates/bevy_client/src/assembly_view/airport_traveler.rs)

Launch `cargo run -p bevy_client --bin sandbox -- --region --seed 42 --visit airport-hall` to start at an information board or use `--visit airport-link` to begin at a gateway curb. **Q** rotates the nearby view and **E** boards or exits during the signed opening. The first check-in counter and baggage claim retain their existing controls.

## Verification and open work

The seed 42 regional recording covers gateway boarding, a shared 1.728 km ride, exit to the covered curb, the terminal information board and onward check-in. The seed 731 municipal recording starts from a saved approach with both passengers on board, then follows the curb walk into the public hall. The native recordings contain 2,462 and 346 frames respectively at 15 frames per second. Both use the Radeon 8060S through DX12. Each run kept the same Windows boot and reported no new hardware or display events.

The hall stills show the board display matching the HUD at 4:40 in the regional terminal and 7:05 in the municipal terminal. The regional recording also shows substantial empty space between fixtures. The native checks verify the same traveler and two occupied seats during the shared trip, exact save round trips at signed contacts, and game audio alongside the captured frames. Workspace Clippy and the two hall and six shuttle tests passed, including the archived v177 layout and shuttle checks.

Two ordinary county road graphs reach an existing town bus berth from the gateway street. Applying a vehicle envelope at the bends and fitting a boarding bay are the next tests for integrating the airport trip with bus and subway service. [Illinois precedents and road survey](../illinois-airport-ground-transit.md)
