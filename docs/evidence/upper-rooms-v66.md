# Upper homes, stairs and furnished rooms

Generator 66 fits a landing in an attached house and a private sitting room above commercial premises. A household can browse the landing shelves. Upstairs residents use the sofa, rug, low table, TV and plant arrangement through the usual dwelling and inventory systems. Original meshes and procedural materials supply the visible objects. [Implementation plan](../building-implementation-plan.md)

![Native Bevy views of two occupied flats and a landing before and after emptying its shelves](upper-rooms-v66.jpg)

[Private installed-game and Bevy side-by-side](../../local/evidence/upper66/installed-and-bevy.jpg) · [Walk in from the shopping street](../../local/evidence/upper66/final/over-shop-street/visit.mp4) · [Resident at the shelf](../../local/evidence/upper66/final/resident/visit.mp4)

## What the installed game showed

Two upstairs rooms each measured 22 squares. In March Ridge the stair arrived directly in the room. Two high wooden shelves stood side by side along one wall. The other example, above commercial premises in Rosewood, contained a blue sofa, chairs, a TV, low tables, lamps, paintings and a cast iron plant. The ground property contained a café, pawnshop and three kitchens. Both buildings were visited from the street in the installed game. Those observations include one research door clearance in March Ridge and two in Rosewood. [Signed properties, doors and stairs](../../local/reports/home65/zoning/next-native-pair.json) · [Reference walks](../../local/evidence/home65/zoning/street-to-upper.jpg) · [Packed floors, walls and furniture](../../local/reports/upper66/finish-inventory.json)

The packed March Ridge sample covered 168 direct upstairs landings in 28 properties, all 22 squares. Seventy-eight had two high shelves and 90 had none. Every pair was adjacent and faced the same direction. In the Rosewood sample, 38 upper sitting rooms across five properties had no direct stair arrival. Thirty had no high shelf, five had one, and three had two shelves separated by two or four tiles. [Landing survey](../../local/reports/upper66/landing-inventory.json) · [Sitting-room survey](../../local/reports/upper66/sitting-inventory.json)

| Room feature | Installed sample | Bevy, six development seeds | Bevy, held-out seed 99173 |
| --- | ---: | ---: | ---: |
| Direct landing with two adjacent high shelves | 78 / 168 | 74 / 168 | 7 / 23 |
| Direct landing with a clear wall | 90 / 168 | 94 / 168 | 16 / 23 |
| Sitting rooms with zero / one / two high shelves | 30 / 5 / 3 | 74 / 14 / 3 | 12 / 8 / 0 |
| Sitting room with a plant | 35 / 38 | 86 / 91 | 17 / 20 |
| Sitting room with a wall print | 29 / 38 | 70 / 91 | 17 / 20 |

The 168 generated landings belong to 48 attached rows and all measure 22 squares. The 91 generated sitting rooms belong to 65 low-rise properties. Their median area is 24 squares, compared with 33.5 in the source sample. The combined seating, television, low-table, greenery and painting arrangement occurs in 32/91 generated sitting rooms and 21/38 installed rooms. The comparison counts each room once. The Rosewood sample contains five properties. Only one of them is the measured café and pawnshop building. The generated sample selects private dwellings over shops. Comparing the pooled rates alone cannot establish how closely the mixed-use buildings match. [Seed-level measurements](../../local/reports/upper66/fit/fit.json) · [Reproducible regional census](../../crates/worldgen/examples/upper_home_census.rs)

## Generating and rendering the rooms

The row layout follows the real upper stair landing into the passage, adjusts the bedroom partition for clearance, and preserves the return to the stair and the private doors. Eligible wall squares require continuous support and usable floor in front. The inventory and visible boards stay on the same signed storey and the resident can walk under the wall fitting. A private sitting room must belong to an upstairs dwelling over a registered ground shop. The fitter reserves the circulation and seating first, then assigns the TV, rug, table, paintings, greenery and optional separate ledges. [Room fitter](../../crates/worldgen/src/furnishing/upper_home.rs) · [Geometry and access tests](..\..\crates\worldgen\tests\buildings\upper_home.rs)

Other building programs assign small items to the surfaces used for them. The office puts a computer, keyboard and paperwork on the clerk’s side of the counter. A bonsai can stand on the cabinet beside a waiting seat. Staff can find stoneware mugs at the break counter, and a bookcase carries removable volumes in the records room. The upper-home fitter draws on this same distinction between an object’s support, its use and the visible stock. [Office, bookcase and counter walkthrough](room-dressing-v54.md) · [Household planting](household-plants-v65.md)

