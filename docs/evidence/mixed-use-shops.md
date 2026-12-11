# Shops with dwellings above

Version 19 gives a two-storey shop three choices that a player can discover on foot. Its sales floor can have one, two or three connected departments. The resident can enter from the front sidewalk or walk along the side of the building to a different door and stair. A bookseller, grocer and clothing shop use different amounts of floor space for stock, even when they occupy identical shells. One seed and a parcel address determine the plan. Changing the art kit preserves its doors, aisle collision and saved state.

## What the installed build actually stores

The 42.22.2 Muldraugh map contains 9,545 building records across 4,065 paired cell headers and payloads. We selected exact named sales rooms on the ground floor and required a sleeping room, kitchen and bathroom together on at least one positive level in the same building. This yields 65 records out of 391 with a recognized ground-floor sales label. Another 46 qualify under food-service labels. Nineteen satisfy both conditions. These labels support studying mixed-use buildings. Shared addresses and room labels alone do not identify leases or dwelling counts. [Map and definitions audit](../../tools/mixed_use_inventory.py)

Of the 65 retail records, 42 have two above-ground labeled storeys, 15 have three and eight have four or more. Their 153 ground-floor sales rooms have areas of 4, 49 and 131.8 tiles² at p10, median and p90. Some tiny records are entrance bays or subdivisions of a larger shop. The median union of all ground rooms is 294 tiles² per building. Measuring the whole building as one sales room would give the generator a misleading target. [Floor and room distributions](../../local/reports/reference-mixed-use-v19.json)

**Doors.** The audit resolves packed tile names using the installed Java `IsoChunk.Fix2x` method and the ordered tile definitions. It then pairs a north or west swing-door edge with the labeled floor cell on either side. This matters in the commercial sample. Legacy name conversion changed the ordinary-door classification of 96 sprite references. Of 211,628 requested tile stacks across the combined cohorts, two nonempty sprite references remained unresolved. We found 4,444 unambiguous attributed ordinary door edges. This excludes several other kinds of opening. [Java resolver](../../tools/mixed_use_tile_names.java), [door and stair census](../../local/reports/reference-mixed-use-v19.json)

**Stairs.** A complete flight has three aligned tread tiles and a solid landing on the next signed level. Of 65 retail records, 59 have a grade exterior swing door straight into a sales room. In 39, a different exterior door leads to the same named circulation room that contains the solid lower approach to a stair. Restricting the cohort to the 57 buildings with two or three above-ground storeys leaves 34 with that pair of entrances. Eight of the 34 also have a direct internal door between a retail and circulation room. Seven of the 57 have an exterior sales door whose exact sales room also contains a lower stair approach. These observations distinguish several plausible access patterns. Only the runtime walk below establishes a specific usable route. [Access measurements](../../local/reports/reference-mixed-use-v19.json)

**Furnishings.** `CellLoader` constructs tile objects, and `IsoObject.createContainersFromSpriteProperties` reads their container type. A counted fixture tile carries a floor-level sprite with both a solid flag and a recognized container or table/counter surface flag. Overhead storage, tabletop objects and cash registers are excluded from that broader measure. A narrower measure counts explicit merchandise fixtures such as bookshelves or clothing racks. The study located all 10,770 selected sale and stock tile stacks. Continuous shelf or rack runs measured two, three and four tiles at p10, median and p90. Of 357 straight cross-sections between runs in 61 rooms, the corresponding clear widths were one, one and two tiles. A cross-section alone cannot establish a continuous aisle. [Fixture classifier](../../tools/mixed_use_furnishings.py), [room-level fixture measurements](../../local/reports/reference-mixed-use-fixtures-v19.json)

## How the Bevy compiler uses the measurements

