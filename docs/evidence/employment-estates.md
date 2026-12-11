# Employment sites, yards and warehouse mezzanines

Version 20 fits three detached workplaces around a shared service yard on an existing county road. The warehouse can carry an inset mezzanine with stairs, storage and a staff room. The second building can be a fabrication shop or a small single-room shed. The office has its own public entrance. The prototype exercises building ownership, room subdivision and floor support across a whole site. [Building-generation plan](../building-generation.md) · [World generator](../../crates/worldgen/src/regional/estate.rs) · [Plot and building geometry](../../crates/worldgen/src/regional/estate/site.rs)

## What the compiled game contributes

The local Java loader creates named rooms from rectangle unions at signed levels and attaches them to buildings. We joined industrial display outlines to grade-level room unions from the 4,065 paired header and lot files. A pair had to be unique in both directions, cover at least 65% of the display outline and cover at least 90% of the indoor union. We grouped industrial outlines transitively within 50 tiles and selected the groups containing a strictly matched building with at least one of six exact case-folded workplace labels. The full label list, cohort counts and unmatched outlines are in the audit. [Reader and matching rules](../../tools/employment_building_inventory.py) · [Private aggregate report](../../local/reports/reference-employment-buildings-v20.json)

| Measured property | All 198 multi-outline industrial groups | 45 groups with a workplace label |
| --- | ---: | ---: |
| Industrial outlines / matched indoor records | 773 / 724 | 292 / 284 |
| Median outlines per group | 3 | 4 |
| Median short / long side of the minimum-area rectangle | 18.42 / 55.93 tiles | 41.94 / 76.58 tiles |
| Median union of building outlines | 179 tiles² | 963 tiles² |
| Median distance to closest outline, one observation per outline | 10 tiles | 8 tiles |
| Distinct combinations of room labels, signed floors and counts | 190 | 145 |

Small garages, barns and even train-car records appear in the broad industrial category. The narrower match also retains the companions of each workplace. A group's outer rectangle describes the spread of outlines. It includes the space between them and supplies no parcel or pavement boundary.

**The distinction between a room and a floor matters most in a large hall.** In the workplace cohort, 61 of 65 buildings exceeding 400 indoor grade tiles² have a labeled first upper level. Those 61 first-upper records contain 57,239 labeled cells but only 14,610 cells with a packed `solidfloor` sprite. The median floor has 17% flagged coverage. Thirty-one have less than 20% and only four reach 80%. The audit resolves the game's legacy sprite names through its Java `IsoChunk.Fix2x` and reads the ordered definitions. The workplace scan resolved all nonempty sprite references across 80,108 distinct labeled upper cells. Walls, stairs and dynamic support can affect particular cells. [Packed floor evidence](../../local/reports/reference-employment-buildings-v20.json) · [Java resolver](../../tools/mixed_use_tile_names.java)

In one original warehouse the packed data and the running game agree on **444 supported warehouse tiles at ground, 66 on level 1 and 12 on level 2**. Its headers label 444, 461 and 15 warehouse tiles respectively. The player stood on the first-upper gallery above the work bay, climbed the second flight to the small top landing, then returned to the original square. The two recorded passes each logged 76 position observations. [Original-game walkthrough with sound](../../local/evidence/v20-original-warehouse/warehouse-walk.mp4) · [Gallery](../../local/evidence/v20-original-warehouse/04-upper-gallery.png) · [Runtime square counts and raw capture](../../local/evidence/v20-original-warehouse/README.md)

## Site fitting and building segmentation