Narrow jointed boards continue under the furniture and stop at the stair opening. Cream limewash wraps the upper landing and the stairwell. Russet boards and small-pattern wallpaper distinguish the sitting room. A separate frame, glazing, furniture silhouettes and upholstered seats carry the visual emphasis. The surface builder paints the wood grain, staggered joints, plaster and paper from scratch. [Surface generator](../../tools/art_pipeline/build_upper_finishes.py) · [Furniture and artwork generator](../../tools/art_pipeline/build_upper_rooms.py)

## Walk the generated properties

From the repository root, export a fresh regional visit and resume at its street entrance. The exporter also writes the reached room checkpoints and a matched generator 65 visit. Run the same two commands with `local/visits/shop66 42 shop 62890,-212215` and `local/visits/shop66/street.json` to enter the over-shop flat.

```powershell
$env:BEVY_ASSET_ROOT = (Get-Location).Path
cargo run --release -p sandbox_world --example upper_home_visit -- local/visits/row66 42 landing 52008,-213124
cargo run --release -p bevy_client --bin sandbox -- --region --resume --save local/visits/row66/street.json --kit survey
```

In the inventory panel, Tab selects a reachable fixture. Brackets select a shelf item and T takes one. Comma and period select a carried item and R returns it. The ten recorded routes passed all 133 stops. Across 100 Rust test harnesses, 511 tests passed and eight were ignored. Formatting, strict Clippy and the documentation checks passed. [Native route receipts](../../local/reports/upper66/release.json) · [Workspace verification](../../local/reports/upper66/suite/a1ce58e/combined-report.json)

## Objects, custody and household activity

In 40 normal transfers in the installed game, the mounted shelving retained its wooden boards at zero items and changed its contents overlay at one and seven individual objects. Both bays had a capacity of 15 by weight. The four objects on one side weighed 2.0 in total. The eight on the other weighed approximately 4.6. A newspaper, two separate copies of one magazine, a picture book, album, music disc, player, cassette and snow globe were among the objects handled. The compiled Java container methods check weight and capacity. The overlay method reads the number of item instances, including separate copies of the same title. The normal transfer action supplied timing, and the in-game inventory confirmed the count thresholds and persistent identities. [Container bytecode](../../local/reports/upper66/zombie.inventory.ItemContainer.javap) · [Overlay bytecode](../../local/reports/upper66/zombie.iso.ContainerOverlays.javap) [Transfer trace with native item IDs, weight, timing and pictures](../../local/evidence/upper66/source/receipt.json) · [In-game contact sheet](../../local/evidence/upper66/source/shelf-occupancy.jpg)

The Bevy inventory tracks the origin and per-title copy number for these goods. Only items away from their generated origin require a saved movement record. Loading reconciles those records against the fixture and bag counts, checks the weights and rejects duplicated or impossible copies. Crossing a display threshold changes the visible books and media. Returning a single newspaper to a partly occupied shelf normally leaves its arrangement intact. Interactive actions reach to the selected tier, take time proportional to item weight, can be interrupted by stepping away and use independently synthesized shelf and bag sounds. The comparison covers neutral personal-inventory transfers. [Shelf stock and weights](../../crates/sandbox_world/src/stock/wall_shelf.rs) · [Copy validation](../../crates/sandbox_world/src/stock/copies.rs) · [Player transfer](../../crates/bevy_client/src/gameplay/wall_transfer.rs)

Household breaks check for reading material and a reachable working side. A resident can open an unlocked interior door within the dwelling and face the shelf to browse. On seed 42, Theo Bell arrived from his bedroom on tick 31. On the held-out seed Tess Hale arrived on tick 7 from a different direction. With both shelves empty, neither household browsed during its matched 72-tick observation. Each occupied case was resumed for 24 ticks with identical saves. Ten visitor cases have a same-address generator 65 control, including the former geometry and inventory. [Visitor, cold-load and private-door receipts](../../local/reports/upper66/visits/summary.json) · [Runnable visitor](../../crates/sandbox_world/examples/upper_home_visit.rs)

## Image, sound and replay measurements

