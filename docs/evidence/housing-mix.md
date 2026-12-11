# Choosing a building's entrances, stairs and dwelling count

The player can enter two adjacent front doors in the installed game, climb two separate stairs and arrive in two different bedrooms. The game reports one building throughout. This gives the generator a concrete architectural choice. In attached housing each home can have its own entrance and stair. In a larger apartment building many homes can share the entrance and stair, with a private threshold on their floor. A housing budget counts dwellings in both arrangements. [Original 62-second walkthrough with game sound](../../local/evidence/v24-original-attached-homes/two-private-stairs.mp4) · [Room, door and floor trace](../../local/evidence/v24-original-attached-homes/route.json)

## What can be measured in the distributable?

In Build 42.22.2, the compiled Java method `BuildingDef.isResidential()` checks for a room named exactly `bedroom`. A synthetic room named `Bedroom`, `kidsbedroom`, or `kitchen` gave false. An upstairs room named `bedroom` gave true. Another method, `BuildingDef.isAdjacent`, compares rooms on the same level by default. The rectangle test expands the queried rectangle by one square on all four sides before testing intersection. Synthetic 3 × 3 rooms that shared an edge, touched at a single corner, or overlapped all satisfied the default test. A one-square gap failed. An explicit argument lets the caller ignore the storey. For circulation, the game or tile payload must also supply an actual way through. [Original JVM probe](../../tools/reference_harness/BuildingUseProbe.java) · [Seven executed cases](../../local/reports/compiled-building-use-v24.csv)

The Muldraugh map contains 9,545 building records across 4,065 lot headers. Of 9,248 records with indoor geometry, 4,700 contain the exact bedroom label. We selected records with a ground floor and at least one bedroom, bathroom and kitchen across storeys at or above grade. This yielded 4,499 records. Of those, 4,016 contain one kitchen, 483 contain multiple kitchens, and 275 contain exactly six. Kitchen counts are an observable way to select candidates. Only more detailed evidence can establish how those rooms are connected.

For the multiple-kitchen group, the scan requested 659,837 tile stacks, resolved old sprite names through the installed Java runtime and counted ordinary single-leaf doors across indoor boundaries. It accepted a grade stair only with all three aligned treads, a supported lower approach, and a single labeled, supported first-upper landing. Four nonempty sprite references remained unresolved. Doorways with ambiguous ownership, open arches and double leaves fall outside the ordinary door count. [Map and tile survey](../../tools/housing_access_inventory.py) · [Coverage, exclusions and distributions](../../local/reports/installed-housing-access-v24.json)

| Measured configuration | Result |
| --- | --- |
| Six kitchens in the whole building | **268 of 275** simultaneously have six kitchens at grade, twelve ordinary exterior doors, and six grade stairs starting in six separately entered rooms and ending in six distinct upper rooms. |
| Twenty or more kitchens in the whole building | **20 of 23** have one distinct labeled grade room serving the verified stair approaches. Eleven have one verified grade flight and eight have two. The number of ground stair rooms and the number of flights are separate measurements. |
| Walking one six-kitchen example | The two front doors are nine tiles apart. The player opened four doors, visited all 21 waypoints, climbed and descended both stairs, then returned to the same starting square. Native room objects distinguish the two upstairs bedrooms. |

The recorded route used a fresh research save at noon with zombies disabled and the player invincible. The script unlocked three of the four closed doors, and used the normal timed action to open each one. The original native framebuffer and six-channel mixer ran throughout. The viewing file carries 792 H.264 frames and a stereo AAC mix. Its nominal audio offset comes from the start of audio acquisition and the first framebuffer read. [Native action script](../../local/reference/runs/attached-homes-v24/commands/006.ingame.lua) · [Frame timing](../../local/reference/runs/attached-homes-v24/capture-timing.csv) · [Original six-channel samples](../../local/reference/runs/attached-homes-v24/native-mixer.wav)

