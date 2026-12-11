# Industrial districts, employer floors and local deliveries

The installed game places the same warehouse in three different settings. The dense location has ten neighboring building records within 40 tiles of its named grade floor. Each of two deeper locations has one. Generator 52 now places multiple employers around suitable mill roads and fits single-tenant estates farther inland. The closest generated analogue still occupies a smaller block. [Installed geometry and uses](../../local/reports/belt52/source/records.json) · [Nine-region survey](../../local/reports/belt52/site/final-siting.jsonl)

## What the installed distribution demonstrates

The dense block includes offices, a dispatch warehouse, furniture retail, a diner, a fuel store and two small pump records. Its 137 × 146-tile envelope covers the named grade floors of the host and all ten neighbors. A primary road spans ten tiles on four transects. The perimeter fence leaves a ten-tile drive into the court. The small office has a recessed entry and 196 named indoor squares. The showroom has two public door leaves on one frontage and staff and goods access on the opposite frontage. The neighboring warehouse has two three-cell roll-up bays. The two sparse host-to-road gaps measure 50 and 76.9 tiles, compared with 14 at the dense site. These are three case studies. [Packed records](../../local/reports/belt52/source/records.json) · [Source placement](../../local/reports/mill51/source/siting.json)

An independent Rust evaluator and the installed Java classes agreed on **44,514 of 44,514** room and building queries from six records, including bounds, area and membership across levels −1, 0, +1 and +2. In the game itself, 205 listener samples agreed with the named grade-room membership. The source material can change within a single named room. All five sampled office readings were ceramic. On the sales floor, a carpet mat at the entrance gives way to three ceramic steps and then carpet. Seven stockroom samples gave concrete. The loading-court drive gave concrete on all 102 samples. Analytical enclosure and footstep material values matched all 205 listener samples, and both wall-distance queries matched at each sample. The research walks unlocked four doors across three runs. [Reference comparison and run conditions](../../local/reports/belt52/source/README.md) [Java differential results](../../local/reports/belt52/source/geometry/summary.json) · [Tile stacks and finishes](../../local/reports/belt52/source/finishes.json)

## How the generator fits a block

![Generated grade footprints and delivery lanes at the same scale](industrial-districts-v52.svg)

Both sites are generated in seed 170219. The red line follows a real delivery lane from the mill loading door to the receiving door. [Reproducible map exporter](../../crates/worldgen/examples/works_district_map.rs)

A fitted wood mill supplies its real grade footprint, orientation, road mouth and loading threshold. The estate fitter checks deeper candidate drives for terrain and conflicts. The block fitter proposes frontages on each side, rejects occupied or unsuitable ground, and tests the gradients of the personnel and receiving routes. It commits a tenant only when its footprint and connections all fit. A qualifying frontage receives a physical fence with a ten-cell opening. Public paths, service lanes, aprons and gravel have distinct map surfaces. Chunk streaming and collision query the same index as the renderer. [Mill placement](../../crates/worldgen/src/regional/industry.rs) · [Employer and route fitting](../../crates/worldgen/src/regional/works_district.rs) · [Fence and gate fitting](../../crates/worldgen/src/regional/works_district/fence.rs)

Across the same nine seeds, the number of gallery mills with zero neighbors fell from **14 of 18 to 1 of 18**. Six mixed sites had four to eight neighbors and road gaps of 11.2–17.0 tiles. Eleven deeper estates had one fitted employer each and road gaps of 34.7–83.0. Two of those eleven also had a pre-existing neighbor within the measurement radius. One host lacked a fitted employer. The measurement counts distinct addresses within the Euclidean edge-to-edge gap between named grade squares. Generated road distance uses classified road raster tiles and the reference uses the packed road polygon. [V51 baseline](../../local/reports/mill51/districts/siting-final.json) · [V52 district survey](../../local/reports/belt52/site/final-siting.jsonl) · [Survey implementation](../../local/reports/belt52/site/src/main.rs)

