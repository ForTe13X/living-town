# Where the sofa faces

![A generated house and upstairs flat with fitted television furniture](television-rooms-v56.jpg)

A detached house has a timber television stand, a separate coffee table holding the resident's belongings, and a sofa facing the screen. An upstairs flat uses the stand as its only low table. A third house has a self-contained floor console. In all three the room, furniture, working sides, resident and inventory come from the ordinary world generator. [Watch the installed game and Bevy](../../local/evidence/focal56/comparison/native-living-room-comparison.mp4) · [Bevy house with sound](../../local/evidence/focal56/release/house/visit.mp4) · [Bevy flat with sound](../../local/evidence/focal56/release/suite/visit.mp4)

## How to fit the room

1. Start with the connected living room, its doors, stairs, existing furniture and operable window curtains. Choose the primary seat independently of any end cabinet. Preserve each cushion's approach and at least one reachable operating side for every new solid fixture.
2. Choose whether the room has a screen and whether it sits on a low timber stand or in an integral console. Search forward from the cushions and test whether the visible side of the screen faces back toward a seat. In a house, search around a three-tile viewing distance. In a repeated flat, start around two. An independently usable coffee table can occupy part of the viewing area. A low stand already counts as a low table.
3. Store the fixture, orientation, seating group and support type on the actual storey. The renderer, collision checks, inventory, television controls and residents consume that same placement. Registered fringe, tract and urban-link houses, conventional apartments, studio towers and flats over mixed-use shops exercise different routes into the building system. Empty seating data preserves the archived structural fingerprints. [Room fitter](../../crates/worldgen/src/furnishing/seating/focal.rs) · [World and access tests](..\..\crates\worldgen\tests\buildings\focal_furniture.rs)

## Measured arrangements

An in-game review exposed two silhouette problems. Two upholstered proxy chairs beneath a window merged into one solid block, and the picture-light shade crossed the middle of a framed print. The loose domestic seats now use an open spindle back, and the shorter light sits above the frame. On the glass coffee table, removing two cloths and a notebook reveals the tabletop and its joinery. [Same-camera chairs and picture light](../../local/evidence/focal56/art/release/chair-and-picture-light.jpg) · [Stocked and empty glass surface](../../local/evidence/focal56/art/release/glass-table-stock.jpg) · [Before and after in three rooms](../../local/evidence/focal56/art/release/matched-v55-v56.jpg)

The two-seed audit covers 64 fringe-house living rooms, 208 studio rooms, 16 tract rooms and 16 urban-link rooms. The installed comparison covers selected detached-like and repeated-unit buildings identified from packed room footprints and kitchen counts. One large March Ridge building materially affects the pooled studio incidence. Counts below use sofa rooms or sofa observations as labelled. The playable visits were chosen to show different arrangements. [Source definitions, placement distances and ties](../../local/reports/seating55/source/focal-layout.md) · [Generated counts, controls and selection](../../local/reports/focal56/world/README.md)

| Measure | Installed houses | Generated fringe houses | Installed repeated units | Generated studios |
| --- | ---: | ---: | ---: | ---: |
| End support / sofa rooms | 95/497 | 10/59 | 9/192 | 3/68 |
| Room has a TV and low table / sofa rooms | 433/497 | 50/59 | 186/192 | 64/68 |
| Additional low table / rooms with TV and low table | 211/433 | 18/50 | 36/186 | 6/64 |
| Nearest TV directly ahead / sofas with a TV | 451/501 | 55/62 | 181/191 | 59/65 |
| Median cushion-to-TV distance, tiles | 3 | 3 | 2 | 2 |
| Median distance to a separate low table, tiles | 1 | 2.5 | 1 | 2 |

After fitting the rules, seed 80483 supplied another 152 living rooms. End supports occurred in 6 of 31 fringe-house sofa rooms and 1 of 33 studio sofa rooms. The median screen distances remained three and two tiles. The TV lay directly ahead in 28 of 30 fringe sofa observations and 31 of 33 studio observations. One studio sofa had the room's screen beside or behind it. The individual sightline check determines whether a resident can watch from that particular cushion. [Held-out census and full access test](../../local/reports/focal56/world/holdout-80483.txt)

Version 55 put an end cabinet in all 57 fringe and all 64 studio sofa rooms sampled. The largest remaining distance difference concerns the separate coffee table. In Muldraugh an installed-game character walked around a two-square low table and occupied the adjoining cushion. The Bevy fitter currently preserves a clear front square at every cushion. Supporting tested side approaches would permit closer and wider tables without trapping a seated resident. [Native approach and occupied cushion](../../local/reports/focal56/source/README.md)

## Controls, simulated viewers and saved state