## The repeated element is a bay, and its rooms can be off-centre

Of the 275 six-kitchen records, 270 have all six kitchens at ground level. We took the exact area-weighted centre of each kitchen's tile union. In 244 records all six centres lie on one line, but **zero** have equal spacing between every successive pair. A generator that looked for evenly spaced room centres would miss the dominant design.

In **243 buildings** the indoor grade extent measures **36 × 10 tiles**, covering 342 of the 360 tiles in the bounding rectangle. Dividing the long side into six equal **6-tile bays** cuts through **zero rooms** on either the ground or first upper floor. At all five shared seams, the neighboring bay's room partitions match exactly after reflection. Translating by two bays (12 tiles) also gives an exact repeat. The same shell has two distinct ground partitions, four distinct upper partitions, and sixteen upper variants once room labels are included. This measures an observable design rule in the shipped geometry. The original design tool and authorship are unknown. [Exact partition and symmetry inventory](../../tools/attached_frontage_inventory.py) · [All cohorts and definitions](../../local/reports/attached-frontages-v24.json)

![Measured kitchen centres and mirrored bay boundaries](attached-bays-v24.png)

For an original attached-house family, let `w` be the bay width in tiles and `u` a column in an independently authored unit plan. In bay `i` place this column at `i*w + u` for even `i` and `i*w + (w-1-u)` for odd `i`. Reflect stair orientation, door edges, fixtures and upper landing together. Give the group a common facade rhythm, choose a household program and keep separate choices for the upper floor and furnishings. If a kitchen centre sits at `c` from the bay's left edge, the alternating gaps are `2*(w-c)` and `2*c`. Two consecutive gaps add to `2*w` even when neither equals `w`. That distinction explains the measured 12-tile repeat and uneven kitchen spacing. Physical ownership and a private route from the street still require doors and stair evidence.

A second group of **25 buildings** has a **42 × 11** grade extent, covering 444 tiles. Six equal strips here would cut six ground rooms per building. The six kitchen centres deviate by less than 0.53 tile across the short axis, yet the ground partitions lack a one-, two- or three-strip translation period. A separate fitter should allow rooms to cross an apparent facade division. Reject a party-wall candidate whenever it cuts a required room or disconnects a stair. The remaining two six-at-grade records have other extents, including one with five disconnected grade components. The aggregate keeps these exceptions visible.

Joining the tile and stair evidence to those exact building records confirms the relationship. **All 243 mirrored examples and all 25 irregular examples** have twelve ordinary exterior doors and six separately approached stairs reaching six distinct supported upper rooms. The same entrance and stair requirements can produce either partition family. Keep the circulation requirements and the method of dividing the footprint as separate inputs. [Door and stair results by measured extent](../../local/reports/installed-housing-access-v24.json)

## Where different sizes belong in an Illinois-sized world

