# Coach bay street merges and native replay measurement, v181

The Pace turnout drawings treat the stopping bay, exit taper, and return to the running lane as distinct parts of the route. The Prairie Transfer bay uses that layout principle at the scale of its measured 6.10 × 2.18 m minibus. Its street lead stays on the retained road, follows the exact berth heading at the join, and reserves the old sidewalk for people. [Pace turnout drawing](https://www.pacebus.com/sites/default/files/2025-09/TransitSupportiveGuidelines_8-25.pdf#page=154)

## Vehicle clearance

The direction-specific bay leads connect the slipway to the retained town street. The route fitter passes the measured pavement and grade limits through those joins. It rechecks the assembled approach as one continuous sweep, so a steep join or a mismatched tangent can still reject nearby sections that cleared individually. Another search can use the real paved area around a failed raster corner. It favors space away from pavement edges, then applies the same width, grade and 5.5 m minimum turn radius. [Bay fit](../../crates/worldgen/src/regional/airport_coach/bay.rs) · [Route validation](../../crates/worldgen/src/regional/airport_coach/road.rs)

Both sampled bays had a 12 m street ingress, a 26 m curved exit, and an 8 m straight exit option. Each curved exit clears 128 existing road cells across 253 sampled vehicle poses. Both town crossings stay in place.

| Seed | Gateway to town | Town to gateway |
| --- | --- | --- |
| 42 | A town bend at `(-106305, -31131)` fails the turn-radius check | 19.421 km passes the full sweep across 77,852 poses |
| 731 | The body reaches the county pavement edge at `(-111690, 190024)` | The body leaves the stitched town approach at `(-110514, 181625)` |

The checked seed 42 return starts at the bay exit and ends at the existing gateway shuttle handoff. A complete coach service still needs passage in both directions.

## Pavement shoulders

The approach retains the original regional surface record for the grass and field strips around the swept asphalt. The renderer now uses the same soil, regional texture coordinates and neighboring ground inputs across the reservation. The structural road and pedestrian ownership stay in the simulation, and the terrain projection leaves the vehicle clearance free of crops and props. The archived bay keeps its earlier finish. [Shoulder surface](../../crates/bevy_client/src/assembly_view/airport_coach/road_mesh.rs)

Native seed 42 shows the soil transition, marked crossing, and a full local bus ride in 650 frames at 15 fps. Seed 731 shows the independent site through boarding in 366 frames. Both DX12 recordings used the Radeon 8060S while the docked RTX 4090 served a concurrent workload. Both kept the same boot and reported no new hardware or display events.

## Native replay trace

Fixed gameplay recording writes a separate timing receipt for each actual GPU copy. It reports the captured slot, the gameplay update, shader frame, render pass, readback delivery and intervening render passes. This preserves the previous audio clock and raw frame-hash formats. Two archived runs using the same executable can now test whether a matching render phase accompanies matching pixel hashes. [Render timing](../../crates/bevy_client/src/native_movie/trace.rs)

Two fixed replays of the archived v179 seed 42 trip used the same executable and Radeon adapter. Their route, movie clock, world observation, final save, and 1,040,000 native PCM samples matched byte for byte. All 650 render timing rows matched on both runs, from shader frame 32 through 3277. Each copy arrived two updates later. The raw GPU hash still differed at 468 slots, before video encoding. The capture phase is held constant in this comparison, so the next visual diagnosis belongs to per-pass image content and any render inputs outside the timing receipt.