1. Enumerate degree-three-or-higher county nodes and assign them to the nearest settlement's radial boundary. Exclude nodes inside settlements and beyond the 12 km limit. Within each of the 0–3, 3–6 and 6–12 km bands, sort by a deterministic seed rank and evaluate the first 144. The separate stitched-backbone inventory contains degree-three-or-higher ties at settlement centers. All 109, 114 and 107 such ties on the three seeds fall inside settlements. Intersections of arbitrary crossing road vectors are outside that count. [Candidate and fit implementation](../../crates/worldgen/src/regional/estate.rs)
2. Verify actual road tiles on the approach and at least three usable legs. Try at most two incident legs and both shoulders, about 92–136 m from the junction. Every owned tile must have dry usable land, remain clear of existing sites and roads, and keep the site within five metres of elevation range. Woodland is excluded and cultivated land is capped at 15% of the owned mask. Record a single terminal rejection for each rejected junction. Keep disjoint fits and activate at most 24 per band, a pilot frequency. [Fit accounting](../../local/evidence/estate-capacity-v20.csv)
3. Reserve the common approach, loading yard, parking rows and the office walk before fitting three independent grade plans. The warehouse has separate personnel and loading doors and a gated store. The second plot can contain a small storage shed or a larger work bay and stockroom. The office has circulation, meeting, staff and bathroom cells. A warehouse may add an inset upper deck with three tread openings, a supported landing and rooms behind operable doors. A yard, a roof, a level and an occupied room each have their own geometry. [Workplace plans](../../crates/worldgen/src/regional/estate/site.rs) · [Mezzanine and stair](../../crates/worldgen/src/regional/estate/site/mezzanine.rs)
4. Test each personnel entrance from the public road using only the connected paving and yard while all buildings are closed. Then test every clear room cell from the building entrance with fixtures solid and doors open. For every address, inventory the room components, floor count, supported upper structure and distance to the closest detached outline. Separately exercise the real simulation, doors, stairs, chunk streaming and save/reload. [Independent census](../../crates/worldgen/examples/estate_capacity.rs) · [Regional tests](..\..\crates\worldgen\tests\regional\regional_estate.rs) · [Mezzanine save test](..\..\crates\sandbox_world\tests\save\estate_mezzanine_save.rs)

## What the pilot adds at regional scale

| Seed | County junctions in the three bands | Fitted near / middle / outer, of 144 tested each | Activated sites | Buildings / mezzanines / small sheds | Exact developed proxy gain | Added hard surface |
| --- | ---: | --- | ---: | --- | ---: | ---: |
| 42 | 46,935 | 27 / 36 / 29 | 72 | 216 / 47 / 32 | 0.4752 km² | 0.197863 km² |
| 731 | 47,349 | 36 / 33 / 24 | 72 | 216 / 40 / 23 | 0.5139 km² | 0.202865 km² |
| 20261117 | 47,086 | 38 / 44 / 30 | 72 | 216 / 48 / 26 | 0.4653 km² | 0.199729 km² |

All 297 successful fits in the bounded audit were disjoint. Of those, 216 became sites with 648 buildings and 135 mezzanines across the three independent worlds. Among warehouses with a mezzanine, the median upper structural area is 36–38% of their **grade shell** depending on seed. The source's 17% uses **labeled upper room area** as its denominator. The generated outlines have a median nearest-neighbor edge gap of 9 m on every seed. The pilot's three-building roster and limited programs give it less variety than the shipped map. [Per-building measurements](../../local/evidence/estate-buildings-v20.csv)

The paired land-cover census visits all 900 one-metre tiles in both versions for each 30 m pixel touched by an estate. The fixed regional grid yields 722, 756 and 727 unique pixels across the respective seeds. Managed lawn increased by 0.106394, 0.105506 and 0.105237 km². Cultivated ground decreased by 50, 937 and 960 m². No public-road, forest or exposed-water area changed in those pixels. The developed proxy includes mixed pixels that cross a hard-surface threshold and lower-intensity pixels with sufficient dry grass and built context. This accounts for its gain exceeding the added hard surface. The exact proxy totals depend on grid alignment. [Paired census and transitions](../../local/evidence/land-cover-estate-pairs-v20.csv) · [Classification](../../crates/worldgen/examples/land_cover.rs)

With the same 144 housing windows per stratum as v19, the estimated regional dwellings remain 5,593,347, 5,362,089 and 5,217,554. Each seed adds exactly 216 workplaces to its building estimate. The new ten-stratum land-cover survey has sampling errors of hundreds of km², much larger than one pilot's effect. The paired census isolates that effect. [Matched housing estimator](../../local/evidence/regional-density-final-v20.csv) · [Statewide land-cover estimator](../../local/evidence/land-cover-v20.csv)