We joined every Illinois tract in the 2020–2024 ACS table B25024 to its land area in the matching 2024 Gazetteer. The 3,265 tracts reconcile to 5,457,452 dwellings. The bands below use unit density over **all tract land**. Percentages count dwellings in structures of the stated size. These groups describe census tracts, which vary in area. A one-square-kilometre generated district can be compared with their densities as a local diagnostic. [ACS tract data](https://www2.census.gov/programs-surveys/acs/replicate_estimates/2024/data/5-year/140/B25024_17.csv.zip) · [Illinois tract land areas](https://www2.census.gov/geo/docs/maps-data/data/gazetteer/2024_Gazetteer/2024_gaz_tracts_17.txt)

| Tract density, homes per land km² | Tracts | One-unit | Two-unit | 5–9 units | 10–19 units | 20–49 units | 50+ units |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Under 150 | 859 | 84.12% | 1.96% | 2.09% | 1.42% | 0.86% | 1.24% |
| 150 to under 600 | 930 | 76.55% | 2.23% | 4.61% | 3.85% | 2.67% | 4.19% |
| 600 to under 1,500 | 770 | 66.55% | 5.04% | 6.70% | 5.34% | 3.92% | 5.74% |
| 1,500 to under 3,000 | 335 | 41.35% | 15.78% | 10.50% | 4.60% | 4.43% | 9.32% |
| 3,000 and above | 371 | 13.04% | 10.25% | 14.07% | 6.22% | 10.26% | 30.85% |

The densest group contains 224,438 of the state's 428,553 dwellings in 50-plus-unit structures. Its 30.85% share has a 90% margin of ±0.42 percentage points with tract membership held fixed. Sampling variation in the density used to assign a tract to a band is additional. The 10–19-unit category is much smaller in every density band. It cannot absorb the whole excess in generated 5–9-unit buildings while preserving a plausible mix. The full tabulation also includes 3–4-unit structures, mobile homes and other units. [Reproduce the tract join and replicate margins](../../tools/tract_housing_mix.py) · [Complete distributions](../../local/reports/illinois-tract-density-structure-v24.json)

## Turning a housing budget into doors and rooms

The v24 fitter operates on occupied blocks in the regional and metropolitan belts. It reads the existing street, addresses and apartment stock before choosing a pair. One stable draw admits 18% of candidate blocks near a collector or arterial. Within an admitted block it enumerates pairs of existing 5–9-unit apartments, ranks them by distance between sidewalks with a seeded tie-break, and verifies a continuous route of physically walkable pavement, road or bridge. The smaller footprint takes one or two homes. The larger receives `old_small + old_large − new_small`, within 10–17. Both must fit the original grade footprints. A failed candidate leaves its housing available. This admission rate is an original calibration choice. [Pair selection and street verification](../../crates/worldgen/src/regional/housing_mix.rs)

For a building with one or two homes, the compiler assigns one per storey. For 10–17 homes it uses two per storey and one on the top if the count is odd. It reserves the entrance and shared stair, then fits each flat around its private threshold. A compact flat puts a living and kitchen area on one side of the cross hall and the bedroom and bath on the other. Deeper flats, starting at 14 tiles of depth, use a longitudinal hall and rooms opening from its side. Floor depth, usable width, address seed and floor number affect which partitions fit. The same plan drives walls, operable doors, fixtures, collisions and chunk projections. These constants specify the original Rust design. [Storey allocation](../../crates/worldgen/src/district/housing.rs) · [Room and fixture fitter](../../crates/worldgen/src/district/housing/belt.rs)

![The exact floor plans and storey counts of the seed 42 buildings](belt-floor-plans-v24.png)

The captured example has a two-storey duplex and a seven-storey apartment building with 13 homes. Their predecessors contained eight and seven homes. All fifteen still have individual addresses, and the two street approaches share 14 metres of sidewalk. The duplex has one flat on each floor reached through shared circulation. The installed attached-house example instead has separate vertical routes inside one building. Both arrangements deserve their own program in a building grammar. [Export the captured buildings' floors](../../crates/worldgen/examples/housing_mix_floors.rs) · [Native Bevy walk, 26 seconds, silent](../../local/evidence/housing-mix-42-survey/walkthrough.mp4)

The player opened both outer doors and the two private upstairs doors, entered a furnished living room and bedroom, saved in the bedroom, reloaded and returned to the sidewalk. The seed 42 run took 102 steps, including three chunk-boundary steps and four stair transitions. Four unvisited private doors were collision-tested on the visited floors. All thirteen unvisited dwelling doors stayed closed. Replaying with the Coastal kit gave the same action and position trace and the same 731-byte checkpoint, SHA-256 `1224db842794f643a8b72012524e5c566a76bb8b1210bd22de924e149c96c33d`. The seed 101 walk took 100 steps. An archived v23 walkthrough also recovered its original 637-byte checkpoint. The byte comparisons cover the sandbox's own saves. [Survey trace](../../local/evidence/housing-mix-42-survey/housing-mix-report.json) · [Coastal trace](../../local/evidence/housing-mix-42-coastal/housing-mix-report.json) · [Seed 101 trace](../../local/evidence/housing-mix-101-survey/housing-mix-report.json)

### Repeatability of the rendered buildings

Seven 1440 × 900 named stills were compared as unmasked decoded RGBA. Initially, two runs with the same kit differed at up to 2,960 pixels in one still. The roof parapet and the top wall overlapped along their outer faces. Seating the parapets on the roof deck preserves their top height and removes that source of conflicting pixel colors. The camera also snaps to its intended pose at a named still. Three fresh runs of the integrated executable, one recording a movie, yielded **17 of 21 exactly equal image comparisons**. The remaining four differed at one pixel each out of 1,296,000. All three route reports and saves matched exactly. Swapping to Coastal changed 1.28 million pixels per still while preserving the simulation trace. [Full pixel comparisons](../../local/reports/belt-frames-integrated-v24.json) · [Replacement-kit comparisons](../../local/reports/belt-frames-kits-v24.json) · [Comparison tool](../../tools/capture/compare_native_stills.py)

The installed-game film includes its native mixer audio. Both Bevy films in this study are silent. Exact original-game pixels, PCM samples and whole-save interoperability remain open. The separate Java/Lua comparison corpus passed all 6,353 selected cases in debug and release with its deliberate corruption detected. [Reference repeatability measurements](reference-repeatability.md) · [Debug report](../../local/reports/differential-debug-v24.json) · [Release report](../../local/reports/differential-release-v24.json)

## Does it make a plausible district?

![One square kilometre of generated streets and housing around the captured duplex](belt-district-v24.png)

The seed 42 window contains 1,120 building addresses and 1,725 dwellings. Of 1,163 footprints intersecting the square, 43 have their street door outside. The street flood fill joined **all 256,124 walkable road, pavement and bridge tiles** inside the boundary. From the captured duplex it found a 446-metre route to another converted duplex, 23 metres east, 158 north and 265 east. The route stays inside the square. The figure shows actual generated footprints and public surfaces at one metre per tile. [District census and physical map exporter](../../crates/worldgen/examples/housing_mix_district.rs) · [447 measured path positions](../../local/evidence/belt-native-route-v24.csv)

The player walked a second shortest route between the same sidewalks. The two searches prefer different directions when paths tie. The routes share just 23 of their 446 edges. Every player step was observed on the native sandbox, with 404 metres of pavement and 42 metres of roadway, 20 distinct chunks, 95 chunk-view evictions and three changes of render origin. Both paths are confined to the census square and reach the Manhattan distance lower bound. The dashed route on the map follows the in-game recording. [Native Bevy district walk, silent](../../local/evidence/housing-district-42-survey/walkthrough.mp4) · [All 447 player positions](../../local/evidence/housing-district-42-survey/housing-district-report.json)

Each row below covers one complete 1 × 1 km square. Two are centred on the native captures. Two were selected by a deterministic search for an eligible block. Addresses belong to the square containing their door. A door outside the square can therefore belong to the other member of a pair. In the seed 42 capture square, two such pairs contribute changes of +7 and −7. The footprint map includes the clipped buildings whose doors fall outside.

| Window | Street addresses | Dwellings, before and after | Converted approaches in one local street component | Complete pairs in the square |
| --- | ---: | ---: | ---: | ---: |
| Seed 42, captured metro block | 1,120 | 1,725 | 14 of 14 | 6 |
| Seed 101, captured metro block | 1,150 | 1,626 | 8 of 8 | 4 |
| Seed 42, western metro block | 1,196 | 1,997 | 10 of 10 | 5 |
| Seed 101, regional town | 721 | 2,060 | 22 of 22 | 11 |

In the first window, 680 of 1,725 dwellings remain in 5–9-unit buildings (39.42%). Illinois tracts of comparable gross housing density average 10.50%. This local comparison helps identify what an individual street still lacks. The four deliberately occupied windows are unsuitable for estimating regional percentages. [Native windows](../../local/evidence/belt-native-windows-v24.log) · [Independent windows](../../local/evidence/belt-district-census-v24.log)

## Calibrating the regional distribution

The first trial applied the rule on every eligible block. It put 18.56–22.13% of dwellings in 10–19-unit buildings across the three calibration seeds. Illinois has 3.97%. Interpolating between the three-seed mean shares before conversion (0.29%) and at full admission (20.15%) suggests about 18.5% admission. The prototype uses 18%. Seed 101 was excluded from that calculation and was also present in the exploratory all-block survey. The two rightmost columns below give change in the estimated number of dwellings within each band, measured on matching 250 m cells. Each ± value is one sampling standard error of the paired change. The absolute surveys cover 144 cells in each of seven settlement strata plus exact building catalogues. [Full-admission trial](../../local/evidence/belt-housing-stock-all-eligible-v24.csv)

| Seed | 5–9 before → after, share | 10–19 before → after, share | 5–9 change, thousands | 10–19 change, thousands |
| --- | ---: | ---: | ---: | ---: |
| 42 | 54.78% → 50.26% | 0.25% → 4.25% | −253.9 ± 23.5 | +223.4 ± 21.3 |
| 731 | 52.13% → 48.52% | 0.29% → 3.48% | −194.7 ± 19.9 | +171.2 ± 18.2 |
| 20261117 | 51.38% → 47.60% | 0.34% → 3.71% | −196.7 ± 18.2 | +175.8 ± 16.9 |
| 101, held out | 52.84% → 48.77% | 0.33% → 3.96% | −219.7 ± 20.4 | +195.9 ± 19.1 |
| 271828, fresh validation | 50.88% → 46.96% | 0.27% → 3.79% | −166.5 ± 15.9 | +149.7 ± 14.7 |
| Illinois ACS | 6.28% | 3.97% | | |

Every accepted pair conserves its total exactly. Cells cutting between two addresses can measure a small total change. On seed 42 it was −2,165 ± 4,137 out of an estimated 5.59 million dwellings. Across all four seeds, the total change was within one paired standard error of zero. The three archived v23 surveys reproduced all 36 previous regional totals and standard errors. A zero observation for the 50-plus-unit band gives no estimate of an upper bound on rare buildings. [All matched-cell estimates](../../local/evidence/belt-paired-stock-v24.csv) · [State and generated structure sizes](../../local/reports/illinois-structure-stock-v24.json) · [Survey algorithm](../../crates/worldgen/examples/regional_density.rs)

We then ran the frozen code on seed 271828, which had appeared in neither trial. Its 10–19-unit share reached 3.79%, and its 5–9-unit share remained 46.96%. Its regional total of 4.26 million ± 88,159 homes is about 1.20 million below Illinois. Fitting the relative mix and providing enough homes across seeds are separate calibration tasks. The paired total change on this seed was +1,136 ± 2,717. [Independent fifth-seed survey](../../local/evidence/belt-unseen-stock-v24.csv)

## Next implementation steps

1. **Give attached houses a distinct circulation plan.** Reserve a share of wide street frontage for several adjacent two-storey dwellings. Choose repeated bay widths in building-local axes. Give each dwelling a direct street door, private stair, supported upper landing and separate bedroom route. Fit party walls before choosing interior partitions. Count complete dwelling routes, trap paths through neighboring houses, and measure how often identical shells produce different floor plans.
2. **Budget the large programs across adjoining blocks.** Use local housing-density bands to choose how many homes belong in one-, two-, 3–4-, 5–9-, 10–19-, 20–49- and 50-plus-unit buildings. Reserve connected commercial and civic frontage, open space and road area before housing. A 50-unit building needs enough buildable width for multiple units per landing, adequate stair and exterior access, and larger floor plates. The present two-flat floor plate would need 25 storeys to carry 50 homes. Provide wider parcels and court or corridor families to test instead.
3. **Spend the same dwellings once.** Keep a versioned district ledger of street and private entrance IDs. Fit each floor with usable area, shared circulation, supported stairs, bedroom proportions and furniture clearance. Admit a multi-block proposal only after all moved homes have a destination. Check neighborhoods that cross a planning or stream boundary.
4. **Repeat the walk and regional census on withheld sites.** Walk one street through several families, compare adjacency and door graphs and count structures by size inside whole adjoining squares. Also report the statewide mix and performance away from the demonstration sites. The current region still places roughly half of homes in 5–9-unit buildings, very few in 20–49 and none in 50-plus in the sampled stock. More admission of the current program alone would overproduce 10–19-unit buildings again.

## Reproduction

Run from the workspace root. The Rust surveys and the Bevy game use the independent generator and asset kits. The Python reference studies read the local installation and the Census files linked above. The evidence and report folders below are private research directories.

```powershell
.\tools\dev.ps1 -Action HousingMixDemo -Seed 42 -Kit survey -RecordVideo local/evidence/housing-mix-42-survey/walkthrough.mp4
.\tools\dev.ps1 -Action HousingMixDemo -Seed 42 -Kit coastal
.\tools\dev.ps1 -Action HousingDistrictDemo -Seed 42 -Kit survey -RecordVideo local/evidence/housing-district-42-survey/walkthrough.mp4
cargo run --release --locked -p worldgen --example housing_mix_floors -- 42 52266 -212894 > local/evidence/belt-study-floors-v24.csv
py -3 tools/draw_housing_mix.py local/evidence/belt-study-floors-v24.csv docs/evidence/belt-floor-plans-v24.png
cargo run --release --locked -p worldgen --example housing_mix_district -- --native > local/evidence/belt-native-windows-v24.csv
cargo run --release --locked -p worldgen --example housing_mix_district -- --native-map > local/evidence/belt-native-map-v24.csv
py -3 tools/draw_belt_district.py local/evidence/belt-native-map-v24.csv local/evidence/belt-native-windows-v24.csv docs/evidence/belt-district-v24.png --route local/evidence/belt-native-route-v24.csv --native-trace local/evidence/housing-district-42-survey/housing-district-report.json
cargo run --release --locked -p worldgen --example regional_density -- --structure --mix-pair --cells 144 42 731 20261117 101 > local/evidence/belt-paired-stock-v24.csv
cargo run --release --locked -p worldgen --example regional_density -- --structure --mix-pair --cells 144 271828 > local/evidence/belt-unseen-stock-v24.csv
uv run --with 'shapely>=2.1,<3' python tools/housing_access_inventory.py ../Project.Zomboid.v42.22.2 > local/reports/installed-housing-access-v24.json
$game = Resolve-Path '../Project.Zomboid.v42.22.2'
$probe = New-Item -ItemType Directory -Force local/reference/building-use-probe-v24
javac -d $probe.FullName tools/reference_harness/BuildingUseProbe.java
& "$game/jre64/bin/java.exe" -cp "$($probe.FullName);$game/projectzomboid.jar" BuildingUseProbe
py -3 tools/attached_frontage_inventory.py --self-test '../Project.Zomboid.v42.22.2/media/maps/Muldraugh, KY' --output local/reports/attached-frontages-v24.json
py -3 tools/draw_attached_bays.py local/reports/attached-frontages-v24.json docs/evidence/attached-bays-v24.png
py -3 tools/tract_housing_mix.py local/reference/illinois-urban-2020/tract-b25024-2024.zip local/reference/illinois-urban-2020/tract-land-2024.txt > local/reports/illinois-tract-density-structure-v24.json
```
