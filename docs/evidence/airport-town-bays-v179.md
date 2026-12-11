# Airport-to-town transfer bays, v179

Uptown Station in Normal shares transfers among town buses, regional services, and rail. The Central Illinois Regional Airport lists its terminal as a stop on the Tan Line and points passengers to Uptown Station for onward regional travel. The Prairie Transfer program uses that arrangement to fit an independent town lay-by and a short public walk to a retained local bus berth. [Town of Normal](https://www.normalil.gov/1102/Uptown-Station) · [Airport ground transport](https://cira.com/parking-transportation/public-transportation/) · [Pace transit guidelines](https://www.pacebus.com/sites/default/files/2020-04/Transit_Supportive_Guidelines.pdf#page=80)

## Site fit

The fitter pairs an existing Airport Link with a town bus in the same municipality. It looks for clear ground on the outside of the town street, then sweeps a 6.10 × 2.18 m vehicle body between the retained road contacts. The 44 m span has a 15 m taper at each end and moves the berth 5.30 m away from the running lane. A 7 × 2 m landing and adjoining paved row separate the boarding contact from the vehicle sweep. Existing sidewalks continue across the slipways, and the signed transfer uses a two-cell street crossing where the original sidewalks cannot reach the bus curb directly. The public walk ends at the existing playable stop. [Site fitter](../../crates/worldgen/src/regional/airport_coach/bay.rs)

The platform accepts a 6 m or 8 m cantilever shelter where clear space permits it. A separate pylon fits on one cell and shows the current local bus countdown. The seats use ash slats behind a glazed windbreak. Zinc roof seams, rear posts, and a measured clear waiting area follow the same geometry in both shelter sizes. The tactile edge uses a normal map to retain the raised-dome profile at the playable camera distance. The five original GLBs rebuilt byte-for-byte and passed Khronos validation without messages. [Deterministic asset builder](../../tools/art_pipeline/build_airport179.py)

## Road clearance

The on-demand road survey attempts the two public road legs from the gateway street to the bay contacts. It validates whole-body clearance at quarter-metre intervals, measures turns against a 5.5 m minimum radius and checks the grade against the composed roadway. Its result is a measured centerline or a rejection with the point and cause. A closed service also needs the gateway-to-road handoff, the town return and actual dispatch. Timetable signs at the town bay show the existing local bus service. [Road survey](../../crates/worldgen/src/regional/airport_coach/road.rs)

| Seed | Bay to local bus | Signed outbound / return road length | Rejected turn |
| --- | ---: | ---: | --- |
| 42 | 30 m | 19.908 / 19.952 km | Gateway approach at `(-111678, -21453)` |
| 731 | 30 m | 18.071 / 18.115 km | Town approach at `(-110492, 181624)` |

Both measured paths in each town need more turning space at the contact shown. The gateway in seed 42 reaches a right-angle turn after four metres. The seed 731 contact is on a signed stitched street approaching the district. The two lengths measure road connectivity up to the respective slipway mouths. They exclude the airport shuttle and the path through the new bay.

The gateway needs its own signed vehicle exit tangent and a continuous swept approach from the existing turnout. The existing pedestrian contact can keep its address. At the town seam, the other district approach is a candidate before fitting any wider curve. Any change to the through road must reserve the whole swept surface and preserve the adjoining lots and sidewalks. The same survey should pass the linked route in both directions before a coach appears on the live board.

## Play

Run `cargo run -p bevy_client --bin sandbox -- --region --seed 42 --visit airport-coach` to start at the town board. Read the local departure, follow the paved transfer to the original curb, and board with **E** when the doors open. **Q** rotates the view by the pylon. The headless trial on both seeds read the same bus clock before boarding and restored the occupied bus state byte for byte. A v178 world still loads its original local bus stops.

## Native gameplay

On seed 42 the player reads the pylon, crosses to the existing bus stop, boards, and gets off at the second stop. Seed 731 independently demonstrates the same transfer through boarding. The recordings are 650 and 366 frames at 15 fps on the docked RTX 4090 using DX12. Both preserve the native audio in their source recording and round-trip the observed timetable and player state. The two runs reported no new hardware or display events.

Both sites fitted the full 8 m shelter. The footage shows the zinc roof, wood seats, landing strip, and physical board matching the HUD at 23 seconds. The asphalt around the swept curve still follows a stepped one-metre edge in the rendered surface. Geometry tests also verified the 44 m fit, existing bus berth clearance, and archived v178 behavior. [Composed site checks](..\..\crates\worldgen\tests\transport\airport_coach_bays.rs)