A fixed-camera comparison measures the pixels that change when the same shelves go from stocked to bare. On the two installed boards the goods span 82.6% and 79.4% of the visible width. The rebuilt shelves reach 81.9% and 79.0%. The changed area is 46.4% and 42.5% in the final Bevy frame, against 41.0% and 41.4% in the installed game. The comparison uses original, independently authored art on the Bevy side. [Crops, masks and measurement limits](../../local/reports/upper66/art/visual-reading.md)

For 16 half-weight book and magazine transfers, the installed game’s median elapsed time to custody was about 0.537 seconds on take and 0.534 on return. At a 15 fps sample cadence, Bevy first showed the corresponding changes at 0.567 and 0.533 seconds. The original recording includes stereo ambient sound. The Bevy capture contains synthesized handling and footsteps. [Timing methods and decoded audio](../../local/reports/upper66/visits/action-comparison.json) · [Installed shelf transfers](../../local/evidence/upper66/source/cross-shelves.mp4) · [Bevy transfers](../../local/evidence/upper66/final/loan/visit.mp4)

Two fresh Bevy processes replayed a 17-stop loan that moved four distinct copies between the two shelves and back. The signed route, all checkpoint saves and all 601,600 decoded audio samples matched exactly. Of 376 raw frames, 209 matched byte for byte. The 1440×900 stop images differed by at most two pixels each. A third process resumed the actual captured seven-item checkpoint and matched all nine remaining inventory observations, including copy IDs, weights and overlay state. A closed bedroom door hid every changed stock pixel in a 22,792-pixel shelf crop. Opening the same door revealed 5,493 changed pixels. These byte comparisons use Bevy’s own save format. [Fresh-process replay](../../local/reports/upper66/replay.json) · [Mid-loan continuation](../../local/evidence/upper66/release-visits/recorded-loan-at-seven/result.json) · [Door and sight comparison](../../local/reports/upper66/art/privacy/obstruction.json)

A fresh build from the `main` checkout repeated the three-stop resident visit. The route, four save files and 571,200 decoded audio samples matched the release capture. All 357 raw frames differed. At the three stops the two 1440×900 images differed in four, three and three pixels, with a maximum channel difference of five on a 0–255 scale. [Native walk from main](../../local/evidence/upper66/main-native/visit.mp4) · [Replay measurements](../../local/reports/upper66/main-replay.json)

## What remains visible at district scale

| Matched property | Occupied grade area in squares | Neighbors within 50 squares | Outside threshold to road in squares |
| --- | ---: | ---: | ---: |
| March Ridge row, six kitchens | 342 | 5 | 6.5 |
| Generated row, four dwellings | 296 | 12 | 3.5 |
| Rosewood café and pawnshop | 233 | 10 | 12.5 |
| Generated shop with private flat | 110 | 10 | 1.5 |

The over-shop example matches the neighbor count, but its smaller parcel puts the door close to the road and leaves less room for a sitting group. Those differences are visible on the walk from the sidewalk. [Property and outside-threshold measurements](../../local/reports/upper66/fit/README.md) · [Fourteen generated street approaches](../../local/reports/upper66/fit/district.json)

**The clearest interior difference is the wall behind the TV.** In Rosewood, windows and family pictures draw the eye toward the sitting group. The 22-square corner room has two north and two west window edges. A solid square of west wall backs the TV and family pictures, and another carries a floral print. Across the same property, a 72-square room has two east-facing window edges and a 48-square room upstairs has none. Five painting layers occupy an eight-square stretch of west wall in that windowless room. The demonstrated Bevy flat has one registered exterior window, and its small group of pictures is around the corner from the main wall. A corner flat and a windowless room in the same property would make a useful paired check. [Side-by-side native captures](../../local/evidence/upper66/installed-and-bevy.jpg) · [Measured coordinates and wall runs](../../local/reports/upper66/frontage-anchor.json) · [Matched generated properties](../../local/reports/upper66/pair-windows.tsv)

The broader census shows where the generator repeats. Every one of the 168 March Ridge landings has one exterior window edge. All 168 generated development landings and all 23 held-out landings have two. In Rosewood, 30 of the 38 upper sitting rooms have at least one. Among the 91 generated over-shop sitting rooms, 38 have none, 42 have one and 11 have two. The held-out seed has windows in 11 of 20 sitting rooms. Here an exterior edge borders space outside the owner's occupied floor footprint. A balcony or adjacent building can still obstruct the view. [Installed room census](../../local/reports/upper66/windows.json) · [Generated room census](../../local/reports/upper66/generated-windows.json)
