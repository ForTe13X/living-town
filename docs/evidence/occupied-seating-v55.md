# Living rooms people can use

![Furnished rooms seen from the ordinary Bevy player camera](occupied-seating-v55.jpg)

The pictures show two detached houses and an occupied upstairs flat. The house rugs and the exposed boards in the flat came from the room fitter. All three comparison views retain the same player tile, storey and tick across the two generator versions. [Matched v54 and v55 game frames](../../local/evidence/seating55/art-final/matched-seating-v54-v55.jpg) · [Installed game beside Bevy](../../local/evidence/seating55/art-final/private-installed-vs-bevy.jpg) · [Native frame receipts](../../local/evidence/seating55/art-final/receipts.json)

In a detached house, a resident rests on one cushion of a two-place sofa. The other cushion has its own position, and the rug leaves the floor in front of both seats open. In an upstairs flat, the player can climb from the street, enter the resident's unit, take a notebook from the side cabinet, and return it after reloading. The living-room grouping sits inside a generated floor plan. Doors, stairs and other residents still determine how the player reaches it. [Reproduce the two visits](../../crates/sandbox_world/examples/lounge_visit.rs) · [Installed rooms and compiled-Java observations](../../local/reports/seating55/source/README.md)

## What the installed game supplies

Across 1,758 labelled living rooms in 45 selected map cells, all 1,104 reconstructed sofas occupy two squares. Seven inspected sofa components in three native visits each exposed one seat. In March Ridge the player used one cushion, and the adjacent cushion remained available. The compiled Java registers seats per sprite component, searches permitted approach directions and aligns the actor to the chosen object. The Bevy implementation uses one front approach per cushion. Side approaches and the original animation offsets remain comparison targets. [Native seating views](../../local/evidence/seating55/source/installed-seating-ensembles.jpg) · [Compiled method inventory and hashes](../../local/reports/seating55/source/compiled-methods.json)

The distribution matters as much as the catalogue. The Muldraugh house has perpendicular blue sofas around a low table, a rug and a television. The March Ridge unit has a green sofa, a matching chair, a wood floor and open stairs, with no rug or painting in that living room. The Riverside office places a bonsai and a lamp on cabinets flanking a sofa, with a landscape behind it. That office gives us one way to make a focal wall. Applying it to every home would erase a measured difference. [House visit](../../local/evidence/seating55/source/runs/seating55-muldraugh-house-049efce2/walk.mp4) · [Unit visit](../../local/evidence/seating55/source/runs/seating55-march-ridge-units-ca7d6012/walk.mp4) · [Office visit](../../local/evidence/seating55/source/runs/seating55-office-control-ec3fc212/walk.mp4)

## Fitting furniture to an address

1. Derive the connected living-room footprint on the actual storey. Fit the primary seat row, reserve a clear front approach for each cushion and preserve the entrances and stairs. Where the floor permits, reuse a separate chair or fit a perpendicular companion. Tract, urban-link and fringe houses and multistorey studios use the same rules. [Seating fitter](../../crates/worldgen/src/furnishing/seating.rs) · [Regional regression](..\..\crates\worldgen\tests\buildings\seating_groups.rs)
2. Draw once per eligible room for a rug. Housing type controls frequency, and a room with several seating groups prefers its sofa. Mount the focal print on a continuous solid wall. The cabinet has a front strip for its finite stock and separate positions for decorative pieces and an occasional lamp. [Wall and surface fit](../../crates/worldgen/src/furnishing/dressing.rs) · [Furniture and lamp rendering](../../crates/bevy_client/src/assembly_view/dressing/lounge.rs)
3. Render the two cushions from one original model, with separate contacts in the simulation. Cognac hide uses tufting and seams, while sage and slate chenille use piped cushions. The walnut cabinet, reading lamp and patterned rug also have independent meshes and materials. The earlier room dressing supplies artwork, bonsai, earthenware, bookcases, counters and computer equipment according to building use. [Original model builder](../../tools/art_pipeline/build_parlor_seating.py) · [Textile materials](../../tools/art_pipeline/parlor_textiles.py) · [Office and domestic decorations](room-dressing-v54.md)

## How often the arrangements occur

Counts below are rooms containing the feature. The installed strata identify residential layouts from room counts, kitchens, connected grade footprints and floors. A single March Ridge building contributes 191 named living rooms with no sofa. The generated sample takes the first 32 fringe houses and first two studio buildings on each of seeds 170219 and 191. Another 16 tract and 16 urban-link living rooms bring the generated regression to 304. The camera visits intentionally favor visible upholstery and a focal wall. Use the census for prevalence. [Full comparison, cohort definitions and audit](../../local/reports/seating55/coverage/README.md)

| Feature | Installed isolated houses, 514 rooms | Bevy fringe houses, 64 rooms | Installed repeated-unit buildings, 593 rooms | Bevy studio buildings, 208 rooms |
| --- | ---: | ---: | ---: | ---: |
| Sofa | 497 | 57 | 192 | 64 |
| Sofa and separate chair | 469 | 53 | 114 | 41 |
| Perpendicular sofas | 35 | 3 | 3 | 0 |
| Surface immediately beyond a sofa end | 95 | 57 | 9 | 64 |
| Rug anywhere | 433 | 53 | 40 | 11 |
| Rug and painting together | 335 | 53 | 36 | 11 |

