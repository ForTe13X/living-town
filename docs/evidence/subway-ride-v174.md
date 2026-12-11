# Prairie Loop rail shuttle in v174

## Illinois references

CTA's Belmont Blue Gateway connects a neighborhood bus stop to an underground station with a recognizable street entrance. CTA's historic 6000- and 2400-series cars were about 14.6 m long, and the 5000 series provides precedents for aisle-facing seating and illuminated route information. Prairie Loop uses original headhouses and a 15 m car with a cab at each end. The experiments compress the distance between stations to 43–77 m. [Belmont station project](https://www.transitchicago.com/yournewblue/) · [CTA heritage fleet](https://www.transitchicago.com/heritagefleet/) · [CTA 5000-series introduction](https://www.transitchicago.com/5000-series-rail-cars-make-their-debut-on-the-green-line/)

## Site fit and boarding

The fitter starts at a retained v173 station and checks other frontages along the same road reserve. It looks for a pedestrian path from the existing bus stop and grade space for a headhouse and lift. It fits a full 31 m platform when space allows, and a 19 m terminal where the track can carry the same car on a shorter platform. The terminal owns its signed ground, mezzanine, and platform cells. A service corridor reserves a three-metre sweep under the live street, checks elevation across the full width, and keeps eight metres past each berth for the car body.

| Ordinary seed | Prairie Junction | Market Street | Between berths | Platform lengths |
| --- | --- | --- | ---: | ---: |
| 42 | (−67824, −160061) | (−67824, −160138) | 77 m | 31 m and 19 m |
| 42 | (76552, −232402) | (76552, −232342) | 60 m | 31 m and 31 m |
| 731 | (65610, −223785) | (65610, −223729) | 56 m | 31 m and 31 m |
| 731 | (112987, −290234) | (112987, −290191) | 43 m | 31 m and 31 m |

The platform is 8.3 m below street level. The car runs on 1.435 m gauge track. The signed boarding cell is two metres from the track center, and a fitted platform lip reduces horizontal clearance at the doorway to about 67 mm. Both the stairs and the lift can reach that cell. The recessed track stays out of the walking graph. [Fitter](../../crates/worldgen/src/regional/subway/rail.rs) · [Geometry checks](..\..\crates\worldgen\tests\transport\subway_stations.rs) · [Original railcar and door-sweep checks](../../tools/art_pipeline/build_transit174.py)

![Measured street, mezzanine and platform elevations beside a dimensioned track and railcar section](../media/subway-ride-v174-section.png)

[Seed 42 measured plan](../media/subway-ride-v174-plan-42.png) · [Seed 731 measured plan](../media/subway-ride-v174-plan-731.png)

## In-game controls and saved travel

Use the station lift or descend the two signed stair flights with **Page Down**. On the marked platform cell, **E** boards when the car berths and opens the doors. Press **E** again after the doors open at the exit platform. **Page Up** returns to the street from the stair landings. The train keeps running while the player is elsewhere. An occupied alighting cell delays disembarkation and a missed stop permits the passenger to remain aboard through the return.

The signed boarding action transfers the player to a specific train and stamps the simulation tick. A moving save retains that custody and the track cell implied by the world clock. The renderer follows the same pose, projects the moving leaf geometry and reverses the active cab at the terminal. When riding, the cutaway shows the cabin, cab, and tunnel. Passenger state presently covers the player. [Simulation and saved custody](../../crates/sandbox_world/src/rail.rs) · [Observer](../../crates/bevy_client/src/site_observation/route/rail.rs)

## Native gameplay

| Through the tunnel | Arrived at Market Street |
| --- | --- |
| ![Roof cutaway showing the standing rider, paired cab and fitted seating in the running tunnel](../media/subway-ride-v174-cabin.png) | ![The player on the signed arrival platform beside the stopped railcar](../media/subway-ride-v174-arrival.png) |

The seed 42 visit begins at a neighborhood bus stop. The player takes the scheduled bus, follows the signed 29 m transfer to Prairie Junction, uses both flights of stairs, and boards the railcar on level −2. At Market Street the doors open at a different station, and the player follows its signed stairs back to grade.

A separate Bevy process loaded the exact save made in the tunnel. Both runs produced a byte-identical save when alighting at Market Street. The final saves after the two filmed walks back to grade differed by one 15 fps frame in the clock's fractional tick. The renderer was the docked RTX 4090 using DX12.

The seed 731 replay reproduced the boarding, moving, and alighting saves and the decoded PCM soundtrack byte for byte. Of 836 raw GPU frames, 748 had different hashes. The four checked keyframes each differed at 6–14 of their 1,296,000 pixels. The 167.1-second gameplay reel preserves all 2,506 captured H.264 frames. The lossless master also preserves all 4,009,600 native game-audio samples.

The fit checks compared 912 track-envelope cells to their previous road tiles on seeds 42 and 731. The rail, station geometry, lift, bus, and clock checks passed. Four final native runs completed with the same boot session and no new hardware or display events reported by the capture guard.
