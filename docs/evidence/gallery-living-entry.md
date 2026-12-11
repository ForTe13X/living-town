# Into the living room

Enter the third flat from the outdoor deck. The crane rug faces the door, an oak armchair stands against the wall, and a cup of tea sits on the table. From here the resident can reach the kitchen, bath and bedroom with both neighbors' doors shut. This address is on held-out seed 31122026. [Watch the native walk](../../local/evidence/v39-seated-gallery/into-the-living-room.mp4)

![The resident at the tea table inside the third flat, with a crane rug and a reading chair.](gallery-parlor-v39.jpg)

## What changed behind the door

In the installed-map sample, seven of thirteen direct gallery entrances opened into kitchens. Three opened into living rooms, two into halls and one into a lobby. This small sample motivated the new arrangement and leaves its regional prevalence uncertain. Generator v39 fits a living room at the deck edge and moves the cooking fixtures farther inside. A draw for each home varies its entry independently. The fitter spends up to two extra rows on the living room where depth permits. A return wall gives the kitchen a corner in 22 homes. A new chair needs a clear approach, including room to stand up. [Source measurements](three-shop-homes.md) · [Floor fitter](../../crates/worldgen/src/district/mixed_use/shared_gallery/three.rs)

![Upper floor at one address in v38 and v39. The first and third homes gain gallery-side living rooms, while the middle door still opens into a kitchen.](gallery-living-entry-v39.png)

Five seeds supplied 6,364 matched shops. Of 34 three-flat shops on outdoor galleries, 30 changed. All **51 living-room entries** have a reachable seat, including 13 newly placed chairs. The other 51 doors still open into kitchens. Bedroom counts and areas match the previous plans. In the two held-out worlds, 18 of 36 direct entrances open into living rooms. These counts describe the surveyed streets. [Census results](../../local/evidence/gallery-living-v39/summary.json) · [Paired inventory and physical checks](../../crates/worldgen/examples/shop_gallery_pairs.rs)

There is a cost in kitchen space. The number of clear squares adjacent to counters in the outdoor cohort fell from 204 to 182. Each counter still has its designated working side, and all 582 fixture working sides are reachable. The pictured shop keeps six clear counter sides, all six bedrooms and a 37 m² outdoor deck. Its third home is fitted with a chair, table, kitchen counter, bath fixture and two beds. [Paired plan export](../../tools/present_living_entry.py)

## What the purchased games contributed

**Project Zomboid, choosing where a small object belongs.** The compiled living-room furnishing method checks for nearby standing space and selects a support by height. A radio or television can suppress loose clutter. A separate tile-overlay method uses position to make repeatable choices. In the installed JVM, 256 test positions produced identical choices in reverse query order and in a second process. Changing only the storey changed 127 choices. The test used three original labels. [Local method observations and build hash](../../local/research/v39/observations.json)

In Bevy the table mesh supplies the support height and available surface. A lamp sits on the raised inset of the Survey table. A seed and the fixture address choose tea, an open notebook or a clear tabletop. The loose setting needs a free working side and space beside the lamp. A kit can supply its own table model and dress its own surfaces. A geometry test checks the contact heights and spacing in both built-in kits. [Table and reading chair geometry](../../crates/bevy_client/src/assembly_view/gallery_house/furnishings.rs)

**RimWorld, reusing a spatial answer.** In the supplied archive's managed assembly, `Verse.RegionGrid.GetValidRegionAt_NoRebuild` bounds-checks a cell, looks up its region and tests its validity. That prompted a review of Bevy's per-update shop queries. Stair visibility, cutaway, lighting and upper-door updates were asking the regional generator about the shop the player already occupied. They now borrow its access record from the active interior. Leaving the building drops that cache. Arbitrary-address queries still resolve through the regional generator. [Cache ownership](../../crates/sandbox_world/src/storey.rs) · [Tour benchmark](../../crates/sandbox_world/examples/active_shop_lookup.rs)