The release road audit traversed all 436 regional links per seed, totaling 45,077,223 road or bridge tile visits. A native downtown drive on seed 731 covered 1.597 km and 68 chunks, with no uncovered views across 13,260 frames. The p95 frame interval was 9.611 ms and p95 streaming build time was 3.326 ms. The vehicle save round-tripped. This measures the established downtown drive separately from the new on-foot estate visit. [All-link release audit](../../local/evidence/full-road-v20.log) · [Native downtown drive](../../local/evidence/estate-downtown-v20-731/road-survey.json)

The independent compatibility runner replayed all 6,353 previously captured Java/Lua vectors under debug and release. Both passed without mismatches or setup errors and detected the deliberately corrupted case. These checks cover their recorded method boundaries. Exact whole-game state, commercial save interchange, rendered RGBA and PCM equivalence remain open. [Debug comparison](../../local/reports/differential-debug-v20.json) · [Release comparison](../../local/reports/differential-release-v20.json) · [Original capture variability](reference-repeatability.md)

## Walk through the generated buildings

Both native Bevy tours start at a county junction, follow the public road to the drive, cross the parking area and use independent entrances in three detached workplaces. The player checks the warehouse stockroom while it is closed, opens it, climbs the mezzanine stair, visits staff space, descends, and enters the workshop and office. The simulation saves and reloads inside the office and returns the player to the initial junction. The movies capture the native offscreen camera and contain no audio track.

| Site | Walk and gates | Local capture |
| --- | --- | --- |
| Seed 42, Coastal kit, 75 × 70 m site in the 0–3 km band | 724 cardinal steps, two stair transitions, seven independently opened doors | [Walkthrough](../../local/evidence/estate-v20-42-coastal/walkthrough.mp4), [upper deck](../../local/evidence/estate-v20-42-coastal/04-estate-warehouse-mezzanine.png), [route and state](../../local/evidence/estate-v20-42-coastal/estate-report.json) |
| Seed 731, Survey kit, 67 × 66 m site in the 6–12 km band | 624 cardinal steps, two stair transitions, seven independently opened doors | [Walkthrough](../../local/evidence/estate-v20-731-survey/walkthrough.mp4), [yard and entrances](../../local/evidence/estate-v20-731-survey/07-estate-independent-entrances.png), [route and state](../../local/evidence/estate-v20-731-survey/estate-report.json) |

Repeating seed 42 in the Survey kit produced the same 627-byte checkpoint and the same route. The upper slab follows the generated floor mask. Ground-floor steel supports sit on the existing partition walls, so the cutaway leaves the work aisles visible and traversable. The final recordings run for 98.9 s and 87.9 s respectively at 1440 × 900 and 15 fps. Both decoded in full. Workspace formatting, strict Clippy, 189 workspace tests and ten focused survey tests passed. [Alternate-kit run](../../local/evidence/estate-v20-42-survey/estate-report.json) · [Estate rendering](../../crates/bevy_client/src/assembly_view/estate.rs) · [Native route](../../crates/bevy_client/src/estate_demo.rs) · [Workspace checks](../../local/evidence/verify-v20.log) · [Survey tests](../../local/evidence/verify-estate-examples-v20.log)

## How much room exists for settlement-edge districts?

