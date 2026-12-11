# From a street enclosure to an Illinois-sized metro

The building compiler needs three kinds of evidence at different scales. The shipped map supplies examples of neighboring shells, partitions and upper floors. The compiled game exposes rules for loading those records and for constructing some runtime geometry. The Census supplies a land and housing budget large enough to test a whole metro. Each answers a different design question.

## Build the street before fitting the rooms

In Build 42.22.2, the compiled `zombie.iso.worldgen.roads.RoadNexus` creates a road edge for a neighbor. The `RoadEdge` constructor orders its two endpoints by squared distance from the coordinate origin, takes the farther endpoint's x and the other endpoint's y for the elbow, and emits two axis-aligned legs. Ties select the second argument first. On ten synthetic calls to the installed constructor, (12,8) and (44,24) joined at (44,8) in either order, with a total of 48 tile steps. The equally distant pair (3,4) and (4,3) bent at (4,4) in one order and (3,3) in the other. An axis-aligned edge retained one zero-length leg. This is evidence about the runtime road generator. The roads and indoor rooms on the shipped town map are already encoded when the game reads them. [Original probe](../../tools/reference_harness/RoadEdgeProbe.java) · [Local measurements](../../local/reports/compiled-road-edges-v22.csv) · [Map and indoor loaders](../building-generation.md)

### What the shipped streets actually enclose

On the Muldraugh display map, joining the primary, secondary and tertiary road polygons produces 660 bounded faces. Our standard screen retained 489, including 30 with zero attributed buildings. It accepts face areas of 1,200–100,000 square tiles, compactness of at least 0.24 by the Polsby–Popper measure (4π × area / perimeter²), and area of at least 70% of the convex hull. These cutoffs define a reproducible sample. They omit open-ended streets and some long, irregular blocks. Adding secondary and tertiary roads cuts large areas into smaller neighborhoods, so the road classification belongs in any reported measurement. [Source survey](../../tools/urban_block_inventory.py)

| Across the 489 measured faces | P10 | Median | P90 |
| --- | ---: | ---: | ---: |
| Area inside the road edges, square tiles | 2,684 | 7,416 | 29,969 |
| Building outlines attributed to the face | 1 | 8 | 20 |
| Fraction covered by building outlines | 1.18% | 16.04% | 37.73% |

The 4,772 attributed outlines include 3,420 residential outlines. Residential and service uses coexist in 111 of the 489 faces. We could match 4,497 outlines uniquely to packed room headers, requiring at least 65% coverage of the outline and 90% of the indoor grade area. Of the 457 faces with at least one matched building, 318 contain an upstairs room label. These distributions give a generator several independent targets: buildings per block, outline coverage, use mix, and upper-floor incidence. The indoor label alone cannot tell whether a tile supports a player. [Packed industrial storeys](employment-estates.md)

Group the same faces by the share of their area covered by building outlines. In the table, a home is a uniquely matched, exclusively residential outline with a bedroom label. Room counts are labeled ground-floor instances in those homes.

| Block coverage | Faces | Median attributed buildings per face | Homes with upstairs room labels | Ground rooms per home, P10 / median / P90 |
| --- | ---: | ---: | ---: | --- |
| Under 10% | 155 | 5 | 193 / 625 | 3 / 5 / 8 |
| 10% to under 25% | 212 | 10 | 473 / 1,439 | 3 / 5 / 8 |
| At least 25% | 122 | 7 | 432 / 527 | 3 / 5 / 18 |

The densest band actually has fewer buildings per face at the median than the middle band. More of its homes extend upstairs and its upper tail of ground-room counts is much larger. Its 527 homes have 55 distinct normalized grade shells and 72 distinct grade partitions. Across those shells, partitions and upper-floor states only **74 combinations** occurred. An original generator can choose block coverage and use mix, then choose a compatible shell, partitions and upper state together, preserving the frequencies of common combinations. [Conditional survey and definitions](../../tools/urban_density_programs.py) · [Private data and distributions](../../local/reports/urban-density-programs-v22.json)

