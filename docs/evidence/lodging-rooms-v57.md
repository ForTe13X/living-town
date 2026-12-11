# A room for the night

![Four in-game views of an occupied motor court, a mixed hotel, a miniature tree on a desk and a private bathroom](lodging-rooms-v57.jpg)

The grade-level motor court, mixed-use hotel, compact corridor hotel and dining hotel now fit their guest rooms around the actual bed footprint, entrance and private bath. A player can walk in from the road, lock the door from the inside, adjust the television and enter the bathroom. A guest can leave the bed unmade. It stays that way until a linen attendant brings cloth from the service shelf to the room.

## What sets the scale

In the installed game, the stable group is a bed with a surface beside it. Across 393 guest suites with verified entrances and private baths, there were 395 two-by-two bed footprints and 80 one-by-two footprints. A grouped painting can span two sprite squares and still read as one headboard print. Every one of the 20 painted rooms at a 21-room motor court had art over a bed square. In the mixed-use hotel, all 160 beds were broad and none of its 119 guest rooms had a tagged painting. A different 34-room hotel placed all 13 of its bedroom paintings away from the beds. [Source measurements and native rooms](../../local/reports/lodging57/source/README.md)

The camera exposed a problem the first fit passed on paper. Two narrow beds with a clear path around both left the sixth-floor room looking sparsely furnished. The fitter now reserves both lateral squares when it chooses a broad bed. Its mattress, headboard, two pillows and folded or pulled-back cover share that footprint. Operating sides, collision and character assignments use the same layout. [Guest fixture fit](../../crates/worldgen/src/furnishing/lodging/fit.rs) · [Bedding models and materials](../../tools/art_pipeline/guest_linen.py)

## Fitting and dressing the room

1. Resolve a real suite on its signed storey. Trace the sleeping room and its bathroom separately from their private door anchors. Keep the doors, circulation, stairs and structural footprint of the property.
2. Choose the bed group, width, headboard wall and an accessible standing square at the side. Reserve the path to the entrance and bath. Fit a bedside surface, storage, screen support and seating where their working sides remain accessible.
3. Give a property a recognizable furniture program, then vary the individual room. A low TV table, a drawer cabinet and a dining-hotel writing table have distinct silhouettes. Place the artwork against a supported wall. Fit the sink, toilet and tub or shower together so a small bathroom can share a standing square.
4. Dress an available support. A lamp gets a bedside top, a ceramic water set gets a clear part of the table, and selected rooms use earthenware or a miniature tree. The carpet ends at the bathroom threshold. The basin and mirror share a wall. Existing offices and shops use the same distinction between working, display and storage surfaces for bonsai, computers, ledgers, books and stock. [Room programs](../../crates/worldgen/src/furnishing/lodging.rs) · [Floor and wall rendering](../../crates/bevy_client/src/assembly_view/dressing/lodging.rs) · [Bookcases, reception computers and pottery in other buildings](room-dressing-v54.md)

## Property checks

Across 18 properties and three seeds, 687 of 687 suites had a reachable bed approach, a usable private bath with all three plumbing functions, and a service route that avoided other suites. Of 868 beds, 773 had four solid squares. The two compact roadside properties furnished all 64 guest rooms with wardrobes and bedside surfaces, giving 63 a floor-console television. The held-out tower-derived compact property used drawer-mounted sets in all 32 rooms and put 17 paintings over beds. It uses compact hotel architecture. The installed tower that informed the furnishings has guest floors 23–25. [Cohorts, property counts and held-out measurements](../../local/reports/lodging57/world/README.md)

| Seed 42 mixed hotel, 119 guest rooms | Installed | Bevy |
| --- | ---: | ---: |
| Broad bed footprints | 160 | 159 |
| Rooms with a pair of beds | 41 | 40 |
| Rooms with a bedside surface | 115 | 115 |
| Rooms with a television | 119 | 118 |
| Tagged bedroom paintings or bedside lamps | 0 | 0 |
| Nearest bed-to-TV distance, minimum / median / maximum | 3 / 6 / 15 | 1 / 6 / 6 |