In six release-mode batches on a saved v39 tour, lookup plus stair classification took a median of about 124 µs by address and 7 ns using the occupied interior. Each batch covered 138 in-building positions 32 times. Both paths returned the same access record. This measures the query on a loaded checkpoint. Frame time also includes streaming, mesh generation and drawing. The assembly examined from `RimWorld.rar` has SHA-256 `4e61d57205944c113631234bc55136a1a7c1679667b26008bee5425bcffa1463`. [Raw batch timings](../../local/evidence/gallery-living-v39/lookup-v39-parlor.json) · [Private IL observation](../../local/research/v39/rimworld-provided/region.il)

To inspect those methods locally, point the tools at the purchased assemblies. The simulation and asset builders run from the original Rust plans and kit files.

```powershell
javap -p -c -classpath ../Project.Zomboid.v42.22.2/projectzomboid.jar zombie.randomizedWorld.randomizedBuilding.RBBasic
javap -p -c -classpath ../Project.Zomboid.v42.22.2/projectzomboid.jar 'zombie.iso.TileOverlays$TileOverlayEntry'
ildasm /text /nobar /item=Verse.RegionGrid::GetValidRegionAt_NoRebuild local/research/v39/rimworld-provided/Assembly-CSharp.dll
cargo run --release --locked -p sandbox_world --example active_shop_lookup -- local/evidence/v39-seated-gallery
```

## The textile in the game

The Survey kit uses an original image-generated hooked-wool design on a floor-sized mesh with bound edges and linen fringe. The renderer fits it to a rectangle wholly inside the entrance room and turns the motif toward the door. On the RTX 4090 the stock ComfyUI upscaler took 1.27 seconds after submission. Two cold runs yielded the same output. It smoothed the loops into ridges, so the kit uses the original texture. At 192 × 128 the mean pixel error against the reduced original was 5.75 for the neural enlargement and 0.17 for bicubic. [Texture comparison and reproduction](comfy-asset-pipeline.md) · [Asset ingredients](../../assets/kits/README.md)

## Follow the checkpoint back to the street

The 39.2-second film uses all 1,176 pictures from the held-out walk, with game sound, four chapters and optional English captions. Upstairs the resident closes and locks the third door. Both neighbors' doors stay closed and unlocked. A fresh game process restores all three states from the 568-byte save and retraces the same 72 moves back to the street. [Native route and door operations](../../local/evidence/v39-seated-gallery/shop-flat-tour.json) · [Fresh-process comparison](../../local/evidence/v39-seated-returns/heldout.json) · [Film packager](../../tools/capture/package_living_room.py)

Removing only the rug model from the Survey kit changes 42,327 pixels in the 1440 × 900 living-room view. All 207 recorded positions, 19 operations, 15 camera states, save bytes and 940,800 decoded audio samples match. [Native close-up pair](../../local/evidence/v39-rug-control/seated/05f-gallery-living-room-pair.png) · [Full comparison](../../local/evidence/v39-rug-control/seated/control-comparison.json)

## Play this address

```powershell
./tools/dev.ps1 -Action ShopFlatDemo -ShopFlatKind gallery-living -Seed 31122026 -ShopFlatAt -52345,100151 -Kit survey -HideHud
./tools/dev.ps1 -Action ShopFlatDemo -ShopFlatKind gallery-living -ShopFlatCheckpoint local/evidence/shop-flat-gallery-living-31122026-survey--52345-100151/shop-flat-checkpoint.json -Kit survey
```

The first command walks from the street to the third flat, saves upstairs, and returns to the street. The second launches the game again at the checkpoint. Seed 42 provides another visit, with an open notebook on the table and a blue chair. Its cold return covers 68 moves. A v38 checkpoint also reproduced its 68-move return on this build. [Second living room](../../local/evidence/v39-seated-returns/seed42/05f-gallery-living-room.png) · [Older save check](../../local/evidence/v39-seated-returns/v38.json). The archived `gallery-three` and `gallery-hall` demos select generator v38.


The integrated build passed workspace formatting, strict all-target Clippy, 292 tests across 54 suites, doc tests and the district inventory example. Eight tests were marked ignored. Both PowerShell commands above also ran through the normal development launcher. [Workspace results](../../local/reports/verified-workspace-v39-seated/results.json)