For those 1,516 matched buildings with first-upper labels, 318,363 of 449,946 labeled first-upper cells carry a packed `solidfloor` flag. The median per-floor fraction is 95%, yet 45 whole first-upper records have no flagged cells. Across all positive levels the pass found one unresolved nonempty sprite reference. A floor flag is a structural clue. Verify stair links, obstacles and actual walking for a gameplay claim. [Packed support and threshold sensitivities](../../local/reports/reference-urban-blocks-v22.json)

The earlier native game walk through two neighboring homes falls inside the same screened road enclosure as both buildings. The enclosure measures 50,486 square tiles, contains 36 attributed buildings and has 9.91% building coverage. Its large area illustrates why a single filmed street can demonstrate doors and partitions but cannot set the target density for a whole metro. [Original game walk](../../local/evidence/v21-original-street/neighboring-houses-walk.mp4) · [Street and interior study](neighborhood-streets.md)

### What v22 builds

The original v22 Rust generator chooses two distinct places to join a real road, validates the approach at tile resolution, then fits a perimeter street and a cross street. The cross street divides the enclosure into two blocks. Near and far frontages receive homes, a side frontage receives a service building, and a second frontage opens into a common green. The compiler fits a grade plan to each home and provides an upper plan and stair connection for a two-storey home. Held-out seeds use the same nominations and geometry checks. Only nearby terrain and buildings need to be projected into Bevy. [Site selection and terrain checks](../../crates/worldgen/src/regional/urban_link.rs) · [Block, parcel and street geometry](../../crates/worldgen/src/regional/urban_link/site.rs) · [Building compiler guide](../building-generation.md)

Three study worlds each admitted one metro district and six regional districts. Together these contain **42 blocks, 94 homes, 21 service buildings and 21 greens**. Every added home has a unique former address. Five districts fitted six homes on a medium layout, while sixteen fitted four on a compact layout. Across three held-out seeds (93, 1729 and 8849), the generator admitted seven, five and seven districts respectively, all compact. This is a small playable sample of low-rise blocks. Dense apartment streets, commercial frontage and long runs of adjoining blocks need separate budgets and additional worked examples.

Using the same road-edge denominator as the shipped-map survey, the 32 compact faces measure 2,139–2,263 m² and the ten medium faces measure 6,138–6,831 m². Across all 42 faces, four fall below 10% building coverage, 32 are in the middle band, and six reach at least 25%. **All six high-coverage blocks are compact.** The medium blocks cover only 7.71–13.40% of the available land with buildings. The next specific density target is a medium block that reaches the upper band with a mix of upstairs homes, ground-level entries and public space. [Generated face census](../../crates/worldgen/examples/urban_block_statistics.rs)

| Seed | Homes moved | Net change in hard surface on affected pixels | Net change in grade footprint | Cultivated area lost |
| --- | ---: | ---: | ---: | ---: |
| 42 | 32 | +36,145 m² | −388 m² | 7,639 m² |
| 731 | 32 | +37,581 m² | +761 m² | 0 m² |
| 20261117 | 30 | +32,321 m² | −988 m² | 7,639 m² |

The land audit counts every one-metre tile of every 30 m pixel that intersects a receiving district or a vacated lot, deduplicating their union. Additional pavement is substantial even when housing stock is constant. Forest cover on the affected pixels was unchanged. The matched regional housing estimates and their sampling errors also remained identical within each seed. [Exact land comparison](../../local/evidence/urban-paired-land-v22.csv) · [Matched housing and donor census](../../local/evidence/urban-paired-housing-v22.csv)

### Walk the block in Bevy

