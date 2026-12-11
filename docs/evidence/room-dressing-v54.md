# Furnishing a room around what happens there

![Five native views of furnished rooms in the Bevy sandbox](room-dressing-v54.jpg)

The player enters from the road, stops at reception and a clerical desk, takes a reference book at the archive, visits the copier, and handles a stoneware mug at the break counter. The 42-second film includes the game's own sound. The paired stills show how four of these groups compare with the installed game. [Native walkthrough](../../local/evidence/dressing54/native-release/office-170219-small-approach-walk/visit.mp4) · [Installed and Bevy room comparisons](../../local/evidence/dressing54/comparison-final/installed-and-bevy-room-dressing.jpg)

A reference room gave us a concrete target. In twenty named floor squares, the installed office groups a bonsai and lamp on drawer cabinets at either end of a sofa. A landscape fills the wall above it. A CRT and telephone across the room identify the working desk. A separate 146-square bookshop uses a bonsai and lamps at the sales counter, low cases on the shop floor, and tall shelves along the wall. These groupings keep the route from the entrance readable. [Private native office and bookshop views](../../local/evidence/office53/source/native-office-bookshop-decor.jpg) · [Per-room placements](../../local/reports/office53/source/native-decor-rooms.json)

## From a map observation to a placement rule

The original game's map gives a location, a named room, a supporting surface and sometimes an object composed of multiple sprite cells. In one targeted sample of 82 cells and 1,446 named ground-floor rooms, office rooms had 400 desktop computer sprite placements, 224 painting placements and four bonsais. The sample intentionally contains cells with bookshops, libraries, pottery rooms and known office bonsais. Some paintings take multiple sprite cells. Use the counts to find examples, and use an unbiased sample before deriving prevalence. The pottery workshop has equipment for throwing pottery. Our placement of crockery in kitchens and break areas is an independent design choice. [Private sample and selection](../../local/reports/office53/source/decor-placements.json)

