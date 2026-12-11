# Airport Link ground shuttle, v176

The shuttle serves a town gateway and its own municipality’s airport. At the town gateway, a sheltered boarding pad leads to the existing municipal street through the signed county connector. At the airport, the shuttle enters through one existing driveway, reaches the covered public curb, and leaves through the opposite driveway. The curb path reaches the public doors and check-in hall. [Illinois precedents and original layout](../illinois-airport-ground-transit.md)

## Fitted layout and art

The fitter traces the existing county road graph, then places a terminal loop and a gateway turnout where the surrounding land, occupied frontages and public paths leave room. It checks the oriented 6.10 × 2.18 m body at quarter-metre intervals against the actual rendered steering. The wider and compact gateway loops use 5–7 m centerline radii. The compact loop can move back along the retained county approach to leave occupied frontage clear. At airport crossings the shuttle yields to a pedestrian in its upcoming swept path. [Generated plan](../../crates/worldgen/src/regional/airport_link/ends.rs) · [County-road trace](../../crates/worldgen/src/regional/airport_link/route.rs)

The original seven-seat minibus has a right-side sliding door, a fitted sill, an exposed cabin during the ride, and separate door and rolling sounds. Its shelter uses a glazed windbreak, bench, baggage shelf and route panel. The minibus, shelter, roof and door GLBs rebuilt byte-for-byte and passed Khronos validation with zero errors or warnings. [Reproducible asset builder](../../tools/art_pipeline/build_airport176.py)

## Clock and saves

The shuttle advances about 3 m per 0.65-second world tick in the gateway and airport approaches and about 11 m per tick on the county road. The player boards during the open-door interval and rides against the same clock that drives the renderer and stop ETA. An occupied landing can delay exit. A missed stop leaves the rider aboard for the next open berth. The save retains the route, boarding stop, anchored player position, fractional clock and any pedestrian delay. [Simulation and replay](../../crates/sandbox_world/src/airport_link.rs)

## Reproduction

`cargo test -p worldgen --test airport_links` checks native geometry for seeds 42 and 731 and preservation of the archived v175 world. All eight airports fitted a drivable measured loop, a signed municipal connector and a walk from the airport curb to its public entrance. Complete loops ranged from 3.48 to 18.87 km. The park-overlay check found zero overlaps across 38 surveyed parks and fieldhouses. `cargo test -p sandbox_world --lib airport_link` exercises in-motion saves, boarding, exit, missed stops, blocked landings, and pedestrian holds.

Launch with `cargo run -p bevy_client --bin sandbox -- --region --seed 42 --visit airport-link`. Stand on the tactile pad with the doors open and press **E**. The same key exits to the marked pad at arrival. **Q** rotates the nearby curb view. Follow the airport curb to the public doors and check-in. [Native route observer](../../crates/bevy_client/src/site_observation/route/airport_link.rs)

## Native gameplay evidence

| Case | What the game recorded | Native frames |
| --- | --- | ---: |
| Seed 42 complete trip | Gateway boarding, 1.73 km continuous ride, terminal curb exit, public door opening, and onward flight check-in | 2,396 |
| Seed 42 cold restore | Resume a saved rider on the approach, exit at the berth, walk to the hall, and check in | 412 |
| Seed 731 gateway | Shelter, boarding, and departure from a separately fitted county connector | 133 |
| Seed 42 street-side return | Stationary street-side curb view, return boarding from the saved alighting position, and departure for town | 126 |

The recorder produced 1440 × 900 video at 15 fps and 24 kHz game audio. The full take runs 159.73 seconds. The original five-minute watchdog stopped the first take during encoding, after all gameplay checkpoints were recorded. The finished take completed in 314.23 seconds under the extended watchdog. The RTX 4090 rendered in Direct3D 12, peaked at 37.34°C during the finished take, and logged no hardware or display alerts during that capture.

The two full gameplay attempts produced byte-identical saves at gateway boarding, in motion, curb exit, and onward check-in. The curb exit and check-in stills matched byte for byte. The boarding still differed by 18 pixels out of 1,296,000, and the in-motion still differed by one pixel. Each recorded watch restores its save and verifies the real vehicle pose and signed rider state. Original captures and measurement receipts are stored in the local `local/verification/airport-link-v176` directory.
