# Designing a hotel from its street, stairs and private thresholds

The v31 follow-up fits the ground floor and supported terraces, checks all admitted guest rooms and measures how an open service door changes sound inside the running game. [Floor plans, measurements and films](hotel-interiors.md)

Decide where the guest first goes indoors, which stairs they can reach, and which door makes the space private. These decisions determine the plan before any furnishing or art is chosen. A ground-floor motor court, a three-storey roadside hotel and a tower with guests on levels 23–25 all need beds and bathrooms. They need different circulation.

![Six original hotel floor plans with an enlarged private suite and supported area by storey](hotel-sections-v30.png)

The diagram is exported from the seed-42 Bevy hotel. Levels 3 and 4 have identical support. Twelve level-3 rooms connect to their own balcony. The indicated suite on level 6 has three independently operable thresholds. [Original floor compiler](../../crates/worldgen/src/hotel/plate.rs) · [Diagram exporter](../../crates/worldgen/examples/hotel_floor_plan.rs)

## What the distributables establish

The Build 42.22.2 Java loader reads rooms as named rectangles on signed levels, offsets their coordinates by 256 times the header cell coordinate, and groups them into buildings. Packed tile stacks supply support, walls, oriented doors, treads and furnishings. The shipped above-ground room partitions already exist when the game loads. The original designers' offline authoring procedure remains unknown. The Bevy implementation generates new geometry from measured relationships. [Compiled methods and file layout](../EXEC_PLAN.md#how-the-shipped-map-gets-building-variety) · [Measurements across 9,545 building records](../building-generation.md#what-the-acquired-build-establishes)

To find a route, intersect named rooms with physical support, identify the rooms on either side of each actual doorway, and join stair landings across three aligned treads. Remove private rooms from the public graph. Count common doors on a shortest route and then test what happens when ordinary doors are shut. The room and floor geometry comes from the distribution. Furniture collision, locks and actual motion require additional checks. [Route analyzer](../../tools/hotel_stair_routes.py) · [Floor and balcony measurements](../../tools/hotel_guest_plates.py)

![Room counts and relative supported area across the levels of four shipped buildings](lodging-storeys-v30.png)

| Shipped record | Which storeys contain suites? | How does a guest get to the door? |
| --- | --- | --- |
| 17, compact roadside hotel | 8 / 12 / 12 on levels 0–2. All 32 have a private bath. The median suite, bath included, is 36 squares on every floor. | Four exterior hall entrances. Every hall-side guest threshold remains reachable with the other ordinary doors shut. Four stair lanes link three floors. |
| 27, lodging and dining | 10 / 12 / 12 on levels 0–2. All 34 are verified. The median suite is 48 squares on every guest floor. The record continues through level 4. | Five exterior hall entrances. All 34 hall approaches remain reachable with the other ordinary doors shut. Although levels 1 and 2 have twelve suites each, level 2 has 56 more supported interior squares. |
| 20, lobby, bar, dining and kitchen at grade | 26 / 24 / 24 / 23 / 22 on levels 2–6. Of the 119 rooms, 97 have one hall entrance and one bath door. A further 22 have private balconies. The median suite in the first group is 64 squares on every guest floor. | From inside the main lobby, each of the 97 strict thresholds requires crossing two shared doors. Two particular first-floor doors also form a cut. Closing both disconnects all 97 approaches from the lobby. |
| 21, three lodging floors inside a tower | 8 / 9 / 9 on levels 23–25. All 26 have private baths. Their medians are 40 squares on every guest floor. The building contains labeled levels 0–27. | A graph from eight ground-level hall entrances reaches all 26 thresholds by stairs with elevator-labeled squares excluded. The shortest route to the selected level-25 threshold takes 212 graph steps, including 25 vertical transitions. |

A graph step is a cardinal tile move or a complete flight. Counts of shared doors begin just inside the exterior entrance and end on the hall side of the guest door. These are four specimens of the twelve shipped inside-hall lodging records in the broader study. [32-room record](../../local/reports/lodging-record-17-v30.json) · [34-room record](../../local/reports/lodging-record-27-v30.json) · [119-room record](../../local/reports/hotel-guest-plates-v30.json) · [Tower record](../../local/reports/lodging-record-21-v30.json)

### How to recognize a private balcony