The 96.6-second seed 42 recording enters from the public road, follows the complete 492 m perimeter, and visits a workplace, the green and a home on a different frontage. The player took 796 steps, crossed 34 chunk boundaries and opened five distinct doors. The upstairs checkpoint restored the same bedroom and door states, then the player descended and returned to the public road. Independent runs with the Survey and Coastal kits produced the same 540-byte checkpoint (SHA-256 `f4b8ad7473d52cc918f9ecdfa71b57be8ee932b5b0d2c500d2f42423d291ad8c`). The route proves that the physical circuit closes, including where it begins and ends. [Native walkthrough](../../local/evidence/urban-block-v22-42-survey/walkthrough.mp4) · [Room and street trace](../../local/evidence/urban-block-v22-42-survey/urban-block-report.json) · [Coastal trace](../../local/evidence/urban-block-v22-42-coastal/urban-block-report.json)

The held-out seed 93 yields a compact 304 m circuit. Its native 68.5-second walk includes 522 steps, 20 chunk boundaries, four doors, both stair transitions and an upstairs save/reload. Both Bevy videos are silent H.264 captures at 1440 × 900. The installed-game movie linked above supplies native reference audio. For a broader regression, seed 731's 1,597 m downtown drive crossed 68 chunks and restored its checkpoint. The full street sweep checked 45,077,223 road and bridge tiles across the three study seeds. [Compact walkthrough](../../local/evidence/urban-block-v22-93-survey/walkthrough.mp4) · [Compact trace](../../local/evidence/urban-block-v22-93-survey/urban-block-report.json) · [Downtown drive](../../local/evidence/downtown-regression-v22-731/road-survey.json) · [Road sweep](../../local/evidence/urban-full-road-v22.log)

## How much land should those streets occupy?

![Seed 42 district 156, with its two real road connections, six homes, service building, green and a ground and upper plan](urban-block-plan-v22.png)

The plate uses actual collision and room cells from one admitted metro district. At address (76610, −232407), the upper floor steps back, the stair reaches a landing beside a floor opening, and the bedroom doors meet a shared hall. Each road-edge face covers 6,138 m². They have four and three buildings with 9.55% and 10.44% grade coverage respectively. Neither reaches the reference high-coverage band. [Cell exporter](../../crates/worldgen/examples/urban_block_plate.rs) · [Plate renderer](../../tools/draw_urban_block.py)