1. **Choose the address and street access.** Keep the district's existing two-storey shop and its public entrance. Half the eligible addresses draw a side-passage candidate using the seed. It needs at least 10 tiles of width and 15 of depth, clearance beside the building, and a usable route from the public sidewalk to the residential threshold. The stair and entry move to suit this access. A separate front-lobby entrance serves other fitted shops. Both alternatives keep customers outside the upstairs dwelling until they leave the shop, enter through the resident door, climb and open the unit door. [Parcel fit](../../crates/worldgen/src/district/mixed_use.rs), [regional approach validation](../../crates/worldgen/src/regional.rs)
2. **Partition before furnishing.** Reserve the private stair, the stockroom and its gated approach. In the sales area, test the available width and depth. A candidate of at least 80 interior sales tiles and seven usable rows can take two departments. At least 140 tiles and 11 rows can take three. Place real walls and doors between departments. Preserve clear rows beside those openings. Smaller shops use one sales room. These thresholds are original implementation choices informed by the measured room sizes. [Sales partitions and fixtures](../../crates/worldgen/src/district/mixed_use.rs)
3. **Choose a business and fit its fixtures.** Booksellers and grocers use denser back-to-back runs with narrow aisles. Clothing shops leave wider gaps around garment rails and folded displays. Segment runs at four occupied cells and reserve transverse routes to the stockroom. Generate the walk-blocking prop slots from the same function used to answer tile collision queries. The rendering kit dresses those slots with original shelves, books, produce, clothing, counters and cartons. The public Rust implementation uses no shipped sprites or authored map geometry. [Fixture geometry and collision](../../crates/worldgen/src/district/mixed_use.rs), [replaceable merchandise rendering](../../crates/bevy_client/src/assembly_view/shop_merchandise.rs)
4. **Test what each entrance reaches.** With every internal door open and fixtures solid, the shop and dwelling routes remain disjoint inside the shell. With the stock gate closed every clear sales cell remains reachable and storage stays closed. With the private apartment door closed its rooms stay inaccessible. Opening it admits the resident to the kitchen, living room, bedroom and bath. Side-entry flats give the upper lobby its own kitchen and living-room branches. A staircase requires a supported landing and open tread space upstairs. [Physical route census](../../crates/worldgen/examples/district_inventory/shops.rs), [regional regression](..\..\crates\worldgen\tests\regional\regional_shop.rs), [save interchange across sandbox versions](..\..\crates\sandbox_world\tests\save\shop_access_save.rs)

## What changed over 144 district windows

The paired survey counts every shop entrance in each of 144 fixed, 400 × 400 m windows on seeds 42, 731 and 20261117. It covers metro core, metro suburb, regional center, town center, village center and countryside. The windows contain 3,874 shops. Of these, 3,109 had an upstairs dwelling in v18 and retain it in v19. The 765 other shops remain in the denominator. The fitted buildings total 56,749 m of built shopfront, equivalent to 5.48 upstairs units per 100 m of occupied façade. This measure excludes street gaps and other building types. [Per-address paired census](../../local/evidence/shop-pairs-final-v19.csv)

| Fitted shops in identical windows | v18 | v19 |
| --- | ---: | ---: |
| Shops with one / two / three sales departments | 3,109 / 0 / 0 | 242 / 1,552 / 1,315 |
| Sales room area p10 / median / p90 at one metre per tile | 81 / 144 / 272.6 m² | 40 / 56 / 90 m² |
| Distinct room-and-door graphs after removing rotation and dimensions | 1 | 6 |
| Distinct typed partitions / shell masks under the same symmetry rules | 2,654 / 165 | 2,719 / 165 |
| Nearest consecutive same-frontage pairs within 32 m sharing an access graph | 824 / 824 | 227 / 824 |

Of 1,589 addresses selected for a side passage, 1,254 fit and 335 retained the front lobby. In total, 1,855 fitted shops have a front residential entrance. At one village address its door opens onto an existing road. Finding a usable approach there required walking six road cells from the pavement. The census verifies the route to each of the 3,109 units. All retain their building footprint and one upstairs unit. The v19 median sales-room size is close to the reference median of 49 tiles². The reference has more very small and very large rooms. Three-storey shops and buildings with internally linked commercial and shared residential circulation remain distinct future programs.

| Business | Reference buildings | Median solid merchandise fixture share in largest sales room | Median broader tagged fixture share in the same reference sample | Generated buildings | Median generated solid fixture share in largest sales room |
| --- | ---: | ---: | ---: | ---: | ---: |
| Books | 8 | 28.70% | 31.86% | 1,073 | 30.77% |
| Clothing | 18 | 9.92% | 13.55% | 1,033 | 12.50% |
| Groceries | 6 | 27.41% | 29.00% | 1,003 | 29.17% |