The original two-door test explained 97 of 119 reachable guest-room labels at the large hotel. In every remaining room, following the third door leads to a bounded, supported outdoor area connected to exactly one guest room. Every one passes the independent packed-bed, closed-perimeter, interior-support and internal-reachability checks when the measured balcony door is admitted as the second exterior boundary of the suite. Eleven have six-square baths and eleven have eight-square baths. Twelve balconies occur on level 3, five on level 5 and five on level 6. Areas span 14–44 squares with a median of 20. The shapes include two-square-deep strips and larger corners. A shared guest gallery has a different door graph.

An installed-game character walked six flights and two common gates, entered a sixth-floor suite and bath, crossed the balcony threshold, reached the far rail and returned to the room. At the rail, the engine blocked the step out to an unsupported neighbor in both directions. It also blocked a supported neighbor across the end boundary. The guest, bath and balcony doors initially required a research unlock before the ordinary open actions in this visit. A fresh repeat followed all 124 positions and room labels in identical order, with different initial locks and completion times of 5,394 and 5,269 ticks. [Native film with game sound](../../local/evidence/v30-original-hotel-balcony/lobby-to-balcony.mp4) · [Nine native stills](../../local/evidence/v30-original-hotel-balcony/contact.jpg) · [Route and collision observations](../../local/evidence/v30-original-hotel-balcony/native-route.json)

The two additional walks started outside at their actual ground entrances. In the 32-room building the player reached an upstairs bath in 37 observed square visits and 1,783 ticks. In the tower the character walked from the street to a guest bath on level 25 in 285 square visits and 11,408 game ticks. Neither ascent required an intermediate common-door action. The driver cleared initial locks at the street, guest and bath thresholds in the short building, and at the street and guest thresholds in the tower. The Rust height function also matched all 24 and 300 actor readings on those two ascents. A third street-to-bath run used the 34-room dining hotel and climbed two storeys in 1,330 ticks. Its 24 actor-height readings also matched. In total the five native visits supplied 492 matched fractional actor heights across 41 climbed storeys. [33-second roadside visit](../../local/evidence/v30-original-hotel-balcony/lowrise-from-street.mp4) · [195-second tower visit](../../local/evidence/v30-original-hotel-balcony/tower-from-street.mp4) · [Two capture and audio reports](../../local/evidence/v30-original-hotel-balcony/two-hall-walks.json) · [Dining-hotel film](../../local/reference/runs/hall-27-20261119-133044-a5ea17ff/walk.mp4) · [Dining-hotel stair measurements](../../local/reports/dining-hotel-stair-walk-v30.json)

### How to decide what repeats

From the transfer floor to the first guest floor, the shipped hotel loses 182 supported interior squares and gains 1,902 elsewhere. On levels 3 and 4 the complete supported interior masks agree. All twelve strict level-3 suites retain their entrances, suite outlines and baths on level 4. Likewise all seventeen strict level-6 suites have counterparts at the same XY on level 5. At the level 2–3 transition, three strict suites retain both their outline and bath while all three change their selected furnishing counts.

Draw one footprint for the storeys that share it. Reuse a structural bay across those floors where its entrance and bath align. Choose separately whether a particular room opens onto a balcony and which pieces of furniture it contains. Keep collision and private ownership attached to the room address when the art kit changes. [Measured floor intersections](../../local/reports/hotel-guest-plates-v30.json) · [Apartment examples with repeated upper floors](studio-apartments.md)

## Bevy implementation

