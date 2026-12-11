# Furnishing an exterior-gallery motel

![Guest rooms, check-in counter and outdoor gallery captured in Bevy](gallery-motels-v58.jpg)

A long public counter gives the lobby its shape. The register faces the arriving guest. The clerk can reach the back of the counter from the office. A shelf of books, a ledger and wall art identify the waiting area. Some properties have a separate computer desk. Above the lobby, chairs sit on the margin of a shared walk, shielded lights mark the guest entrances, and a room's bed, writing table or shelves carry its smaller details. [Fitted reception and upper plan](../../crates/worldgen/src/motel/gallery.rs) · [Original fixture models](../../tools/art_pipeline/build_gallery_fittings.py)

## What the shipped rooms contain

Seven of the eight installed gallery properties have a labeled grade office or reception in the same record. All seven have a counter. Six have noticeboards, four paintings, four registers, three shelves and one a named desktop computer. In a 28-square office the wooden counter turns into the room, and a register and small plants sit on its top. The 73-square comparison office has filing cabinets and a computer desk behind the public counter. The running game reports surface height 36 on both register counters and 34 on the computer desk. The register and computer report that they are tabletop objects. The Bevy register, return cases, ledger, workstation, framed art and pottery use independently authored meshes and surfaces. [Native reception views, recordings and compiled Java](../../local/reports/gallery58/source/README.md)

| Installed upper bedrooms with a private bath | Rooms out of 48 |
| --- | ---: |
| Cabinet with drawers | 45 |
| Lamp | 42 |
| Television | 25 |
| Painting | 22 |
| Telephone | 9 |
| Named shelves | 8 |

These are counts of rooms containing a named object. A room can contain several lamps or a painting spanning several tiles. All 50 tagged lamp pieces have an earlier supporting object in the same packed square. Thirty-nine sit on drawers, eight on tables and three on counters. All nine phones sit on drawers. The six wood-floored properties include oak, pine and hardwood. The other two use ceramic or concrete. The selected 66-square gallery has two chairs, two ficus plants, nine wall lights and wood underfoot. [Room objects, supports, gallery edges and road context](../../local/reports/gallery58/source/dressing.json)

## The generator

1. Choose an eligible road-facing motel parcel. Keep the grade footprint, approach and service rooms. Reserve the upper floor and the two side-by-side stair lanes before adding bedrooms. Each landing, door, rail and supported deck square has a floor number. The regional chunk index includes pieces supported only on the upper floor.
2. Fit a straight or turning gallery, private suites and a linen cupboard. Each private entry opens directly from the public walk. Where the deck turns, keep the four-tile spacing between suite entrances. An end cupboard leaves 66 deck tiles in the eight-suite, four-plus-four layout. The slab, visible floor, collision edges and footstep materials come from the same property.
3. Fit bedroom programs by property. Some rooms use bedside lamps and sparse television sets, others writing tables and desk lamps. Prints can hang away from the bed. Choose shelving, stoneware, water service or a miniature tree only where a mount and usable operating side remain. The 692 generated upper rooms include 185 bookcases, 210 prints, 20 miniature trees, 37 pottery sets and 101 water sets. These are independent replacements for the requested visual roles. [Guest-room fitter](../../crates/worldgen/src/furnishing/lodging/fit.rs) · [Original check-in and ornament assembly](../../crates/bevy_client/src/assembly_view/dressing/gallery.rs)
4. Furnish the front desk independently of the private suites. Join three counter cases around a clear work position, mount one register, and reserve the separate table for a terminal where the property calls for it. Books and notebooks are finite items. The branching miniature tree and pottery are decorative objects. The desktop is a furnishing.

![Native details of a miniature tree, glazed vessel, water jug with two cups, and stocked bookcase](gallery-motel-decorations-v58.jpg)