The TV distance uses the nearest occupied square of any bed. The generator matches the hotel's median and compresses its range. In the selected 21-room motor court it fitted 15 bedside surfaces and 14 lamps, against 21 and 20 in the installed court. The narrow bays still lose some small furniture after the broad bed and clearances are reserved.

## Street, bedside and bath

Six visits walked from a registered road through the property to an unlocked guest suite. Five found a television within reach, switched it on, changed the station and retained the exact binary32 volume bits `0x3f19999a` for 0.6. The visitor secured and cold-loaded the private entrance, then reached the bed and bathroom. The sixth visit specifically sought a miniature tree. It found one on a writing surface in a motor-court room with a broad bed and no television. The cold replay compared the device, audible station, residents and the complete serialized sandbox state for 24 further ticks at each of the five sets. [Court water set and low TV](../../local/evidence/lodging57/checkpoints/court/visit.json) · [Sixth-floor hotel with pottery](../../local/evidence/lodging57/checkpoints/hotel/visit.json) · [Miniature-tree room](../../local/evidence/lodging57/checkpoints/tree/visit.json) · [Compact console](../../local/evidence/lodging57/checkpoints/compact/visit.json) · [Dining-hotel writing table](../../local/evidence/lodging57/checkpoints/dining/visit.json) · [Second motor court](../../local/evidence/lodging57/checkpoints/heldout/visit.json)

The motel reception and mixed-use hotel lobby now recognize the working check-in counter even in older Bevy floor plans that label the lobby and the dining room as meeting space. A terminal and paperwork identify the check-in side. The office and records room also provide playable examples of a computer workstation, reference books on a real shelf, and removable mugs at a counter. [Office, bookshop and break counter](room-dressing-v54.md) [Motel reception at the normal player camera](../../local/evidence/lodging57/release/front-desk-final/frames/01-arrival.png)

A continuous 59.7-second native visit walks 298 cardinal steps from the street, through the dining hotel and up two floors, into a two-single-bed room and its bathroom. It then restores the private-room save and returns to the same street. Drawers, the writing table and its CRT, the chair and wall print remain visible in the same projection used in ordinary play. Four stair traversals and ten door interactions accompany 314 native sound cues. The scripted architecture visit holds the resident clock. The separately recorded occupied rooms exercise the live guest and worker schedules. [Street to guest room and back, with sound](../../local/evidence/lodging57/street-film/dining-fitted/street-to-suite.mp4) · [Capture verification](../../local/evidence/lodging57/street-film/dining-fitted/verification.json)

## Compiled behavior and independent simulation

In two fresh original-game sessions the player issued the normal rest action next to an installed bed. The compiled furniture query excludes a supplied character and checks that another player sharing the square occupies that same furniture in the seated idle animation. At both beds the running game distinguished the temporary bed-action reference, the retained seat reference and occupancy observed by a second caller. The court's two-piece bedside stack reported a table surface below, a tabletop lamp above, and no seating positions on either piece. [Distributable methods and native measurements](../../local/reports/lodging57/source/README.md)

The sandbox assigns each participating guest a bed in an unlocked suite. A separate attendant takes a unit of cloth from a real shelf, walks the corridor or outdoor court, and delivers it to the suite after the guest leaves the bed. Locking the door delays service. While the attendant carries the parcel, it belongs to the worker and appears at neither end of the stock ledger. Finite source stock and sparse saved bed-use state make interruption and cold replay observable. The game's linen economy and NPC jobs are original. [Life simulation](../../crates/sandbox_world/src/inhabitants/lodging.rs) · [Stock and replay checks](..\..\crates\sandbox_world\tests\transit_facilities\lodging_service.rs)

At the dining hotel, Wren Wood delivered the linen at tick 20 and returned to the shelf at tick 27. In the outdoor court, Lin Reed delivered at tick 109 and returned at tick 137. The records include the worker's carried item and both containers at every tick. The hotel shift continued while the player went downstairs. The court shift continued while the player watched from outside. A separate empty-shelf check advanced 145 ticks. At the bathroom vanity the player took the last soap bar, reloaded and returned it. The washbasin carries one soap bar and one washcloth initially. The tub, shower and toilet expose no storage. [Hotel worker and rest state](../../local/evidence/lodging57/service/hall/report.json) · [Motor-court route and transfers](../../local/evidence/lodging57/service/motel/report.json)

