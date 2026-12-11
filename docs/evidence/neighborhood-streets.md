# How much should neighboring buildings resemble one another?

An educational generator needs two controls. One chooses which houses on a street belong to the same family. The other chooses which parts of that family a particular house inherits. The shipped Build 42.22.2 map lets us measure repetition at the street, ground-floor and first-upper-floor scales separately.

## What survives in the distributable

The Java display-map reader (`zombie.worldMap.WorldMapBinary`) reads indexed feature properties and polygon coordinates. The map contains tagged road surfaces and building outlines. The separate `IsoMetaGrid$MetaGridLoaderThread` constructs a room definition, reads its floor and rectangles, offsets their coordinates by 256 times the header cell coordinate, and assigns rooms to a building. That second record can distinguish two houses with identical outlines. Walls, doors, supported tiles and player routes require the tile payload or a live game check. Neither reader reveals the offline design process that originally produced a particular street. [Map decoder](../../tools/frontage_inventory.py) · [Interior decoder](../../tools/building_inventory.py) · [Room and building metadata API](https://projectzomboid.com/modding/zombie/iso/RoomDef.html)

We deduplicated all 9,584 tagged building outlines and 2,856 primary, secondary or tertiary road polygons on the Muldraugh display map. After joining the road surfaces, 3,591 straight, axis-aligned sides measure at least 56 tiles. For each side we cast a perpendicular ray at the middle of a building's projected frontage. We required its width to fit completely on the side and the ray to reach it before another road or building. Where multiple sides qualified, the nearest won, with a stable ordering for ties. This measures visible geometry. It does not locate legal parcels or establish which side has a door. Diagonal roads, short sides, unclassified roads and some corner buildings are outside this sample. [Street survey](../../tools/street_block_inventory.py) · [Private aggregate result](../../local/reports/reference-street-blocks-v21.json)

| Depth measured from road edge | Assigned outlines | Consecutive pairs, center spacing ≤56 tiles, disjoint projected frontages | Center spacing P10 / median / P90 | Gap between outlines P10 / median / P90 | Median road setback |
| --- | ---: | ---: | --- | --- | ---: |
| 12 tiles | 4,627 | 2,914 | 8 / 16.5 / 34.5 | 2 / 7 / 19 | 7 |
| 24 tiles | 6,185 | 4,052 | 8 / 16 / 35 | 2 / 7 / 20 | 9 |

At the 24-tile depth, only 2,475 of 9,987 complete 56-tile street-side windows contain an assigned frontage midpoint. Partial end windows are excluded from this denominator. Measured spacing between nearby buildings describes occupied frontages. Applying it continuously along every road would erase the sparse stretches in the source.

## Which parts repeat?

Of 2,917 near-neighbor pairs with two exclusively residential display labels, 1,726 have a unique qualifying interior record and a bedroom label in both buildings. The overlap must cover at least 65% of the display outline and 90% of the labeled grade interior. We checked uniqueness against all display building outlines. Members may appear in more than one pair. Each individual floor comparison removes translation, reflection and quarter turns. An equal shell means equal union of labeled indoor cells. An equal partition also requires the same individual room masks, independent of their names. [Indoor matching](../../tools/fringe_building_inventory.py) · [Floor fingerprints](../../tools/building_inventory.py)

| Measured event | Pairs | What to give the generator |
| --- | ---: | --- |
| Same grade shell | 618 / 1,726 | A street can reuse a footprint family. |
| Same grade shell, different grade partitions | 106 / 618 | Give a shared footprint more than one room arrangement. |
| Same grade partition | 512 / 1,726 | Allow actual repeated house plans. Randomizing every address independently loses this pattern. |
| Same set of occupied nonnegative levels | 1,607 / 1,726 | Heights cluster along these measured streets. Both members were grade-only above ground in 949 pairs. |
| Same first-upper partition | 313 / 666 pairs with a first upper in both | Independently represent the supported upper footprint, room masks and circulation. |
| Same grade partition, different first-upper partition | 60 / 355 pairs with the same grade partition and an upper in both | Select an upper variant after locking the grade layout and stair interface. |

The percentages describe the sampled street pairs, including tract housing and close urban frontages. They are descriptive calibration data. The fitted rules below are original choices. A room's header mask alone cannot establish whether its tiles support a person, as the packed floor and native warehouse stair study demonstrates. [Warehouse measurements and in-game test](employment-estates.md)

### Checking one pair inside the installed game

The native game provides a concrete example. Two neighboring single-storey houses on the study street have matching 9 × 11 indoor shells with 99 supported labeled floor tiles apiece. One has five room instances and one 20-tile bedroom. The other has six room instances, including separate 16- and 10-tile bedrooms. The player walked from the street into the first home, returned to the street, entered the second and visited both of its bedrooms. The capture uses the game's renderer, real room lookup and timed walking. It used an isolated research save and temporarily unlocked doors for access. The continuous 74.6-second movie covers 18 route waypoints and returns to the starting sidewalk. [Original game walk with sound](../../local/evidence/v21-original-street/neighboring-houses-walk.mp4) · [Room counts and route trace](../../local/evidence/v21-original-street/native-trace.json) · [First house](../../local/evidence/v21-original-street/03-house-a-bedroom.png) · [Second house](../../local/evidence/v21-original-street/06-house-b-north-bedroom.png)

## From a street family to a playable plan

1. Fit the public approach, street, sidewalks and blocks to the land. Check every owned tile for dry pasture, existing uses and grade, including the connection to the original road. Reserve each parcel's public path before generating its building. [Regional admission](../../crates/worldgen/src/regional/tract.rs) · [Block and parcel layout](../../crates/worldgen/src/regional/tract/site.rs)
2. Pick a residential family per block, then place each entrance inside its parcel. Independently count the building's access, footprint, grade partition and upper structure. Each successfully relocated house consumes one old dwelling, and the service building and public green use their own parcels. [Regional census](../../crates/worldgen/examples/tract_statistics.rs)
3. Build grade and upper floors in the same coordinate system. Reserve the stair approach, tread sequence, upper opening and landing. Locate permanent partitions, usable doors and fixtures, then verify the player can actually reach occupied rooms. Finish the façade and furnishings with a replaceable kit keyed to the address. [Compact house compiler](../../crates/worldgen/src/regional/fringe/compact.rs) · [Storeys and topology](../../crates/worldgen/src/storeys.rs) · [Playable state](../../crates/sandbox_world/src/storey.rs)
4. Measure repetition across actual neighboring buildings after generation. Keep a count of empty street stretches as well as close pairs. Record the seed, world version and parcel address with each native walk. A recording tests what the camera and player experience. A canonical floor fingerprint detects repetitions even if two houses use different paint or face opposite directions. [Generated frontage audit](../../crates/worldgen/examples/tract_frontages.rs)

### The v21 implementation

A seeded draw at block scale determines whether the second home reuses the first home's grade shell. Draws 0–29 request the same grade arrangement, 30–39 request a different interior in the same shell, and 40–99 retain an independently generated home. The second home uses its own entrance coordinate. The compiler accepts a shared variant only if all its grade cells still fit that parcel. Within eligible two-storey families, a second draw can alter the upper setback while retaining the stair connection. For a single-storey house the alternate can add or remove a rear room. For a two-storey house it can change the rooms around the stair hall. Fixture orientation is keyed to the house address. These thresholds are **original v21 parameters**. [Block draws and fit](../../crates/worldgen/src/regional/tract/site.rs) · [House variants](../../crates/worldgen/src/regional/fringe/compact.rs)

| Seed | Homes / two-storey homes | Distinct grade shells / structural plans | Neighbor pairs | Same shell / same grade structure | Median projected center pitch / gap |
| --- | ---: | ---: | ---: | ---: | --- |
| 42 | 34 / 20 | 22 / 25 | 17 | 10 / 9 | 23 / 8 m |
| 731 | 54 / 25 | 30 / 39 | 27 | 15 / 11 | 22 / 9 m |
| 20261117 | 30 / 14 | 22 / 24 | 15 | 7 / 6 | 21 / 9 m |

Among the 59 within-block pairs, **32 share a grade shell, 26 repeat the grade structure, and six share a shell with different walls or doors**. Twelve pairs repeat the grade structure and have an upper floor in both homes. Three of those twelve differ upstairs. Exact repeats are more frequent in this small generated cohort than in the larger reference cohort. Generated structural equality uses the grade floor-cell mask plus walls, openings and door locations. Source partition equality uses labeled indoor room masks with names removed. The source pitch distribution includes other building uses. These differences limit direct comparison. [Full distributions](../../local/evidence/tract-frontages-v21.csv) · [Physical verification](..\..\crates\worldgen\tests\regional\regional_tract.rs)

The plan plate shows two actual neighbors of settlement 993, seed 42. Their ground shells and front stair positions align. House A encloses a storage room and workshop on the right. House B opens both spaces into the hall. Upstairs, A partitions additional rooms from the hall. B's large area labeled circulation is a visible limitation of this variant. The diagram uses the same cells as collision and stair traversal, with one square per metre. [Floor plan plate](neighbor-floor-plans-v21.png) · [Drawing tool](../../tools/draw_tract_plans.py)

The 63.9-second Bevy recording visits those exact two addresses. It starts on the public road, visits a meeting room and the common green, enters B's open interior and then A's subdivided interior, climbs to A's bedroom, saves, reloads, descends and returns to the road. The player took 474 steps across 18 chunk boundaries, used six distinct doors and completed both stair transitions. Both homes are in the same two-storey family. The tour uses the actual occupied-cell and partition signatures to select them. [Native two-house walk](../../local/evidence/neighbor-pair-v21-42-survey/walkthrough.mp4) · [Room, door and save trace](../../local/evidence/neighbor-pair-v21-42-survey/tract-report.json) · [Cutaway of B](../../local/evidence/neighbor-pair-v21-42-survey/04b-tract-neighbor-ground-floor.png) · [Cutaway of A](../../local/evidence/neighbor-pair-v21-42-survey/05-tract-home-ground-floor.png)

### What these neighborhoods add to the region

The generator nominated existing road approaches near a bounded sample of eight villages, six towns, four regional centers and the metro per seed. It allowed one admitted tract per selected settlement, testing up to two links. Village 410 on seed 731 deliberately receives the surveyed v20 location as its first nomination and passes the same terrain and access checks. The other admissions come from general seeded nominations. At village 410, four 56 × 56 m blocks and the road own 13,891 m². A 192 m street connects six homes, one service building and a green to a 2,590 m existing public approach. Its 1,526 m² of new grade floor replaces six housing donors with 2,730 m² of grade floor. [Admission code](../../crates/worldgen/src/regional/tract.rs) · [Exact site census](../../local/evidence/tract-statistics-v21.csv)

The 72.3-second native village walk starts on the existing road near that junction. It covers 178 distinct metres of the new street, crosses 28 chunk boundaries, visits a meeting room, the green, a living room and an upstairs bedroom, restores the bedroom checkpoint and returns to the starting road. [Walk through village 410](../../local/evidence/village-410-v21-731-survey/walkthrough.mp4) · [Route and state trace](../../local/evidence/village-410-v21-731-survey/tract-report.json)

| Seed | Tracts / blocks | Village / town / regional / metro tracts | Homes moved | New public street | Exact net gain in developed proxy |
| --- | ---: | ---: | ---: | ---: | ---: |
| 42 | 6 / 23 | 2 / 2 / 2 / 0 | 34 | 787 m | 0.0666 km² |
| 731 | 9 / 36 | 5 / 3 / 1 / 0 | 54 | 1,235 m | 0.1062 km² |
| 20261117 | 5 / 20 | 1 / 1 / 2 / 1 | 30 | 649 m | 0.0612 km² |

Every receiving household has one explicit donor. The paired housing estimate therefore remains 5.59 M, 5.36 M and 5.22 M across versions, respectively. A separate fixed-origin 30 m census computed all 900 tile classifications in each pixel touched by a receiver or donor. Crop, forest and exposed water had zero net change across those pixels. At regional scale, the 1,024-draw-per-stratum estimates of developed proxy are 6,773 ± 612, 6,427 ± 568 and 7,483 ± 666 km² (one sampling SE per seed). The exact local gains are far smaller than that sampling error. Scaling village blocks across the whole 144,000 km² envelope would produce an implausible distribution. The next regional experiment is a connected set of district-scale neighborhoods on metropolitan and regional approaches, balancing housing, employment, open ground and public-road length per district. [Paired pixel census](../../local/evidence/land-cover-tract-pairs-v21.csv) · [Regional housing](../../local/evidence/regional-density-tract-pair-v21.csv) · [Regional land cover](../../local/evidence/land-cover-v21.csv) · [Geographic capacity analysis](employment-estates.md#how-much-room-exists-for-settlement-edge-districts)

The three additional seeds used an unchanged admission budget and unchanged family probabilities. Seed 93 admitted zero tracts after 1,488 evaluated candidates. Seeds 1729 and 8849 admitted four each, totaling 48 homes. Among their 24 within-block neighbor pairs, ten shared a shell, nine shared the grade structure, and two of the five equal-grade pairs with an upper in both differed upstairs. A sparse or empty result is a legitimate outcome for this pasture-only siting policy. [Independent frontage census](../../local/evidence/tract-frontages-held-out-v21.csv) · [Admission denominators](../../local/evidence/tract-statistics-held-out-v21.csv)

## Next implementation steps

| Work | Path to extend | Acceptance evidence |
| --- | --- | --- |
| Learn which kinds of streets repeat designs | [Local street survey](../../tools/street_block_inventory.py) | Compare adjacent pairs to nonadjacent homes matched for use, size, storey count and neighborhood density. Report denominators and uncertainty by street. This would distinguish street-level repetition from the prevalence of a common small-house type. |
| Give large open halls a domestic use | [Compact floor and fixture compiler](../../crates/worldgen/src/regional/fringe/compact.rs) | Compute circulation area per household, fit living, reading or storage zones where needed, and preserve every entrance-to-room and stair route. Record two adjacent homes in-game with the same art kit. |
| Grow a connected urban district | [Regional tract admission](../../crates/worldgen/src/regional/tract.rs) and [land-cover survey](../../crates/worldgen/examples/land_cover.rs) | Fit more than one connected street on suitable metropolitan ground. Report land consumed, replacement and added dwellings, services, employment and road length before expanding the sampler. |
| Measure fidelity at a reproducible boundary | [Reference harness](../../tools/reference_harness) and [sandbox state](../../crates/sandbox_world/src/lib.rs) | Fix inputs, seed, build and assets for each comparison. Compare tick state and serialized bytes, then decoded RGBA and PCM separately. A native walk validates reachability and presentation. Exact output requires repeatable raw comparisons at the same boundary. |

### What the current fidelity checks establish

The original street film has 956 native framebuffer reads at 1920 × 1010 and a 32 kHz, six-channel source mix. The viewing file carries stereo AAC. The two independently run seed-731 Bevy kits at village 410 traversed the same 574 steps and wrote byte-identical checkpoint files, SHA-256 `41e672a87b0101365c5bfcb2fe29a320a061d12b9f35aea0e2eefdf17b0d9985`. The Bevy films capture native frames and have no audio track. Separately, all 6,353 admitted Java/Lua compatibility vectors passed under debug and release, including detection of the deliberate mismatch. Commercial save interchange, whole-game simulation equivalence and exact original RGBA/PCM reproduction remain unverified. [Original capture protocol](../../local/evidence/v21-original-street/README.md) · [Survey kit route](../../local/evidence/village-410-v21-731-survey/tract-report.json) · [Coastal kit route](../../local/evidence/village-410-v21-731-coastal/tract-report.json) · [Debug corpus](../../local/reports/differential-debug-v21.json) · [Release corpus](../../local/reports/differential-release-v21.json)

All 193 workspace tests passed, plus the separately run exhaustive public-road check with 45,077,223 traversed tile positions across three seeds. The 1.597 km downtown drive on the same v21 renderer visited 68 chunks. It had zero uncovered views in 13,218 samples, peaked at 31 resident chunks and one queued mesh, and restored its vehicle save. These checks cover the regional projection separately from individual home visits. [Workspace checks](../../local/evidence/verify-v21-final.log) · [Exhaustive road check](../../local/evidence/full-road-v21.log) · [Native downtown report](../../local/evidence/tract-downtown-final-v21-731/road-survey.json)

## Reproduce

Run these from the research repository. The source survey reads a local copy of the map and uses Shapely 2.1. The Rust generator uses original plans and runs independently. The last command draws the plate from exported sandbox cells and requires Pillow.

The tested JAR SHA-256 is `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`. The display-map SHA-256 is `a2365f0bac67f3d05c4ce36486e99c402456fa56367465bdfba864861b1ca97b`. Two full source surveys produced the same JSON bytes. The source-video and original-map links in this document point to private local evidence. The plan plate in this directory contains only the original Rust generator's output.

```powershell
$map = '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY'
javap -p -c -classpath ../Project.Zomboid.v42.22.2/projectzomboid.jar 'zombie.iso.IsoMetaGrid$MetaGridLoaderThread'
javap -p -c -classpath ../Project.Zomboid.v42.22.2/projectzomboid.jar zombie.worldMap.WorldMapBinary
& .\local\frontage-analysis-env\Scripts\python.exe -B tools/street_block_inventory.py $map --output local/reports/reference-street-blocks-v21.json
cargo run --release --locked -p worldgen --example tract_statistics
cargo run --release --locked -p worldgen --example land_cover -- --tract-pairs
cargo run --release --locked -p worldgen --example regional_density -- --tract-pair --cells 144
cargo run --release --locked -p worldgen --example tract_frontages
cargo run --release --locked -p worldgen --example tract_frontages -- 93 1729 8849
cargo run --release --locked -p worldgen --example tract_frontages -- --floor-cells 42 > local/evidence/tract-plans-42-v21.csv
py -3 tools/draw_tract_plans.py local/evidence/tract-plans-42-v21.csv --output local/evidence/neighbor-floor-plans-v21.png
.\tools\dev.ps1 -Action TractDemo -Seed 731 -Kit survey
.\tools\dev.ps1 -Action TractPairDemo -Seed 42 -Kit survey
```