We grouped the 2020 urban Census blocks by urban area, taking only the Illinois portion of each. We ranked the areas by housing units within Illinois. Chicago crosses the state line, so using the full two-state area would change the target. A Census tabulation block can include roads, open space or land without buildings. Its boundary serves a different purpose from a street enclosure. [Census geographic definitions and data](https://www.census.gov/programs-surveys/geography/guidance/geo-areas/urban-rural.html) · [Input file](https://www2.census.gov/geo/docs/reference/ua/2020_UA_BLOCKS.txt) · [Field definitions](https://www2.census.gov/geo/docs/reference/ua/2020_UA_BLOCKS_Descriptions.txt) · [State-part aggregation](../../tools/illinois_urban_areas.py)

| Illinois state parts | Housing units | Land, km² |
| --- | ---: | ---: |
| Chicago urban area | 3,330,235 | 5,332.27 |
| Next 16 urban areas by housing | 976,188 | 3,020.38 |
| Remaining 89 urban areas | 379,452 | 1,240.29 |
| All 106 | 4,685,875 | 9,592.93 |

Chicago's state part contains 1,149 km² of land in blocks with zero housing units. Among its 107,640 blocks with both housing and positive land, the median land area is 15,188 m² and the median count is 19 units. These are separate medians. The generated stock is already substantial. The three v21 metro cores and suburbs together yield an estimated 3.07–3.22 million dwellings **per seed**, with sampling standard errors of about 85,000–88,000, on a 1,336–1,403 km² settlement sampling frame. That is about 92–97% of Chicago's Illinois housing on 25–26% of its urban land area. The settlement frame and the Census classification differ at their boundaries. Use this comparison to find excessive concentration and missing uses, with the original core framed separately. [Calculated state parts and generated estimates](../../local/reports/illinois-urban-hierarchy-v22.json)

![Three generated metros, showing where a constant suburban housing budget could spread near existing roads](metro-land-budget-v22.png)

The planning experiment samples 16 locations per 1 km square within 65 km of each metro, on two lattices offset by 500 m. Growth proceeds from squares with at least eight metro samples, through edge-sharing squares with at least twelve dry pasture or crop samples, zero other-settlement samples and at most 15 m of relief. In the scenario below, the square center must also fall within 4 km of a sampled existing stitched road or 1 km of a sampled county road. Road samples are checked against projected dry road tiles. This is a proximity measurement. An individual parcel still needs a passable route to that road. [Rust planning frame](../../crates/worldgen/examples/metro_land_budget.rs) · [Allocation and accounting](../../tools/metro_land_budget.py)

| Seed, zero grid offset | Added gross land with a zero-crop limit | Added gross land allowing crops | Existing crop inside selected area | Remaining land shortfall | Estimated suburban units reassigned |
| --- | ---: | ---: | ---: | ---: | ---: |
| 42 | 132 km² | 3,997 km² | 3,176 km² | 0 km² | 1,946,650 |
| 731 | 37 km² | 3,973 km² | 3,003 km² | 0 km² | 1,818,890 |
| 20261117 | 5 km² | 1,892 km² | 1,535 km² | 2,037 km² | 1,501,968 |

Each square receives credit only for its non-metro samples. Eligible dry land and the retained suburban frame share the existing rounded suburban stock by largest remainder. The core keeps its stock. Crop exposure measures how much cultivated land falls in the chosen envelope, including areas that a finer plan could preserve. An offset of 500 m yields approximately 3,997, 3,973 and 1,875 km² of additional land. The ledger is an experiment on the current world geography. Only the 21 study districts above have been built through the new two-block fitter. [All 72 policy and offset comparisons](../../local/evidence/metro-land-budget-v22.json) · [Square allocations](../../local/evidence/metro-allocations-v22.csv)

### Why the third metro stops

Seed 20261117 exposes a terrain constraint worth keeping. With no road-distance limit and crops allowed, it has 7,494 eligible squares but only 1,895 connect to its metro on the zero-offset grid. The other two seeds connect about four fifths of their eligible squares. Moving the grid by 500 m leaves the third seed with 1,877 connected out of 7,526. An exact terrain re-probe distinguishes two mechanisms. Dry woodland accounts for 758 of 788 pooled noneligible cover samples in the immediate metro rim cells that fail the cover screen. The nine possible single-square links to the largest detached western component instead contain river, wetland and non-dry farm ground, with at least 29 m of relief. Investigate the existing bridge routes and finer terrain before assigning housing across this gap.

The barrier survey replayed 3,730 cell samples against the base atlas to distinguish woods, water, wetlands and non-dry agricultural ground. The coarse adjacency model does not resolve whether an existing bridge and a short side road could connect two otherwise detached components. [Barrier diagnostic](../../tools/metro_growth_barriers.py) · [Cover replay](../../crates/worldgen/examples/metro_barrier_cover.rs) · [Six seed and offset results](../../local/evidence/metro-barriers-v22.json)

### Revisiting the boundary with actual road crossings

The tile-level road survey changed the answer for seed 20261117. Five of nine possible single-square gaps contain an existing continuous drivable county-road crossing on the unshifted grid. One of four gaps does so on the shifted grid. Removing bridge tiles breaks every one of those local crossings. One unshifted route takes 1,005 one-metre steps and includes 39 bridge tiles. A separate check traced two longer routes from the actual metro center into the western component on the original grid and three on the shifted grid. Those longer routes are excluded from the local-crossing results below. [Road and bridge survey](../../crates/worldgen/examples/metro_west_crossing.rs) · [Verified endpoints and lengths](../../local/evidence/verified-west-crossings-v23.csv)

The revised ledger adds a travel connection between the two measured bank cells. Each endpoint must independently qualify for development under the original rules. Traversing a connection gives no land credit to any intervening floodplain or river cell. With crop conversion allowed, the county crossings alone increase reachable candidate squares from 1,895 to 5,396 at zero offset. The existing housing budget can occupy the target gross area in both grid phases.

![Seed 20261117, showing eligible land reached with and without the five verified local road crossings](metro-road-budget-v23.png)

| Grid offset | New land with local crossings | Crop within the selected gross extent | Credited land shortfall | Existing suburban units redistributed |
| --- | ---: | ---: | ---: | ---: |
| 0 m | 3,930.25 km² | 3,051.06 km² | 0 km² | 1,894,103 |
| 500 m | 3,930.44 km² | 3,053.69 km² | 0 km² | 1,894,382 |

Under the zero-crop policy, local crossings leave the same small addition as before (4.81 or 2.81 km²). An existing road solves a **connectivity** problem. The amount of cropland inside a Chicago-sized extent remains a separate geographic cost. The current simulation admits driving on these roads. Some county crossings lack an analytically represented deck and have large one-tile jumps in the underlying terrain. A grade-controlled road and ramp profile is still needed for a realistic drive. The allocation itself remains an estimate until its connected districts and dwellings exist at tile resolution. [Local-crossing allocations](../../local/evidence/metro-crossing-budget-local-v23.json) · [Sensitivity including metro-origin routes](../../local/evidence/metro-crossing-budget-all-v23.json)

## What room segmentation changes for audio

The compiled `ParameterRoomSize.calculateCurrentValue` queries the first listener. A defined room supplies its recorded area. With no room definition, an indoor square supplies its room size. With neither, the result is zero. The audio engine receives this numeric input independently of the selected artwork. Running a five-case probe against the installed `RoomDef` gave another detail: calculating bounds for two partly overlapping rectangles reported 18, while their geometric union covered 14 cells. Two coincident 3 × 3 rectangles reported 18, with only nine distinct occupied cells. [Probe](../../tools/reference_harness/RoomAreaProbe.java) · [Synthetic results](../../local/reports/compiled-room-areas-v22.csv) · [Local parameter disassembly](../../local/reports/ParameterRoomSize-v22.javap)

Across 4,065 Muldraugh headers, all 85,604 nonempty indoor room instances had the same summed and union area, including all 30,601 assembled from more than one rectangle. The overlap behavior is a compatibility detail for synthetic inputs. Grade and upper physical support still need to be resolved from the tile payload. Partition choices change the plan and a measured input to sound. The captured waveform also depends on sound events, assets and mixer state. [Room-area survey](../../tools/room_area_inventory.py) · [Counts by label](../../local/reports/room-area-inventory-v22.json)

| Use | Shipped labeled rooms, count / median square tiles | v22 study homes, connected room zones / median m² |
| --- | ---: | ---: |
| Bathroom | 16,135 / 6 | 152 / 6 |
| Bedroom | 11,373 / 15 | 233 / 15 |
| Kitchen | 7,725 / 21 | 94 / 18.5 |
| Living room | 11,164 / 29 | 94 / 20 |

The native sample is all building uses in the shipped headers. The generated sample is the 94 relocated homes only. It measures connected walkable cells of the same room role on each storey, excluding doors and walls. The agreement for bedrooms and baths and the smaller generated living spaces suggest testing **household type and living-room size together** before changing the width of every residential shell. [Generated room component census](../../local/evidence/urban-room-areas-v22.csv)

## Implementation order

1. Calibrate the street enclosure, occupied frontage, frontage use mix and number of upper floors against the shipped map. Keep the physical road width in the measurement definition. Fit site boundaries, sidewalks and entrances before selecting a building program.
2. Budget a district's dwellings, jobs and public land before choosing buildings. Subdivide frontage into addresses, reserve through routes and service access, then spend units on single homes, stacked flats or apartment cores. Carry every reassigned dwelling into an auditable donor ledger.
3. Fit the building-local program. Houses can share a shell while varying grade partitions and upper setbacks. A shop with an upstairs flat needs separate customer and residential access. A tall industrial bay needs supported gallery tiles and an open void. Preserve the route across the parcel, all occupied storeys and stream boundaries. [Residential evidence](neighborhood-streets.md) · [Shop/flat evidence](mixed-use-shops.md) · [Industrial evidence](employment-estates.md)
4. Admit connected districts across adjacent planning squares using the physical road graph, terrain and proposed land budget. Measure how much protected land and cropland remain, how often district edges join, and how many units actually moved. A city-scale capacity estimate becomes a playable result only when these addresses, routes and associated saved changes exist in the world.
5. Compare native captures, simulation traces and save records independently. Record the same visit with two art kits, checkpoint upstairs, reload, walk out by a second frontage, and verify the exact simulation state. Test reference save bytes, pixels and audio against declared reference fixtures with pinned conditions. A byte-stable sandbox checkpoint establishes only the sandbox round trip.

## Reproduce the measurements

Run from the repository root. The original district, floor plate and synthetic tests run without an installed game. The optional Census survey uses the national block file linked above, SHA-256 `d77ba1f181557a66bdce4e666ec1fe46c32a34fc829b6ca897abf1d1e0a21325`. The command-line Census and allocation scripts require only Python's standard library. The plates use Matplotlib, NumPy and Pillow.

```powershell
.\tools\dev.ps1 -Action UrbanBlockDemo -Seed 42 -Kit survey -RecordVideo local/evidence/urban-block-42-survey/walkthrough.mp4
cargo run --release --locked -p worldgen --example urban_block_plate -- 42 > local/evidence/urban-block-plate-v22.csv
cargo run --release --locked -p worldgen --example urban_block_plate -- --room-areas > local/evidence/urban-room-areas-v22.csv
py -3 tools/draw_urban_block.py local/evidence/urban-block-plate-v22.csv docs/evidence/urban-block-plan-v22.png
cargo run --release --locked -p worldgen --example regional_density -- --tract-pair --cells 144 42 731 20261117 > local/evidence/regional-density-tract-pair-v21.csv
cargo run --release --locked -p worldgen --example metro_land_budget > local/evidence/metro-land-frame-v22.csv
py -3 tools/illinois_urban_areas.py local/reference/illinois-urban-2020/us-urban-blocks.txt --v21-density local/evidence/regional-density-tract-pair-v21.csv --output local/reports/illinois-urban-hierarchy-v22.json
py -3 tools/metro_land_budget.py local/evidence/metro-land-frame-v22.csv local/evidence/regional-density-tract-pair-v21.csv local/reports/illinois-urban-hierarchy-v22.json --output local/evidence/metro-land-budget-v22.json --allocation local/evidence/metro-allocations-v22.csv
py -3 tools/plot_metro_budget.py local/evidence/metro-allocations-v22.csv local/evidence/metro-land-budget-v22.json docs/evidence/metro-land-budget-v22.png
cargo run --release --locked -p worldgen --example metro_west_crossing -- local/evidence/metro-land-frame-v22.csv 20261117 --edges local/evidence/verified-west-crossings-v23.csv
py -3 tools/metro_land_budget.py local/evidence/metro-land-frame-v22.csv local/evidence/regional-density-tract-pair-v21.csv local/reports/illinois-urban-hierarchy-v22.json --crossings local/evidence/verified-west-crossings-v23.csv --crossing-mode local --output local/evidence/metro-crossing-budget-local-v23.json --allocation local/evidence/metro-crossing-allocations-local-v23.csv
py -3 -m unittest discover -s tools -p test_metro_land_budget.py
```

For private reference measurements, point `$map` at the installed `media/maps/Muldraugh, KY`. The geometry survey needs Shapely 2.1 or later. The room-area scan needs only the standard library. On a fresh checkout create the output directories before redirecting.

```powershell
uv run --with 'shapely>=2.1,<3' python tools/urban_density_programs.py $map --fingerprints --generated-plate local/evidence/urban-block-plate-v22.csv --output local/reports/urban-density-programs-v22.json
py -3 tools/room_area_inventory.py $map --output local/reports/room-area-inventory-v22.json
```