Stand on a reachable square beside a set. **V** switches the power, **Y** tunes the next station, and **− / +** changes the volume. The glazed picture tube displays dark glass when off, a test card during a gap, and a different original picture for County Weather, Local Eight and Studio Sessions. Switch and tuning sounds and short station identifiers play through the normal game audio pipeline. The signal follows the world clock. Nearby listeners hear it across connected open floor and doorways. The installed sets tested had ten presets. Remote controls, mains failures and the installed broadcast schedules remain separate implementation work. [Original meshes and surface construction](../../tools/art_pipeline/build_focal_furniture.py) · [Screen artwork](../../tools/art_pipeline/focal_broadcasts.py) · [Shared device state and acoustics](../../crates/sandbox_world/src/television.rs)

During a household break, a resident can choose a cushion with a view of a live station. The ordinary resident inspector identifies what they are watching. Muting preserves the picture. Switching off, a broadcast gap, or an obstructed view ends the watching observation. In a house on seed 170219, Tess Reed took the nearer west-facing armchair at tick 1 with the set off. From the same save with Local Eight on, she reached the north-facing sofa at tick 3. The normal camera captured each pose two ticks after she settled. The stair rail partly occludes her lower body in the sofa view. [Matched native poses](../../local/evidence/focal56/watching-verification/seat-choice.png) · [Observed seats and station](../../local/evidence/focal56/watching-verification/seat-choice/native-observations.json) · [Break destination selection](../../crates/sandbox_world/src/inhabitants/simulation.rs)

| Visit | Public road to entrance | Physical arrangement and resident |
| --- | ---: | --- |
| Fringe house, seed 170219 | 18 tiles | Yuri March sits across from the stand and a separate stocked coffee table. Seated at the tick-6 checkpoint, standing at tick 18. |
| Private upstairs flat, seed 170219 | 7 tiles, then ordinary stairs | Yuri Calder sits across from the low stand. There is no separate coffee table. Seated at tick 7, standing at tick 20. |
| Second house, seed 191 | 34 tiles | Alma Lane sits across from an integral television console and separate coffee table. Seated at tick 13, standing at tick 25. |

At each address the player switched on, changed channel, set the gain to 0.6, switched off, cold-loaded, and switched back on. The original binary32 volume bits `0x3f19999a` survived in both powered and unpowered saves. In the two houses the player also took and returned one of the two pieces of cloth on the coffee table. All three seated saves replayed with identical people, device state, audible station and serialized sandbox bytes for the next 24 ticks. The compiled Java study and two independent original-game cold launches also retained channel and volume at 0.6. The sandbox uses its own saves, station schedules, pictures and audio. Cross-engine save, frame and sample parity remain unverified. [House record](../../local/evidence/focal56/checkpoints/house/visit.json) · [Flat record](../../local/evidence/focal56/checkpoints/suite/visit.json) · [Console record](../../local/evidence/focal56/checkpoints/console/visit.json) · [Installed classes and native device observations](../../local/reports/focal56/source/README.md)

```powershell
cargo run --release --locked -p sandbox_world --example focal_visit -- local/focal/house 170219 house
cargo run --release --locked -p sandbox_world --example focal_visit -- local/focal/suite 170219 suite
cargo run --release --locked -p sandbox_world --example focal_visit -- local/focal/console 191 console
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/focal/house/v56/controls-off.json --kit survey --hide-hud --walkthrough 13 --capture-fixed --record-fps 15 --record local/focal/house/visit.mp4 --capture local/focal/house/frames
cargo test --locked -p worldgen --test focal_furniture
cargo test --locked -p sandbox_world --test focal_visit
```

The native walkthrough records the player's actions at the real set. The private comparison includes the two original-game rooms and uses each game's own audio. [Edit timings and native captures](../../local/evidence/focal56/comparison/README.md)

Two fresh runs of the final house client agreed on the complete input, simulation observations, movie clock, and all 313,600 decoded mono PCM samples. Of 196 raw GPU frames, 86 were byte-identical. After H.264 encoding, 15 decoded frames matched exactly and overall SSIM was 0.999702. [Cold replay measurements](../../local/evidence/focal56/release/repeat/verification.json)

The integrated release at `43c7395` passed 446 tests across 83 harnesses, with eight ignored. Workspace doctests, formatting and strict Clippy checks passed. [Full verification](../../local/reports/focal56/suite/43c7395/report.json)

## Applying the method to lodging

The installed lodging study found 765 labelled guest rooms at 27 sites, including 393 rooms with a uniquely associated bathroom and classified access. Corridor-access suites had TVs in 257 of 274 rooms and paintings in 58. Guest rooms entered from outdoors at grade had TVs in 46 of 71 and paintings in 45. For upper outdoor approaches the counts were 25 of 48 and 22 of 48. Median bed-to-TV distances were four, two and three tiles respectively. Of 48 repeated suite shapes equivalent under rotation or reflection, 21 varied in their furniture counts.

Use the existing hotel corridor, motel court or upper exterior approach to select the guest-room program. Fit the bed, bedside storage, privacy door and bathroom working sides, then derive the screen position from the bed and vary wall art independently. The next play check should take a guest and a linen worker to different destinations along the same corridor and reload an occupied room. The measurements describe the installed distribution. Implementing this lodging pass remains open. [Room counts, real properties, floor strata and native witnesses](../../local/reports/focal56/lodging/README.md)