Every generated sofa room in these cohorts has an end cabinet, and every generated room with a rug also has a painting. The next fit should separate seat placement from the cabinet requirement, make low tables and televisions independent focal points, and measure wall art separately from rugs. A cabinet that moves away from a sofa must retain its reachable working side and its inventory. [Source floor and furniture distributions](../../local/reports/seating55/source/summary.json) · [Current placement and stock](../../crates/sandbox_world/src/stock.rs)

In the installed sofa-bearing rooms, both a television and a low table occur in 433 of 497 isolated-house rooms, 186 of 192 repeated-unit rooms, and 271 of 343 other rooms. In 472 of those 890 rooms every low table shares a television tile. For 913 of 1,011 sofas with a television in their room, the nearest television sits directly ahead of a cushion. Median distance is three grid steps in isolated houses and two in repeated-unit buildings. These measurements give the next fitter an order of operations. Find the sightline, choose a screen support, then allocate a separate coffee table only where the walks and seat approaches remain clear. [Source counts, directions and treatment of ties](../../local/reports/seating55/source/focal-layout.md)

## Play and replay

In the 9.13-second native recording, Micah Avery sits beneath the house painting, stands and walks past the armchair while the player stays still. His first two contacts land on the rug at 7.73 and 8.40 seconds. The third lands on wood at 9.07 seconds, shortly before the recording ends. The ordinary client and its recorder use the same sound samples. The installed game visits and their own audio provide a separate comparison of a player approaching and sitting down. [Play the Bevy recording](../../local/evidence/seating55/art-final/release/visit.mp4) · [Watch both games](../../local/evidence/seating55/comparison/native-seating-comparison.mp4) · [Footstep measurements](../../local/evidence/seating55/checkpoints/movie-audio/decoded.json)

Two cold launches of the same release produced the same movie clock, resident observations and all 219,200 decoded mono samples at 24 kHz. Of the 137 raw GPU frame hashes, 47 agreed exactly. After H.264 encoding, 32 decoded frames matched exactly and overall SSIM was 0.999985. The v54 control resident walked without a footstep audio track. These measurements quantify Bevy's own repeatability. [Release comparison and hashes](../../local/evidence/seating55/art-final/release/release-comparison.json) · [Seated, rising and walking frames](../../local/evidence/seating55/art-final/release/seated-to-walking.jpg)

Stand in front of a seated resident and use the ordinary **G** food handoff. The resident can eat on the cushion, keep facing the room while the player occupies the exit square, and stand when it clears. The regression checks item conservation, the eating pose after reload, and a second reload while the exit is blocked. A separate two-person fixture checks that a greeting cannot rotate the sitter during the final rest tick. The three sampled addresses each have one resident. [Seated interaction and save regressions](../../crates/sandbox_world/src/inhabitants/tests.rs)

| Visit | Walk from public road to entrance | Notebook stock before / taken / returned | Occupied checkpoint → resident rises |
| --- | ---: | ---: | ---: |
| House, seed 170219 | 32 tiles | 1 / 0 / 1 | tick 2 → 14 |
| Private flat one flight up, seed 170219 | 7 tiles | 2 / 1 / 2 | tick 18 → 31 |
| House, seed 191 | 33 tiles | 2 / 1 / 2 | tick 14 → 27 |

All three visits compare the archived version 54 and version 55 at the same player position and simulation time. In version 55 the occupied position, facing, inventory and people survive a cold load. The full serialized sandbox state and resident observations agree for the following 24 ticks. The first house resident was already seated in the tick-1 overview. The tick-2 checkpoint follows the cabinet interaction. These are exact replay comparisons within Bevy. Compatibility with original game saves and bitwise equivalence of the original images and audio remain unverified for this feature. [House checkpoint manifest](../../local/evidence/seating55/checkpoints/home/visit.json) · [Upper flat](../../local/evidence/seating55/checkpoints/suite/visit.json) · [Second house](../../local/evidence/seating55/checkpoints/heldout/visit.json) · [Functional regression](..\..\crates\sandbox_world\tests\inhabitants\lounge_shift.rs)

```powershell
cargo run --release --locked -p sandbox_world --example lounge_visit -- local/lounge/home 170219 home
cargo run --release --locked -p sandbox_world --example lounge_visit -- local/lounge/suite 170219 suite
cargo run --release --locked -p sandbox_world --example lounge_visit -- local/lounge/heldout 191 home
cargo run --release --locked -p bevy_client --bin sandbox -- --resume --save local/lounge/suite/v55/seated.json --kit survey --hide-hud --observe --capture local/lounge/suite-view
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/lounge/home/v55/seated.json --kit survey --hide-hud --observe --record-fps 15 --capture-fixed --record local/lounge/house-film.mp4 --capture local/lounge/house-frames
cargo test --locked -p worldgen --test seating_groups -- --nocapture
cargo test --locked -p sandbox_world --test lounge_shift
```

The checkpoint generator walks public entrances, indoor paths and stairs. Open a checkpoint with the native client to inspect the same room independently. The comparison media and measurements under `local/` are private workspace artifacts.

The ordinary compact-house demo also resolves the furnished floor when choosing its walking route. On seed 573114 it visited the three compact house types, walked 467 cardinal steps, climbed and descended the stairs, exercised eight doors and returned to the public road. Its upstairs save reloaded byte for byte. [Native demo route, stops and save checks](../../local/evidence/seating55/compact-smoke/default/compact-report.json)

Release verification at `07d70e8` passed 439 tests across 81 harnesses, with eight ignored. Workspace doctests, formatting and strict Clippy checks passed. [Verification report](../../local/reports/seating55/suite/07d70e8/report.json)