Each panel is a 2.5× crop of an ordinary 1440 × 900 player-camera frame. Three separate visits started on the road and reached a fitted tree, pottery vessel or water service in an unlocked upper suite. Their room and bathroom door states survived cold loads. The reception shelf in the fourth panel held eleven reference books. The player took one and returned it. [Full-size frames, signed coordinates and item counts](../../local/evidence/gallery58/details/README.md)

## Walking the rooms

The seed-42 street-to-room film follows the player through reception, past the bookcase and up one lane of the exterior stair. The player crosses the gallery, enters the bedroom and bathroom, descends via the other lane and returns to the street. The 43.53-second walk visits 143 signed positions. The open wood deck has zero acoustic enclosure. At the filmed positions the carpeted bedroom measured 0.75 and the ceramic bath 0.875 with their current doors. A separate 24.33-second town visit follows the check-in counter, bookshelf and clerk's computer. [Street to upper bath and back](../../local/evidence/gallery58/verified/final-42/visit.mp4) · [Town reception and computer](../../local/evidence/gallery58/verified/final-desk/visit.mp4)

Two service runs followed individual units of linen from the grade shelf into a worker's custody and upstairs to a used room. Lin Fenn delivered at tick 110 and returned to the shelf at 147. Jules Field delivered at 65 and returned at 103. Emptying the grade reserve prevented service for 155 ticks. Each occupied route cold-replayed for 24 ticks. A regression empties an actual upper bookshelf, reloads, returns one book and takes it again. [First property](../../local/evidence/gallery58/final-visits/42/report.json) · [Held-out property](../../local/evidence/gallery58/final-visits/170219/report.json) · [Finite shelf and path regressions](..\..\crates\sandbox_world\tests\transit_facilities\gallery_motel.rs)

At the held-out property, a resident initially waited on the only square connecting the bedroom to the bath. The idle-position selector now ranks waiting spots by the paths they leave open. Replaying the exact blocked save at tick 58 reached the bath by tick 61 and the street by tick 78. A fresh street visit reached the occupied bedroom at 21.87 seconds, the bath at 24.80 and the starting street tile at 37.27. The stair walker gives a passing resident time to clear a paired landing. All 920,000 decoded audio samples from that film matched the game recorder's checksum. [Held-out film](../../local/evidence/gallery58/verified/final-170219/visit.mp4) · [Native frame and audio checks](../../local/evidence/gallery58/comparison/heldout-route-check.json) · [Saved obstruction](../../local/evidence/gallery58/verified/heldout/frames/blocked-route.json) · [Guest waiting and circulation](../../crates/sandbox_world/src/inhabitants/lodging.rs)

An 18.9-second private comparison pairs the installed and generated counter, workstation, exterior stairs, gallery, bedroom and bath. Its stereo track assigns a game to each side, and alternate tracks preserve the individual mixers. The original stair heights and Rust calculation matched at all twelve sampled positions with chunk rendering enabled. The source walk used the research harness to unlock two doors. The two games use independent saves, picture assets and audio. [Side-by-side photographs and film](../../local/evidence/gallery58/comparison/final/README.md) · [Per-tread binary32 comparison](../../local/reports/gallery58/source/sampled-stairs.json)

Two fresh runs of the town workstation route on final Bevy code revision `a946d42` produced byte-identical files for all five saved stops, the route and its report. All 55 signed positions and all 584,000 decoded mono audio samples matched. Of 365 pictures, 242 matched exactly at the framebuffer and 170 after video decoding. Average decoded full-frame SSIM was 0.996881. Five of seven native PNGs were identical. The other two changed four pixels at the shelf and 22 at the computer out of 1,296,000 pixels each. This repeat measures the Bevy client against itself. [Per-file hashes, picture differences and audio results](../../local/evidence/gallery58/verified/repeat-a946d42/report.json)

## Where the fit still differs

