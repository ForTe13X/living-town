# Airport gateway and town road handoffs, v180

Illinois roadway drawings fit the turning vehicle first, then relate the pavement and shoulder returns to its swept area. Prairie Transfer uses the measured 6.10 × 2.18 m minibus, a 5.5 m minimum centerline radius, and whole-body checks at quarter-metre intervals. These are the sandbox vehicle's dimensions and operating limits. [IDOT intersections manual and Figure 34-2B](https://idot.illinois.gov/content/dam/soi/en/web/idot/documents/doing-business/manuals-split/local-roads-and-streets/chapter-34.pdf#page=27) · [Pace transit supportive guidelines](https://www.pacebus.com/tsg)

## Gateway and town road fit

The same shuttle path that serves the gateway now supplies its actual vehicle handoffs. An arrival and a departure each carry the circuit index, exact millimetre position, and signed driving heading on a straight county road. The pedestrian gateway destination retains its address. A survey tries the gateway vehicle contact and paved alternatives, then tests passage through the town approach in both directions. The route fitter preserves heading at each end and checks the complete body on the composed road at each sample. [Gateway fitting](../../crates/worldgen/src/regional/airport_link/ends.rs) · [Directed road survey](../../crates/worldgen/src/regional/airport_coach/road.rs)

The town fitter separates the final straight street from the diagonal stitched approach. It gives that joint a continuous centerline, with arcs checked against the existing paved surface and grade. It can offer either fitted approach to the route survey without altering the road or replacing an established crossing. Survey success describes clearance between the two vehicle contacts. Passenger scheduling still depends on the full closed route and conflicts with traffic at the shared crossings. [Town seam fitting](../../crates/worldgen/src/regional/airport_coach/town_approach.rs)

Each sampled airport produced five exact gateway contacts in each direction. Both town approaches passed the local sweep for each seed. The whole route still has unsolved contacts.

| Seed | Fitted town approaches | Reported outbound failure | Reported return failure |
| --- | --- | --- | --- |
| 42 | 26 m and 30 m | Town bend at `(-106305, -31131)` lacks turn radius | The body touches unsigned sidewalk near the bay exit at `(-106297, -30975)` |
| 731 | 29 m and 36 m | The body leaves the county pavement at `(-111690, 190024)` | The body touches unsigned sidewalk near the bay exit at `(-110421, 181723)` |

The first outbound candidates measured 19.813 km and 18.125 km on the signed grid. The return rejections occur on short constituent sections of the assisted routes. Moving the bay's outbound contact or extending a continuous road lead must clear the actual body on the existing roadway and keep those sidewalks open.

## Pavement and markings

On the coach bay, the renderer cuts the continuous padded vehicle outline on the same quarter-metre station grid. The asphalt and gravel shoulder are clipped within the bay's claimed cells. The surrounding grass material fills the taper around the finished asphalt. Painted bars follow the two-cell signed road crossing, and the retained pavement still runs across the driveway. The same reserved tile space remains available for simulation.

The geometry harness verified 22,382 minibus-body positions inside the emitted asphalt triangles per seed and matching edges across the chunk boundary. The two sampled bays each have 62.08 m² of swept asphalt inside their 91 m² drive reservation. [Surface geometry and checks](../../crates/bevy_client/src/assembly_view/airport_coach/road_mesh.rs)

## Native gameplay

The seed 42 recording follows the local bus departure board, the marked crossing, and the bus ride to the other curb. Seed 731 exercises the independent bay and boards its local bus. The recordings preserve 650 and 366 native frames at 15 fps, respectively, with the game audio. Both used the RTX 4090 through DX12 and reported no new hardware or display events. The curved asphalt reads clearly at the playable camera distance. A tonal boundary remains where the bay's grass fill meets the surrounding terrain.

The v180 executable replayed the archived v179 seed 42 trip on the same adapter. The signed route, all checkpoint saves, and all 1,040,000 native PCM samples matched byte for byte. Four of six PNG checkpoint stills matched exactly. The other two differed by a single pixel each. At the movie level, 546 of 650 GPU frame hashes differed from the older capture. A second run using the same v180 executable still differed at 521 of 650 captured frames while reproducing the saved state and audio. This confirms run-to-run variation in visual capture. Both archive runs reported a stable Windows boot and no new hardware or display events.