| Measure | Installed dense block | Generated seed 170219 |
| --- | ---: | ---: |
| Neighboring buildings within 40 tiles | 10 including two pump structures | 8 employers |
| Host-to-classified-road gap | 14 | 17 |
| Named block envelope | 137 × 146 | 76 × 89 |
| Small office area | 196 | 200 |
| Sales building area | 416 | 397 |
| Adjacent warehouse area | 686 | 362 |
| Nearest building gap | 14 | 5 |

Generated areas count the fitted room tiles including door thresholds. The reference enumerates named squares inside the grade-room rectangles. Shell dimensions, named area and the distribution of uses are separate comparisons. The eight generated addresses comprise four offices, two repair shops, a showroom and a warehouse. The three showroom finishes, office tile, independent doorways and warehouse service aisle are attached to the fitted room and threshold geometry. [Employer floors](../../crates/worldgen/src/regional/works_tenant.rs) · [Floor connectivity tests](..\..\crates\worldgen\tests\regional\works_tenants.rs) · [Footstep materials and enclosure](../../crates/sandbox_world/src/works_sound.rs)

The installed furniture showroom contains 87 sales-fixture squares in 26 groups on a 326-square sales floor. In the large generated showroom, 83 of 336 sales squares carry furniture in 25 groups. All 253 unoccupied sales squares connect, and each chair, counter, table and shelf retains a reachable working side. A smaller 13 × 16 shop has 19 occupied sales squares in nine groups and 80 connected free squares. Four rotations exercise the entrance mat, a clear ceramic apron, the center aisle and the rear stockroom. The measured source grouping uses sprite names and four-neighbor adjacency. [Installed display census](../../local/reports/belt52/source/showroom-groups.json) · [Independent layouts and accessibility tests](..\..\crates\worldgen\tests\regional\works_tenants.rs)

## A shift that can be followed on foot

Both test regions start the visitor on a classified road. The player visits the employers through their public doors, handles actual stock, leaves by receiving, and walks a mill shipment from its loading door to its customer. Each local job occupies one named porter and one cart at the mill. A warehouse has first claim on finished boards when there is room in its receiving rack. Other eligible local stockrooms can take the consignment. A loading delay, route length and unloading delay determine its due tick. On delivery the rack gains the goods once. The porter pushes the empty cart back before accepting another local job. Remote consignments retain the regional transit model. [Local dispatch and receipt](../../crates/sandbox_world/src/stock/freight.rs) · [Porter shift and empty return](../../crates/sandbox_world/src/stock/yard.rs) · [Ordinary walk and conservation checks](../../crates/sandbox_world/tests/common/works_block_visit.rs)

| Field visit | Loaded trip | Receipt | Empty trip |
| --- | --- | --- | --- |
| 170219, Sam March | 78 steps from the wood mill to dispatch, ticks 791–955 | Shelf 0 → 2 planed boards | 156 ticks |
| 191, Marta Wood | 87 steps to a trade showroom, ticks 932–1114 | Shelf 0 → 2 planed boards | 174 ticks |

Each mill received eight units of woodlot timber. A cold save halfway through each loaded trip reproduces the next 24 half-ticks, including porter, cargo and position. A second save on the empty return rejoins an uninterrupted run. An altered due tick or an address pointing to the receiving door instead of the shelf is rejected. Separate single-employer visits complete a 95-step public approach and 133-step service return at a warehouse, and an 88-step approach and 109-step return at a repair business. [Seed 170219](../../local/evidence/belt52/verification/170219/visit.json) · [Seed 191](../../local/evidence/belt52/verification/191/visit.json)

## Native appearance and sound

The installed office floor initially measured L* 72.3 against 36.6 in a bare generated patch. The showroom carpet read too light and warm, and the court apron read too light. Repeating the measurements after adjusting the office illumination and finish, carpet material, and court tint gave the values below. L* measures perceived lightness in the rendered scene. Each pair uses a clear, registered screen patch. The photos, camera exposure and surrounding site still differ.