The prototype pins Bevy 0.20.1. The same Rust plan supplies semantic rooms, door edges, landings, furnishings and coordinates to the headless tests and the renderer. The original asset kit maps those roles to meshes, colors and materials. [Pinned dependency](../../crates/bevy_client/Cargo.toml) · [Bevy engine](https://bevy.org/)

| Decision | Implemented rule |
| --- | --- |
| Street and parcel | Start from an existing street and sidewalk. Reserve a complete 76 × 40 parcel with a pedestrian approach. Check the prior ground, roads, entrances and dwelling footprints. Resolve eligible precincts on demand. [Regional fitter](../../crates/worldgen/src/regional/hotels/siting.rs) |
| Use and structure | Choose Grand, Broad Suites or Corner Wings from the seed and address. These families change the subdivision of whole wings and yield 119, 99 or 109 suites. They share two enclosed cores, guest floors 2–6 and a small level-7 stair headhouse. Variable hotel height remains future work. [Program selection](../../crates/worldgen/src/hotel.rs) |
| Rooms and storeys | Fix the grade uses, transfer, stair landings and openings. Fit opposite rows of suites around the public hall. Determine bay depth, bath orientation, private balcony and furnishings. Verify the physical route with solid furniture in place. [Plate compiler](../../crates/worldgen/src/hotel/plate.rs) · [Route checks](..\..\crates\worldgen\tests\buildings\hotel_storeys.rs) |
| Private state | Store each door edit by XY and signed level. Operate a closed latch from the private side. Save inside, reload, and test the same XY on a neighboring floor for independent state. [Save reader](../../crates/sandbox_world/src/save.rs) · [Stacked-latch regression](..\..\crates\sandbox_world\tests\save\hotel_guest_save.rs) |
| In-game output | Enter from the town street, cross grade, climb the transfer stairs, visit a guest bath and balcony, restore the suite checkpoint and return to the street. The client builds the visible hotel from those same occupied floors and edges. [Playable route](../../crates/bevy_client/src/hotel_demo.rs) · [Hotel renderer](../../crates/bevy_client/src/assembly_view/hotel.rs) |

Across eight Illinois-sized worlds, 133 hotels contain **14,787 suites**, comprising 12,037 single-public-entry guest–bath pairs and 2,750 balcony suites. There are 64 hotels with 119 suites, 35 with 99, and 34 with 109. The 109-suite group splits into two balcony allocations. All 14,503 surrounding building observations retained their previous building identity and housing count. Some observation windows overlap. [Regional census](../../local/evidence/hotel-context-final-v30/context.csv) · [Paired building ledger](../../local/evidence/hotel-context-final-v30/neighbor-buildings.csv)

### Where the fit is weak

**Enclosed area.** At level 2 the generated Grand has 3,024 supported squares, including 614 common outdoor terrace squares. Its 2,410 enclosed squares compare with 3,032 supported labeled interior squares in the shipped example. On levels 3–4 the comparison is 1,977 against 2,352, and on 5–6 it is 1,882 against 2,220. At grade the generated bar and kitchen use 437 and 429 squares. Their shipped counterparts use 30 and 74. Matching the suite median and total plate area can conceal large discrepancies in the public rooms. [Generated floor export](../../local/evidence/hotel-siting-final-v30/seed42-grand.tsv) · [Shipped labeled areas](../../local/reports/hotel-guest-plates-v30.json)

**Neighborhood density.** The shipped hotel's footprint has 9 surrounding buildings within 50 tiles and 46 within 150. Its nearest primary road is 5 tiles away. Generated hotels have medians of 27 and 108 surrounding footprints, with 89–156 in the 150-metre window. The illustrated metro site has 156 neighbors, a local road 4 metres from the footprint, and its nearest incident highway centerline about 478 metres away. The three road distances refer to different road classes or measurement boundaries. [Matched neighborhood audit](../../local/reports/hotel-neighborhoods-v30.json)

The Illinois USFA extract lists 45 hotels or motels reporting six stories, 32 reporting seven, and 28 reporting eight. Three of the seven-story listings have a Chicago city address. The remainder includes suburbs. The eight generated worlds average 16.625 hotels of this particular multi-storey program. Seven occupied levels plus a roof headhouse allow different real-world story-count conventions. These are contextual benchmarks for the prototype's height and settlement distribution. [Measurement rules](../../tools/hotel_location_stock.py) · [Local tabulation](../../local/reports/hotel-location-stock-v30.json) · [US Fire Administration lodging directory](https://apps.usfa.fema.gov/hotel/)

## What matches the running Java

The installed square code resolves apparent height using the first present flag in the order top north, top west, middle north, middle west, bottom north, bottom west. It clamps the in-square coordinate, takes progress toward the ascending edge and interpolates on that tread. The height anchors for a flight are 0.01, 0.3333, 0.6666 and 1 storey. The chunk-render branch adds 0.1 to the middle two. Cardinal slopes have their own calculation. Floor support preserves the cached result until invalidation. [Rust arithmetic](../../crates/compat_core/src/stairs.rs) · [Probe against the installed classes](../../tools/reference_harness/StairObservationProbe.java)

The controlled JVM corpus covers 12,032 apparent-height inputs and 768 floor-support inputs. Both Rust build profiles match all 12,800. In each of the two actual six-flight visits, all 72 actor heights matched the Rust chunk-render calculation at the measured positions. The alternative branch matched zero at those positions. [Native comparison](../../tools/capture/check_stair_walk.py) · [Repeat results](../../local/reports/hotel-stair-walk-repeat-v30.json) · [43,013-case release differential](../../local/reports/differential-release-v30.json)

In the repeat visit Rust reconstructed the complete plain-object records for the five physical doors before and after opening, nine 32-byte records and one 38-byte record. The installed compact writer assigned one previously unresolved key ID during initial sampling. The Bevy sandbox's own save format independently restored and re-emitted an archived 371-byte v29 motel checkpoint exactly. Whole commercial saves, cross-engine frames and cross-engine mixer output remain open parity targets. [Native door record comparison](../../local/reports/hotel-door-walk-v30.json) · [Archived save replay](../../local/evidence/v30-original-hotel-balcony/archive-v29.log)

The two original high-rise visits also give a repeatability baseline. Across fourteen corresponding native screenshots with the HUD intact, 8,488,603 of 27,148,800 decoded RGBA pixels differed. Of 18,008,064 overlapping raw FMOD float channel samples, 18,008,062 differed in their bit patterns from the capture start. The runs used fresh characters, different initial locks, different timing and unconstrained ambient state. Both followed the same ordered square and room sequence. These figures describe variability in that capture protocol. [Unmasked original-game comparison](../../local/reports/hotel-original-repeat-v30.json) · [Comparison tool](../../tools/capture/compare_reference_walk.py)

### What replay reproduces in Bevy

At the illustrated address the player took 360 cardinal steps and twelve flights on the round trip. The player locked the suite entrance, opened the bath, unlocked the separate balcony door, attempted to cross the rail, and reloaded from disk beside the bed. All 260 private latch states were checked on restore. Repeating the trip with the same kit and then swapping to the coastal kit reproduced the route and all 955 save bytes. The held-out metro took 406 steps and produced a 961-byte checkpoint. Both filmed buildings happen to use the Grand program. Independent furnished-route tests cover all three programs at all 133 admitted sites and 1,024 additional layouts. [Play the Bevy film](../../local/evidence/v30-hotel-final-42-survey/visit.mp4) · [Held-out address](../../local/evidence/v30-hotel-final-heldout/visit.mp4) · [Production route audit](../../local/evidence/hotel-plans-v30/production-route-audit.log)

The same executable and asset directory were also run from a separate working directory on two regional streets. At the 99-suite Broad Suites site, the highest balcony meeting the normal entry and bath-lock conditions was on level 5. The tour used that floor, climbed ten flights on the round trip and restored an 850-byte save. At the 109-suite Corner Wings site, it reached level 6, traversed twelve flights and restored an 858-byte save. At both sites the player visited the dining room and private balcony and walked back onto the original street. [Broad Suites film](../../local/evidence/standalone-hotel-v30/broad/play.mp4) · [Corner Wings film](../../local/evidence/standalone-hotel-v30/corner/play.mp4)

Ten of twelve 1440 × 900 stills matched exactly on the same-kit repeat. Six decoded pixels differed across the remaining two views. The art-kit swap changed all twelve. The repeated motion produced the same 381 sound cue IDs in the same order. Median cue onset moved by 311 samples at 24 kHz, and 1,042,750 overlapping PCM samples differed. Replaying each recording's own event clock reconstructed all 6,692,800 decoded samples across four films. Those are same-engine tests. The original-game capture supplies a separate reference for presentation. [Four films and numerical comparisons](../../local/evidence/v30-hotel-final-verification/README.md)

The workspace verification passed formatting, strict all-target Clippy and 245 tests. After adding the lower-floor tour fallback, strict workspace Clippy, compilation of all workspace tests and the complete 81-test client suite passed. The explicit eight-world site check traversed all 133 properties. A separate release audit checked 45,077,223 road or bridge positions on 1,308 links across three worlds. [Workspace run](../../local/evidence/verify-hotel-final-v30.log) · [Final client suite](../../local/evidence/hotel-final-client-tests-v30.log) · [Physical site checks](../../local/evidence/hotel-siting-final-v30/physical-tests.txt) · [Road continuity](../../local/evidence/hotel-road-audit-v30.log)

## Implementation sequence from here

1. **Fit indoor and outdoor budgets independently.** Begin with the seed-42 route and frozen guest doors. Allocate bar, dining, kitchen, public hall and service area by measured size and required adjacency. Export enclosed rooms, common exterior, private balconies and holes separately. Across the 133 current hotels, 71,810 common terrace cells (27.5%) are isolated from the hall by the same-storey walking rules. Provide a deliberate route to an occupied common terrace or classify the isolated area as roof. Recheck the existing private routes and measure the remaining enclosed-area error for every level. [Component census](../../local/reports/hotel-terrace-access-v30.json) · [Reproducible public-access audit](../../tools/hotel_terrace_access.py)
2. **Add the three-storey common-hall family under a new generator version.** Start with records 17 and 27. Reserve a grade through-hall, two physical stair lanes per transition, guest rooms at grade, and the service rooms appropriate to each program. Fit upper floors with twelve suites. Both the 36- and 48-square suite medians must be expressible, with room for the bath door and solid furniture. Check reach from the street to every hall-side guest threshold with all common doors shut. Compare the two upper floor masks and their room partitions independently.
3. **Find vacant commercial frontages in mid-density neighborhoods.** Search town and suburban approaches alongside central-city precincts. Record 50- and 150-metre neighborhood counts, the actual frontage road class, public access and every affected dwelling. Existing motor courts demonstrate that a 9/46 neighborhood is attainable in this world. Keep those sites intact while fitting a separate parcel. Compare eight worlds, including a held-out seed, against the frozen city-site baseline.
4. **Compose a tower from occupied bands.** Reserve the uninterrupted public stair first. Connect independently divided ground, middle, guest and roof programs at their actual heights. The observed lodging band starts at level 23. Verify each supported landing by walking the vertical route with elevator-labeled squares removed. A future operating elevator needs independent evidence for stops, timing, state and saves.
5. **Recheck simulation, saves, pictures and sound per milestone.** Freeze the version, seed, input route, kit, capture settings and event clock. Compare the exact bits of the supported simulation outputs and save records. For native frames and PCM, compare original-game repeats as well as same-build Bevy repeats. Record the first divergent tick, field, pixel or sample, with its capture conditions. The public educational material contains original Rust, independent diagrams, measurements and replacement assets. The game files, extracted records and original footage stay in private workspace evidence.

Before an open-source release, choose and record a license for the independently authored code and assets, include dependency notices, and verify a clean build on a second machine. The current tracked Cargo configuration names this workstation’s MSVC paths. A release should use platform toolchain discovery and allow a machine-local override. No public release has been made as part of this work.

## Reproduce

Run the generated visit from the repository root. Add the recording option to retain a native film. The original-map commands need the owner's installation and Python with Shapely 2 as described in the building-generation guide. The floor-plan illustration additionally uses Matplotlib.

```powershell
./tools/dev.ps1 -Action HotelDemo -Seed 42 -HotelAt 63728,-214184 -Kit survey
./tools/dev.ps1 -Action HotelDemo -Seed 42 -HotelAt 63728,-214184 -Kit survey -RecordVideo local/evidence/hotel-42-survey-63728--214184/visit.mp4
cargo run --release --locked -p worldgen --example hotel_floor_plan -- 42 63728 -214184 0 1 > local/seed42-hotel.tsv
py tools/draw_hotel_section.py local/seed42-hotel.tsv local/seed42-hotel.png
py tools/hotel_stair_routes.py ../Project.Zomboid.v42.22.2 local/hotel-grand.json --plates
py tools/hotel_stair_routes.py ../Project.Zomboid.v42.22.2 local/hotel-lowrise.json --plates --lodging-record 17
./tools/dev.ps1 -Action VerifyReference
```

To film the installed game, select one of the map study’s stable record numbers. The driver derives its route from the owner’s map, creates a fresh private cache, runs the game’s walk and door actions, and collects the native framebuffer and FMOD master signal. The run prints its evidence directory. The settings file from the owner’s first normal launch supplies the existing terms choice. Use the default profile or pass its path with `--settings`. [In-game capture driver and Windows prerequisites](../../tools/capture/run_hall_lodging.py)

```powershell
uv run --with "shapely>=2,<3" python tools/capture/run_hall_lodging.py ../Project.Zomboid.v42.22.2 17
```

Use record 21 for the level-25 tower walk or 27 for the building with dining at grade. To audit shared terraces on one generated floor export, run the following command.

```powershell
py tools/hotel_terrace_access.py local/seed42-hotel.tsv -o local/seed42-terraces.json
```

To play from the generated suite, copy the checkpoint and open it through the normal client. WASD moves, E operates the facing door and L changes a closed latch from its private side.

```powershell
Copy-Item local/evidence/hotel-42-survey-63728--214184/checkpoint.json local/my-hotel.json
cargo run --locked -p bevy_client --bin sandbox -- --region --resume --save local/my-hotel.json --kit survey
```