Across seeds 42, 191 and 170219, 151 of 257 registered motels have upper galleries. Those properties contain 1,970 grade suites and 692 upper suites. There are 92 rural gateways and 59 town-neighborhood properties. The road links are 54 highways and 97 collectors. Forty-six properties chose the additional computer desk, compared with one of seven labeled installed offices. The galleries fit 843 wall lights and 226 chairs. The 116 timber decks divide into 62 oak and 54 pine. [Seed 42 census](../../local/reports/gallery58/generated/42.tsv) · [Seed 191 census](../../local/reports/gallery58/generated/191.tsv) · [Seed 170219 census](../../local/reports/gallery58/generated/170219.tsv)

| Property measurement | Installed eight | Generated three seeds |
| --- | ---: | ---: |
| Verified upper suites per property | 3–10 | 2–8 |
| Shared outdoor area, floor squares | 30–308 | 20–74 |
| Parallel or separate supported stair lanes | 1–4 | 2 |
| Two-bed rooms | 18 / 48 | 10 / 692 |
| Wide / narrow beds | 38 / 28 | 702 / 0 |
| Wood / tile / concrete gallery properties | 6 / 1 / 1 | 116 / 14 / 21 |

The selected original L-shaped property sits 3.598 tiles from a secondary road and two from a mapped parking zone, with 15 other indoor grade records within 50 tiles. The seed-42 rural property is 18.358 tiles from the road and three from the nearest stall with one neighboring building inside 50 tiles. A seed-42 collector-road example has 11 such neighbors. The original distances use mapped polygon outlines and parking zones. The generated distances use unions of indoor tiles, road tiles and actual stalls. [Reproducible regional census](../../crates/worldgen/examples/gallery_motel_census.rs)

Of the 18 two-bed reference rooms, 13 have two narrow beds, three have two wide beds and two have one of each. Six of the narrow pairs share a 4 × 5 bedroom and an eight-square bath. Between the parallel beds sits one tile of drawers topped by a lamp. Seventeen rooms with a single wide bed use the same 4 × 5 bedroom. Across all 16 aligned pairs, every gap contains a table or drawers and 13 contain a lamp. All 30 one-bed rooms have a wide bed. The next fit can use the existing compact footprint. Choose two narrow beds as a room program, fit the shared surface, then verify that the bedroom entrance still reaches each bed and the bathroom with a guest present. Track the property mix and how often circulation requires a one-bed fallback. [Installed room records](../../local/reports/focal56/lodging/rooms.json) · [Bed and bedside measurements](../../local/reports/focal56/lodging/measurements.json)

Sample the 118-square and 308-square galleries separately for larger rooms, outdoor plants and seating, then walk the same street-to-room route in a denser town. In the 118-square reference, none of the eight writing-table rooms had a tagged lateral bedside support. The generated writing program fitted one in 214 of 218. Those rooms need a different furniture choice as well as a comparison of their available floor area.

## Play and reproduce

Generate the street, reception, landing, bedroom and bath checkpoints in a local folder. The optional `computer` argument selects a town property and follows its check-in and workstation route. The last command opens an interactive visit next to the miniature tree.

```powershell
cargo run --release --locked -p sandbox_world --example gallery_motel_visit -- local/gallery58/court 42
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/gallery58/court/street.json --observe-route local/gallery58/court/route.json --kit survey --hide-hud --capture-fixed --record-fps 15 --record local/gallery58/court/walk.mp4 --capture local/gallery58/court/frames
cargo run --release --locked -p sandbox_world --example gallery_motel_visit -- local/gallery58/town 42 computer
cargo run --release --locked -p sandbox_world --example guest_room_visit -- local/gallery58/tree 42 gallery tree
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/gallery58/tree/guest-detail.json --kit survey
```

The itinerary starts at the saved square, follows normal walking and door interactions and crosses floors using the actual paired stair. Each named stop produces a native framebuffer image and a signed position. The final report verifies a cold save/load at the destination. The autonomous worker uses the same floor plans and separate finite item containers. [Renderer and observer](../../crates/bevy_client/src/site_observation/route.rs) · [Walking, item exchange and worker replay](../../crates/sandbox_world/tests/common/gallery_visit.rs)
