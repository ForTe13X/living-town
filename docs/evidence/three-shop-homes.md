# Three homes above a shop

One stair can serve three private homes in two different ways. A resident can turn straight from the outdoor gallery into a kitchen, or pass through a shared door and a windowed hall before entering a living room. Those alternatives change the floor area, room partitions, daylight, sounds and the view through an open door. Both can be walked in the Bevy sandbox. [Watch *Above the shop* on this workstation](../../local/evidence/v38-gallery-film/above-the-shop.mp4) · [Short film captions](../../local/evidence/v38-gallery-film/above-the-shop.srt)

![Two native Bevy views and two generated upper floor plans, drawn to the same scale. Each has three private entrances and a continuous public route from the stair.](three-shop-homes-v38.jpg)

## What the installed game tells us

There are two different scales of repetition in this map. Of 9,102 records with a labeled indoor ground floor, 6,935 repeat a ground-floor partition across districts within the same use cohort. Of 2,637 buildings with both grade and first upper floors, only 125 keep the same footprint and partitions in place, 961 keep the footprint and change the partitions, and 1,551 change the footprint itself. This is why the generator chooses a storey outline and a room division separately. [Map-wide segmentation and storey study](../building-implementation-plan.md#which-decisions-can-be-learned-from-the-distributables)

The Java map loader reads room names, signed storeys, rectangle unions and building membership. The tile stream supplies walls, oriented door edges, windows and stair treads. The reference implementation can add a basement or dress a room at runtime. The shipped above-ground layouts are already resolved when they reach this loader. Their observable rules make good inputs to an independent generator. The original offline authoring decisions remain unknown. [Compiled loader, basement and furnishing analysis](../EXEC_PLAN.md#how-the-shipped-map-gets-building-variety) · [Map header reader](../../tools/building_inventory.py)

From a cohort of 106 mixed-use properties, 16 had relevant supported rear galleries. To identify a home we required one private entrance, a whole kitchen, a bathroom and at least one bedroom behind it. We closed all the private entrances in the reconstructed graph, started on a supported deck and traced public paths on that storey. Reopening one entrance had to admit its own rooms without admitting its neighbors. These checks found 35 homes. [Household test](../../tools/shop_gallery_households.py) · [Public path measurement](../../tools/shop_common_halls.py) · [Local results](../../local/reports/shop-common-halls-v38.json)

| Installation observation | Homes | First room inside the private door | Two bedrooms |
| --- | ---: | --- | ---: |
| Door opens directly off the deck | 13 | 7 kitchens, 3 living rooms, 2 halls, 1 lobby | 3 |
| Door opens off an indoor common hall | 21 | 21 living rooms. Every route also crossed a shared swing door from the deck. | 11 |
| Same-storey approach unresolved | 1 | Unclassified | — |

Two observed decks each served exactly three hall-side homes. In a fresh run of Build 42.22.2 a protected character climbed from grade, crossed the common entrance, visited each of three living rooms with the other private doors shut, then returned to the street. The run recorded 21 waypoints, 12 door-state checks in both directions and two research unlocks. From the same hall position, the engine reported the third living room hidden, then visible, then hidden as its door opened and closed. The monitored neighbor stayed hidden. There were 114 visibility and lighting observations. [Original in-game walk, local recording](../../local/reference/runs/gallery38-hall-20261119-200726-aa1664/walk.mp4) · [Door and sight readings](../../local/reference/runs/gallery38-hall-20261119-200726-aa1664/controls.json) · [Capture driver](../../tools/capture/run_shop_common_hall.py)

The same walk supplied 132 wall-distance, 66 interior-sound and 66 footstep-surface comparisons. Rust reproduced all 264 reference outputs on the recorded inputs. An intentionally corrupted output was detected in each family. These tests establish exactness for the selected rules. Original-game PCM and whole-save byte identity remain open targets. [Wall distances](../../local/reports/v38-original-wall-distances.json) · [Interior sound](../../local/reports/v38-original-interior-sound.json) · [Footstep selection](../../local/reports/v38-original-footstep-surfaces.json)

The fixed-camera comparison also exposes a visual difference. In the installed game a previously explored room can retain light after the door closes and its live visibility flag turns false. The Bevy cutaway hides the private room again. The three doorway states reproduce the selected visibility transition, while the rendered images follow different room-memory and lighting behavior. [Closed, open and reclosed in both games, private local comparison](../../local/evidence/v38-gallery-verify/stationary-door-final.jpg)

## How to build the variation

The Rust workspace gives each part of this experiment an owner. `worldgen` computes supported cells, openings and stable home addresses. `sandbox_world` applies player actions and reloads the state at those addresses. The client uses Bevy 0.20.1 to place entities, light the rooms, resolve glTF models and record frames. The reference comparator runs separately so the sandbox can run from its own generated data. [Client entry point](../../crates/bevy_client/src/bin/sandbox.rs) · [Pinned dependencies](../../crates/bevy_client/Cargo.toml) · [Bevy engine](https://bevy.org/)

1. **Start with an occupied street address.** Fit the new family only to an existing two-home shop. Keep its shop, stockroom and stair. A stable hash of the seed and shop location chooses among feasible fits. A site that fails the fit keeps its previous plan. [Three-home fitter](../../crates/worldgen/src/district/mixed_use/shared_gallery/three.rs)
2. **Reserve the entrances before dividing the floor.** Anchor two party walls around three bands, giving each at least six clear columns. Constrain the middle band around its previous door. A sufficiently deep parcel can carry a short deck and an L-shaped indoor hall. Its shared swing occupies the old first threshold, and that home's new threshold moves farther inside. The exterior alternative continues the deck past all three private entrances. [Gallery and hall assembly](../../crates/worldgen/src/district/mixed_use/shared_gallery/three.rs)
3. **Fit the rooms to each band's width and depth.** Hall-side homes enter through living rooms. Direct-gallery homes currently enter through kitchens. Move a bath against a side wall where a deeper plan permits it, or divide the sleeping area into two individually entered rooms. Interior doors, exterior window edges and supported floor cells have separate representations. This makes it possible to test where a window faces and what a closed door isolates. [Floor and opening definitions](../../crates/worldgen/src/storeys.rs)
4. **Furnish the successful plan.** Assign beds, plumbing, counters and other fixtures a position and a usable side. Route to that side after placing every prop. The art kit supplies geometry and materials by role. A quilt, pot or framed print can change independently of partitions, collision and saved door identity. The surveyor's articulated gait follows actual movement. [Visual kit and build inputs](../../assets/kits/README.md) · [Surveyor](../../crates/bevy_client/src/explorer_figure.rs)
5. **Test from the public side.** Close the business and stockroom, walk the stair and operate each entrance with its neighbors shut. Check every reachable private cell, doorway, window and fixture approach. Save with different states at the three entrances, restore in a new process and repeat with the other kit. Use one fixed camera to inspect the open-door sightline. [Geometry and reachability proof](../../crates/worldgen/examples/shop_gallery_pairs/proof.rs) · [World-state regressions](..\..\crates\sandbox_world\tests\save\three_shop_flats.rs) · [Native tour](../../local/evidence/v38-gallery-final-hall/shop-flat-tour.json)

## How much variety this produced

![Two upper storeys fitted to the same 418-cell footprint, with private rooms and public routes at the same scale.](same-shop-footprint-v38.png)

**Hold the ground footprint constant.** A development-seed hall and a held-out outdoor gallery occupy the same 418 ground cells inside a 24 × 18 m bounding box. Each has the same 14-cell setback. The grade room or structural role changes on 81 cells. Upstairs they occupy 392 and 383 cells respectively. Across the 396 cells occupied by either upper storey, 107 change structural cell type or presence, rising to 230 when room use is counted. The hall fits two, one and two bedrooms. The deck fits one, two and one. This measures physical segmentation while controlling for the building outline. [Matched pair at full resolution](same-shop-footprint-v38.png) · [Plot and data checks](../../tools/present_fixed_shop_footprint.py)

Across five seeds and 240 matched 400 × 400 m neighborhoods, 6,364 shops had a previous and current plan at the same stock location. Of the 231 existing two-flat shops, 68 gained a third home and 163 kept two. The 68 properties have 58 distinct grade footprints and **68 distinct upper partitions**. All 6,296 other shop plans matched their prior version. The two held-out seeds contributed 30 of the additions across 2,551 shops. [Five-seed census](../../local/reports/three-shop-flats-v38.json) · [Paired inventory](../../crates/worldgen/examples/shop_gallery_pairs.rs)

| New program | Shops | One-bedroom homes | Two-bedroom homes | Entrances into living rooms | Reachable fixture work sides |
| --- | ---: | ---: | ---: | ---: | ---: |
| Open gallery | 34 | 76 | 26 | 0 of 102 | 569 of 569 |
| Common hall | 34 | 65 | 37 | 102 of 102 | 580 of 580 |

The 34 enclosed halls contain 264 window edges opening to exterior air. The plan drawing shows seed 42. Its gallery homes have two, one and one bedrooms. Its hall homes have one, two and one. Wider shops sometimes fit a second bedroom, but bedroom count also depends on where the wet room and entrances fit. [Export the occupied floor](../../crates/worldgen/examples/shop_floor_plan.rs) · [Draw the paired plans](../../tools/present_gallery_homes.py)

**Follow-up in v39.** The [living-room entry study and native walk](gallery-living-entry.md) complete the following v38 acceptance test. In v38 the generated direct entrances all enter kitchens, while 6 of 13 source entrances opened onto another room. The generator also produces fewer two-bedroom hall homes than the observed sample (37/102 versus 11/21). Introduce a living-room entry for direct-gallery homes on the same parcel and stair, then measure whether it crowds the kitchen work side or shortens the bedroom. Accept it when one held-out home can be entered with both neighbors shut, every fixture remains usable, and a fresh process restores all three entrances. The small source sample supplies comparison cases and leaves regional prevalence uncertain.

## Watch a resident's route

The 49.9-second film starts at the shopfront. The open gallery appears at 15 s. A second, continuous take reaches the common hall at 21 s, holds the camera at a private door as it opens at 26 s, and shows the bed, kitchen and bath at 30–35 s. The resident reloads upstairs at 37 s and closes the same door again at 41 s. The recorder captured 1,497 game frames at 1440 × 900 and 30 fps. The optional lossless audio track reproduces all 1,197,600 selected game-mixer samples exactly. The film uses the original Bevy rooms and replaceable furnishings. [Film](../../local/evidence/v38-gallery-film/above-the-shop.mp4) · [Labeled frames](../../local/evidence/v38-gallery-film/contact-sheet.jpg) · [Source intervals, decoded video checks and audio hashes](../../local/evidence/v38-gallery-film/edit.json) · [Edit script](../../tools/capture/edit_gallery_film.py)

The installed game supplies a separate 61.5-second walk. Earlier cold loads of two properties also let Rust reproduce seven serialized native door records, 242 bytes across five chunk files. Those records and the 264 native comparisons above have byte- or value-level checks. The Bevy save uses its own format, and the replacement art and audio have independent output baselines. [Native game walk](../../local/reference/runs/gallery38-hall-20261119-200726-aa1664/walk.mp4) · [Native save-byte experiment](rear-shop-courts.md)

In two independent final Bevy hall recordings, the serialized route, checkpoint, all 220 timed cues, all 1,073,600 PCM samples and all 19 native stills matched. Of the 1,342 moving frames, 1,318 matched bit-for-bit before encoding and 1,302 matched after H.264 decoding. The first decoded difference covered 16 pixels in a 5 × 4 box where the exterior wall trim meets the grass. The exact rendering cause remains unresolved. Equal-input lossless and H.264 controls agreed on repeat encoding. Some divergence therefore occurs during gameplay rendering, before the codec. [Raw and decoded comparison](../../local/evidence/v38-gallery-verify/differences-final.json) · [Magnified pixel locations](../../local/evidence/v38-gallery-verify/final-difference-locations.jpg)

Switching from Survey to Coastal changed all 19 stills while retaining identical route bytes, checkpoint bytes, cue timing and PCM. A fresh process loaded the final checkpoint in the third flat and reproduced the 81-step return to the street, including the descent. Separate walks covered both access patterns on a held-out seed and a return from a v36 checkpoint. The final workspace run passed 288 tests in 54 suites, with eight ignored, plus doc tests, formatting and strict all-target Clippy. The 15/30 fps codec test was also run explicitly. [Final native comparisons](../../local/evidence/v38-gallery-verify/results-final.json) · [Held-out and archived walks](../../local/evidence/v38-gallery-verify/results.json) · [Workspace verification](../../local/reports/verified-workspace-v38-final/results.json) · [Codec verification](../../local/reports/v38-final-codec.log)

## Run it

These commands start the actual Bevy client in the two streets shown above. The automated walk uses the sandbox's movement, stair, door, save and audio systems. The recorder takes frames from the game and mixes its sounds on the same clock. F8 toggles the HUD. F12 takes an in-game screenshot.

```powershell
./tools/dev.ps1 -Action ShopFlatDemo -ShopFlatKind gallery-hall -Seed 42 -Kit survey -HideHud -FixedCapture -RecordFps 30 -RecordVideo local/evidence/hall-42.mp4
./tools/dev.ps1 -Action ShopFlatDemo -ShopFlatKind gallery-three -Seed 42 -Kit coastal
cargo run --release --locked -p worldgen --example shop_floor_plan -- --street-block 38 42 45284 -39208 80105 -99107
```

Seed 31122026 offers a second pair. Use `-ShopFlatAt 20233,-110742` for its common hall and `-ShopFlatAt -85892,-164025` for its outdoor gallery. The sandbox has a versioned, independently defined save format. Local source measurements and captured game material live under `local/`. The generator, test procedures, original illustrations and replacement kit can be studied directly in this repository. [Educational implementation plan](../building-implementation-plan.md)

To repeat the installed-map measurement on this workstation, use the map-analysis Python environment with Shapely. The two private files carry intermediate property and door positions. The last command records from the installed game with its own game window and mixer in a fresh research cache. It reads the existing player settings for the accepted terms version. [Native driver](../../tools/capture/run_shop_common_hall.py) · [Recording and listener controls](../../tools/capture/run_hall_lodging.py)

```powershell
$gameRoot = '../Project.Zomboid.v42.22.2'
$mapPython = './local/frontage-analysis-env/Scripts/python.exe'
& $mapPython tools/shop_gallery_households.py $gameRoot local/reports/gallery-counts.json --private local/reports/gallery-addresses.json
& $mapPython tools/shop_common_halls.py $gameRoot local/reports/gallery-addresses.json local/reports/hall-counts.json --private local/reports/hall-addresses.json
& $mapPython tools/capture/run_shop_common_hall.py $gameRoot local/reports/hall-addresses.json --settings ./local/reference/game-cache/options.ini
```