The broader stock/service-room reference median is 28.17% across 42 rooms. The sandbox median is 27.59%. Every generated fixture occupies a solid cell. The reference measure requires identifiable packed properties and the specialty samples are small. These are calibration comparisons. [Reference fixtures](../../local/reports/reference-mixed-use-fixtures-v19.json), [generated rooms and fixtures](../../local/evidence/shop-pairs-final-v19.csv)

## Native in-game evidence

The original 42.22.2 game ran its shipped Muldraugh map in an isolated Sandbox save. The player opened the bookstore, entered, left and closed the door. A 24-cell outdoor walk led to a separate hall door. The player then traversed three stair treads, reached the upper landing, crossed the kitchen and entered the living room. The return trip descended the same flight. The trace recorded 86 observed cell changes and six ordinary door toggles, with zero forced unlocks or post-spawn teleports. The five images are unedited native screenshots. [Original-game evidence and controls](../../local/evidence/v19-original-shop/README.md), [bookstore](../../local/evidence/v19-original-shop/02-bookstore-interior.png), [upstairs dwelling](../../local/evidence/v19-original-shop/05-dwelling-interior.png)

The Bevy walks use the compiled stores, normal collision, operable department doors and the sandbox save writer. Each player visits retail and storage, leaves by the shop door, then approaches the residential entrance along the public way. Upstairs, the player visits the kitchen and living room, saves, reloads, descends and walks the entrance path in reverse. The videos contain native frames at 1440 × 900 and 15 fps without an audio track.

| Bevy site and visual kit | Walk / upstairs steps | Restored save | Capture |
| --- | ---: | ---: | --- |
| Bookseller, seed 1729, side stair, Survey | 80 / 28 | 686 bytes | [24.4 s video](../../local/evidence/shop-books-v19-1729/walkthrough.mp4), [sales floor](../../local/evidence/shop-books-v19-1729/02-shop-sales-floor.png), [shopfront and side door](../../local/evidence/shop-books-v19-1729/04-residential-approach.png) |
| Grocer, seed 42, front stair, Survey | 88 / 38 | 587 bytes | [24.6 s video](../../local/evidence/shop-groceries-v19-42/walkthrough.mp4), [produce and aisles](../../local/evidence/shop-groceries-v19-42/02-shop-sales-floor.png) |
| Clothing shop, seed 731, front stair, Survey | 105 / 44 | 638 bytes | [26.6 s video](../../local/evidence/shop-street-v19-front-731-survey/walkthrough.mp4) |
| Clothing shop, seed 731, side stair, Survey and Coastal | 83 / 32 in each | 735 bytes in each | [25.1 s Survey video](../../local/evidence/shop-street-v19-side-731-survey/walkthrough.mp4), [Coastal route and save report](../../local/evidence/shop-street-v19-side-731-coastal/housing-survey.json) |

The two seed-731 shopfronts are on the same frontage line, 30 m apart. The side-stair shop produced identical save files under both visual kits. A surrounding tower originally hid its residential entrance from the sidewalk. The close on-foot camera now cuts upper foreground layers when they conceal a nearby usable shop threshold, restores them on departure, and retains the subject building's façade. A small set of lights anchors to the occupied shop floor or dwelling rooms so interior furnishings remain visible in a tower's shadow. [Threshold visibility](../../crates/bevy_client/src/room_probes.rs), [room lighting](../../crates/bevy_client/src/shop_lighting.rs), [native route and state assertions](../../crates/bevy_client/src/housing_demo/shop_access.rs)

The final native downtown drive covered 1.597 km and 68 chunks on the recorded Radeon 8060S Vulkan adapter. It had zero uncovered views in 13,155 sampled frames, a peak of 31 resident chunks and no mesh backlog. The p95 native frame interval was 9.755 ms and p95 streaming build time was 3.002 ms. The vehicle save round-tripped. Formatting, strict Clippy and 185 workspace tests passed. The normally ignored exhaustive road test also passed in release, traversing a total of 45,077,223 positions across three seeds, with 436 public links per seed. [Downtown drive](../../local/evidence/shop-downtown-final-v19-731/road-survey.json), [exhaustive road test](../../local/evidence/full-road-v19.log), [workspace verification](../../local/evidence/verify-v19.log)