| Bare finish | Installed L* | First Bevy pass | Revised Bevy pass |
| --- | ---: | ---: | ---: |
| Office ceramic | 72.3 | 36.6 | 68.2 |
| Blue-gray showroom carpet | 22.7 | 43.1 | 22.6 |
| Concrete receiving apron | 46.1 | 65.4 | 46.1 |

The revised sales-floor and court median sRGB readings were (52, 54, 59) and (111, 109, 103). The corresponding installed medians were (52, 54, 59) and (111, 109, 101). A second office reached L* 68.1. Two exposed carpet patches in the second showroom measured 18.6 and 24.2. The stocked fixtures now show upholstered chairs, cabinets and tables on the actual sales floor. [Matched source and candidate patches](../../local/evidence/belt52/art/finish-comparison.jpg) · [Sampling locations and hashes](../../local/evidence/belt52/art/finish-metrics.json)

![Native Bevy street, office, showroom and receiving court](industrial-work-blocks-v52.jpg)

The two games can be watched side by side for 55 seconds across the street entrance, office, showroom and receiving court. The two mixer tracks are separately selectable. In Bevy the street walk takes 54 cardinal steps. The office replay took 20, including opening the door and taking and returning an item. Two runs produced identical footsteps, event timelines and decoded PCM. Of 211 paired RGBA frames, 76 were byte-identical. Across 273,456,000 paired pixels, 380 differed, by at most one channel value out of 255. These replay numbers compare Bevy with itself on this machine. [Two-game native film](../../local/evidence/belt52/verification/installed-and-bevy-works-block.mp4) · [Track and cut provenance](../../local/evidence/belt52/verification/installed-and-bevy-works-block.json) · [Raw pixel census](../../local/evidence/belt52/verification/native/rgba-differences.json) · [PCM, events and replay](../../local/evidence/belt52/verification/native/repeat.json)

At implementation revision `723d267` all 76 workspace test harnesses and documentation tests passed, with 418 individual tests passing and eight ignored. The native player also round-tripped an archived v51 save and started both kinds of district at their actual classified roads. [Workspace results](../../local/reports/belt52/final-suite/723d267/report.json) · [Archived v51 player observation](../../local/evidence/belt52/verification/native/prior-v51/world-observation.json)

## Reproduce

From the repository root, generate the ordinary saves, then visit any recorded point in the player. The example also writes a machine-readable ledger. The game installation is only needed to repeat the private reference observations.

```powershell
cargo run --release --locked -p bevy_client --bin sandbox -- --region --seed 170219 --visit works-block --kit survey --save local/works52-explore.json
cargo run --release --locked -p sandbox_world --example works_block_visit -- local/works52/170219 170219
cargo run --release --locked -p bevy_client --bin sandbox -- --resume --save local/works52/170219/office-approach.json --kit survey --hide-hud --walkthrough 14 --capture-fixed --record-fps 15 --capture local/works52/office --record local/works52/office/visit.mp4
```

## Next comparison

Generator v95 connects the existing public walk and rear service shoulder through selected gaps between tenants. The wider two-street fit can start by finding a second classified road with confirmed raster coverage. Reserve its approach and the working lane before choosing a wider set of parcels. Compare two distinct mouths and one tight site that retains the compact fit. [Signed passages and current Radeon evidence](industrial-passages-v95.md)

The largest spatial difference is the compact envelope and the five-tile interbuilding gap. Test a broader two-street parcel against the installed 14–32-tile neighbor gaps. Give that parcel a diner, fuel stop, pump structures and a larger receiving warehouse where the program calls for them. Walk both the street entrance and the rear loading lane at a held-out facility. Test usable bay widths, interior stock density, material transitions and after-hours employee destinations. The current animation and freight timetable implement original simulation rules. Source matching for an entire simulation tick, compatible save bytes or identical installed-game frames and sound remains open.