## Player-camera comparison and repeatability

The same-camera comparison keeps the player on the same signed square at three previously generated properties. The court's first rehearsal exposed a neighboring roof cutting across the occupied room. Changing the cutaway preserves the neighboring suite's privacy while revealing the guest's bed. A later reception check kept the rear wall behind a framed print. [Matched v56 and v57 views](../../local/evidence/lodging57/art/release/matched-before-after.jpg) · [Installed and generated room details](../../local/evidence/lodging57/art/release/private-installed-and-bevy.jpg)

The art pipeline rebuilt all 27 lodging GLBs byte for byte. Nineteen native capture runs checked their in-game appearance. At the identical reception position the wall repair changed 4.55% of frame pixels by more than three channel levels. The corrected print sits on the retained rear wall behind the working counter. [Model and capture verification](../../local/evidence/lodging57/art/final/art-qa.json)

The 22-second split-screen pairs the brightened outdoor court and the sixth-floor mixed hotel in the installed game with their generated counterparts. Each side uses its own live renderer and audio. [Installed game and Bevy, with sound](../../local/evidence/lodging57/comparison/native-lodging-comparison.mp4) · [Source clips, panel framing and audio tracks](../../local/evidence/lodging57/comparison/composition.json)

Two fresh Bevy processes replayed the same 13-second visit to the motel television. All 313,600 decoded mono samples matched, as did both observation saves, the timing of the sound cues and the recorded controls. Of 196 raw GPU frames, 195 matched exactly. The encoded movies and all 196 decoded frames were byte-identical. These measurements compare Bevy runs starting from the same save. [Repeatability record](../../local/evidence/lodging57/comparison/native-repeat-verification.json) · [Recorded television controls](../../local/evidence/lodging57/release/court/visit.mp4)

## Reproduce a playable visit

```powershell
cargo run --release --locked -p sandbox_world --example guest_room_visit -- local/guest/court 42 court
cargo run --release --locked -p sandbox_world --example lodging_service -- local/guest/service 42 hall
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/guest/court/private-room.json --kit survey
cargo test --locked -p worldgen --test lodging_furniture
cargo test --locked -p sandbox_world --test lodging_service
```

The first command also accepts `hotel`, `compact` and `dining`. Use an optional fourth argument `tree`, `pottery` or `water` to find a room carrying that decoration. The second command accepts `motel`. The examples discover the registered property and walk from its street. The furnished sandbox runs with its own assets. Its saves describe its own world. Pixel, audio-sample and save-file identity against the installed game remain unverified.

## Workspace verification

At code revision `a57fbce`, 449 tests passed across 85 harnesses, with 8 ignored. The final verification reran both client harnesses after the reception and tour fixes, and matched the remaining 83 harness binaries by SHA-256 against the passing full workspace run. Workspace doctests, formatting and strict Clippy passed. [Final harnesses and hashes](../../local/reports/lodging57/suite/a57fbce/report.json) · [Full workspace run](../../local/reports/lodging57/suite/1b7bd5b/report.json)

## Next building class

A separate installed property has a first-floor outdoor gallery with four suite doors along each leg, spaced four squares apart. Each of its eight verified bedrooms has 20 squares and an eight-square bath. Two adjacent stair lanes reach the same 66-square outdoor component. A native player climbed from grade, followed both arms and passed through the far bedroom into its bathroom. The reference harness unlocked two initially locked doors during the visit. The current generator covers direct-outdoor access at grade and corridor access upstairs. A two-storey motor court needs a shared exterior landing, weather-exposed walkway, continuous support, railings, and a service route from below. Use a second independently shaped property before generalizing that fit. [Source walk and measurements](../../local/reports/lodging57/source/README.md) · [Building implementation plan](../building-implementation-plan.md)