At 11% of the modeled 144,000 km² envelope, the illustrative target is 15,840 km² of developed cover. The prior v19 land-cover estimates leave a gap of 8,481–9,202 km². The new v20 sample gives 6,513–6,651 km² developed with standard errors of roughly 580–600 km² per seed. Comparing different sample frames can move a statewide estimate by more than the effect of all 72 employment sites. The paired experiment above measures the actual change. [Current land-cover estimates](../../local/evidence/land-cover-v20.csv) · [Regional comparison and definitions](../EXEC_PLAN.md#version-15-regional-calibration)

First measure the geographic limit. Expand the radii of all 420 settlement discs, union overlaps, clip to the region and subtract the original union. A 1.5 km collar adds only 6,970–7,112 km² across three seeds, even counting water, roads and farmland. A 3 km collar adds 19,489–19,769 km². Filling it with the current settlement mix would imply about 8.55–9.10 million *additional* dwellings, versus the 5.22–5.59 million already modeled. Housing demand, road length and developed area therefore need separate budgets. [Radial area, error bounds and density assumptions](../../local/evidence/radial-collar-union-v20.json)

Spatial concentration matters too. In Illinois the largest concentration of developed land is in the northeast around Chicago. In the procedural region, the 3 km collar around the single metro and 16 regional centers contributes only 1,905–1,965 km². A uniform collar assigns more than half of its gross area to the 295 villages when tiers are added from largest to smallest. Developing that area evenly would produce a different settlement pattern. The village pilot tests block fitting. Metropolitan land demand needs its own spatial calibration. [USGS Illinois land cover, figure 5](https://pubs.usgs.gov/publication/sir20235064B/full) · [Tier breakdown](../../local/evidence/radial-collar-union-v20.json)

Next measure access and contiguous ground. A 120 m grid extends 1.2 km on either side of existing settlement edges. The program samples actual projected roads along stitched links and accepted county joins. It tests a dry approach within 300 m, samples land cover and grade in the candidate square, and joins four-neighbor squares belonging to the same settlement. Two grid alignments on each of three seeds provide a sensitivity check. The road inventory is restricted to those corridors, and the sparse terrain probes can miss small obstacles.

| Area measured separately on each seed and grid alignment | Range |
| --- | ---: |
| Whole inner and outer edge band | 6,875–7,089 km² |
| Accessible candidate ground with cropland protected | 254–269 km² |
| Protected-crop candidates in contiguous patches of at least 25 ha | 115–135 km² |
| Protected-crop candidates in contiguous patches of at least 100 ha | 10–29 km² |
| Accessible candidate ground if crop conversion is allowed | 733–769 km² |

Village 410 on seed 731 is a repeatable candidate. Its largest crop-protected patch covers 1.76–1.92 km² across the two alignments. The next layout should grow blocks outward from a real public entrance, preserve the existing route, and fit housing, workplaces and maintained grounds on eligible parcels. Pair the changed 30 m pixels against v20, count the dwellings placed or relocated, and record any new public centerline. This tests the scale at which the playable building families can form a connected neighborhood. A genuinely statewide change also needs district siting beyond this narrow edge band. [Survey code](../../crates/worldgen/examples/settlement_edge_capacity.rs) · [Three-seed survey and witness coordinates](../../local/evidence/settlement-edge-capacity-v20.csv)

We checked this particular candidate at one-metre resolution. Four 56 × 56 m blocks plus a 7 m access street fit in a connected 13,891 m² footprint. Every owned cell is dry pasture, elevations range from 175 to 176 m, and the existing route from the village center to the road connection spans 2,587 cardinal steps. The baseline has 24 unclassified and two low-intensity pixels across the 26 touched pixels. These are proposed block envelopes. V20 still renders the pasture, and the proposal contributes zero to the reported v20 building, housing and land-cover gains. [Exact fit and coordinates](../../local/evidence/settlement-edge-fit-v20.md) · [Reproducible one-metre checks](../../crates/worldgen/examples/settlement_edge_fit.rs)

## Reproduce

The reference audit uses a local Python environment with Shapely, a JDK compiler and the game's bundled Java runtime. The Bevy runs and Rust inventories use the original sandbox assets.

```powershell
$media = '../Project.Zomboid.v42.22.2/media'
& .\local\frontage-analysis-env\Scripts\python.exe -B tools/employment_building_inventory.py (Join-Path $media 'maps/Muldraugh, KY') --tile-definitions (Join-Path $media 'tile_definitions')
cargo run --locked --release -p worldgen --example estate_capacity
cargo run --locked --release -p worldgen --example estate_capacity -- --buildings
cargo run --locked --release -p worldgen --example land_cover -- --estate-pairs
cargo run --locked --release -p worldgen --example regional_density -- --cells 144
cargo run --locked --release -p worldgen --example land_cover -- --samples 1024
cargo run --locked --release -p worldgen --example settlement_edge_capacity
cargo run --locked --release -p worldgen --example settlement_edge_fit
.\tools\dev.ps1 -Action EstateDemo -Seed 42 -Kit coastal -RecordVideo local/evidence/estate-42.mp4
.\tools\dev.ps1 -Action Verify
```