The compiled Java table-setting pass checks for a usable table and an adjacent standing square, tries a weighted story, then checks its room and neighboring surfaces. The container overlay also reflects stock. In the installed shelf routine, an empty container clears the overlay, one through six item objects can select a sparse overlay, and seven or more select a full one. Our case draws a separate clothbound volume for each reference book in its inventory. [Compiled-Java table study](../building-implementation-plan.md#furnishing-a-room-that-already-works) · [Source placement probe](../../tools/reference_harness/TableSettingProbe.java)

## Generated rooms

| Place | Grouping the player can see or use |
| --- | --- |
| Office reception | A desktop terminal and document stack mark the working end of the counter. The adjacent counter holds a bonsai and a shaded lamp. A woven mat fits the pair of waiting chairs. The painting hangs on a solid wall. |
| Clerical workroom and records | Workstations alternate facing across banks. CRT screens and keyboards, open paperwork and pencils identify different uses. One existing shelf becomes a wooden bookcase. |
| Staff area | A ceramic group occupies a fitted surface. A player can pick up and return the stock of stoneware mugs. |
| Home and occupied upstairs flat | Living-room furniture carries a plant or a ceramic piece, and kitchen fittings carry crockery. Wall art uses a real partition or permitted opaque exterior wall. |
| Trade showroom | The plant and pottery display occupy different customer-facing surfaces and leave the sales aisle open. |

In regional generation 54, the fitter works room by room on existing floor plans. A seeded choice varies the cover colors, ceramics, bonsai shape, and art. The placement records identify a point, mounting side, local offset and art variant. Wall checks exclude doors and known windows. A fixture must have a free operating side. A filled shelf and the same shelf after the last book is removed share the same collision and access geometry. [Placement and variation](../../crates/worldgen/src/furnishing/dressing.rs) · [Furniture art](../../crates/bevy_client/src/assembly_view/dressing/objects.rs) · [Playable stock](../../crates/sandbox_world/src/stock.rs)

The four prints were generated with OpenAI ImageGen from original text prompts. Riverside and Stoneware use 384 × 256 game textures. Orchard Blossom and Freight Yard use 480 × 320 textures. All four use the same frame and material path. [Riverside](../../assets/kits/models/riverside-print.png) · [Stoneware](../../assets/kits/models/stoneware-print.png) · [Orchard Blossom](../../assets/kits/models/orchard-print.png) · [Freight Yard](../../assets/kits/models/freight-yard-print.png)

Two ordinary 19 × 14 offices on seeds 170219 and 191 each have one wall painting, one bonsai, one earthenware group, one bookcase, seven computer stations and six paperwork groups. The 29 × 20 office at 170219 has fifteen computer stations and fifteen paperwork groups. Smaller floor plans can have fewer decorative objects. The source has specialized settings, including the compact furnished lounge and the much larger dedicated bookstore. A decorated trade showroom serves a different shop program. [Multi-seed and rotation checks](..\..\crates\worldgen\tests\buildings\room_dressing.rs)

## Reproduce the observations

Three playable office visits checked a seated visitor, service at the counter, and a 24-tick cold replay with identical simulated people and serialized sandbox state. The small office started with fourteen reference books and three mugs. Both fixtures could be emptied and restocked. In same-position native captures the book spines disappeared while three notebooks and two pencils remained. Returning all three mugs left their display jug, bowl, dispenser and tea in place throughout the transfer. [Bookcase](../../local/evidence/dressing54/comparison-final/office-shelf-stock.jpg) · [Break counter](../../local/evidence/dressing54/comparison-final/office-counter-mugs.jpg) · [Original checkpoint and transfer counts](../../local/evidence/dressing54/checkpoints/office-170219-small/visit.json)

The full workspace run passed 432 tests with eight ignored, plus doctests, formatting, and strict Clippy. The occupied upstairs unit and house were observed before and after at matched player positions. In the installed office the landscape takes up about 5.9% of the frame width; the generated home print takes about 3.4% in its comparison view. The installed office also fits an upholstered sofa and two distinct cabinets into its seating group. These are concrete targets for furnishing density and scale. [Verification](../../local/reports/dressing54/final-suite/ed58849/report.json) · [Matched home, studio and showroom views](../../local/evidence/dressing54/native-release/captures.json) · [Image measurements](../../local/evidence/dressing54/comparison-final/observations.md)

Two independent Bevy recordings from the same save agreed on the complete walkthrough, frame clock and all 1,008,000 decoded mono audio samples. Raw RGBA hashes matched for 194 of 630 frames. FFmpeg measured 50.36 dB average PSNR across the decoded video pair. These figures measure repeatability inside Bevy. The installed-game comparison above is visual. [Replay measurements](../../local/evidence/dressing54/native-release/replay.json)

```powershell
cargo run --release --locked -p sandbox_world --example office_visit -- local/dressing/small 170219 small 54
cargo run --release --locked -p sandbox_world --example room_dressing_visit -- local/dressing/studio 170219 suite 54 55069 -224684
cargo run --release --locked -p bevy_client --bin sandbox -- --resume --save local/dressing/small/reception.json --kit survey --hide-hud --observe --capture local/dressing/reception
cargo run --release --locked -p bevy_client --bin sandbox -- --resume --save local/dressing/small/approach.json --kit survey --hide-hud --walkthrough 42 --capture-fixed --record-fps 15 --capture local/dressing/film --record local/dressing/film/visit.mp4
```

The same checkpoints support testing gameplay and reloading the exact view in the ordinary renderer. A public approach enters each site through its generated access. The upstairs demonstration uses actual stairs and enters a resident's private unit. [Cross-building visits](../../crates/sandbox_world/examples/room_dressing_visit.rs) · [Return a book and cup after a cold save](..\..\crates\sandbox_world\tests\inhabitants\office_shift.rs)