## Regional scale and remaining fidelity

The state-sized area stays at 144,000 km². Repeating the regional dwelling estimator at 144 cells per stratum and the land-cover estimator at 1,024 pixels per stratum gives the same 195 and 481 result rows respectively as v18, apart from the generator version. More rooms and stock within an existing shop improve the street a player can explore. They add no built land and leave modeled developed cover at 4.61–5.11%, below the Illinois comparison of roughly 11%. Extending developed frontage beyond compact settlements is a separate geographic requirement. Whole-game simulation parity, original-save interchange and pixel/PCM equality remain open in the [compatibility checkpoint](../CHANGELOG.md#prior-compatibility-checkpoint). [Housing estimates](../../local/evidence/regional-density-final-v19.csv), [land-cover estimates](../../local/evidence/land-cover-final-v19.csv)

### The next geographic experiment

The shipped display map and object annotations give some evidence about employment districts. Grouping nearby industrial outlines with a maximum 50 m link produces 198 multi-building groups. The typical group has three outlines, and p90 has seven. Of the 198 groups, 136 lie within 50 m of both a mapped public road and a vehicle parking zone. Seventeen lie near both mapped rail and parking. The vehicle zones describe where vehicles can spawn. The area of asphalt and the boundary of a parcel need independent evidence. [Transport and industrial context audit](../../tools/developed_context_inventory.py), [two grouping radii and union areas](../../local/reports/reference-developed-context-v19.json)

At an illustrative 11% regional share the remaining developed-area gap is about 8,481–9,202 km². The existing geographic screen estimates 9,486–10,856 km² of dry pasture within 12 km of settlement boundaries and 200 m of the modeled county roads. Closing the gap with that pool alone would require 78–97% conversion, depending on the seed and grid offset, before testing slope, minimum contiguous area or public access. This makes the next experiment a capacity measurement. Use three matched seeds to count and fit contiguous parcels at actual county and stitched-road junctions in the 0–3, 3–6 and 6–12 km bands. Fit road-served employment groups with individually measured buildings, service yards, parking and managed grounds. For each accepted group, count exclusive occupied cells, the 30 m pixels crossing a developed-class threshold, displaced land cover, dwellings and public road length. Publish rejected sites and attainable area before selecting a regional frequency. [Existing capacity screen](../../local/evidence/fringe-capacity-v16.csv), [land-cover protocol](../EXEC_PLAN.md#version-15-regional-calibration)

## Reproduce

The private audits use Python with Shapely, a JDK compiler on the command path, and the original game's bundled JVM. The Bevy generator, census and tours run independently of the installed game.

```powershell
$media = '../Project.Zomboid.v42.22.2/media'
$map = Join-Path $media 'maps/Muldraugh, KY'
$tileDefs = Join-Path $media 'tile_definitions'
& .\local\frontage-analysis-env\Scripts\python.exe -B tools/mixed_use_inventory.py $map $tileDefs
& .\local\frontage-analysis-env\Scripts\python.exe -B tools/mixed_use_furnishings.py $map $tileDefs
& .\local\frontage-analysis-env\Scripts\python.exe -B tools/developed_context_inventory.py $map
cargo run --release --locked -p worldgen --example district_inventory -- --shop-pairs
cargo run --release --locked -p worldgen --example regional_density -- --cells 144
cargo run --release --locked -p worldgen --example land_cover -- --samples 1024
.\tools\dev.ps1 -Action ShopDemo -ShopAccess side -Seed 731 -Kit survey -RecordVideo local/evidence/shop-side-731.mp4
.\tools\dev.ps1 -Action ShopDemo -ShopAccess front -Seed 731 -Kit survey -RecordVideo local/evidence/shop-front-731.mp4
.\tools\dev.ps1 -Action ShopDemo -ShopAccess side -Seed 1729 -Kit survey -RecordVideo local/evidence/bookstore-1729.mp4
.\tools\dev.ps1 -Action Verify
```
