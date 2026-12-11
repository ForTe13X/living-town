# Fitted domestic living rooms in v128

Each plan starts at the signed threshold of a private living room. Reachable furniture determines the room's use. A single usable seat and nearby storage support reading. Paired seats support conversation. A seat with an existing television fit defines a media area. A reachable chair in a household dining group admits dining. Larger rooms can contain several uses. The renderer and blueprint read the same fit. [Living-room fitter](../../crates/worldgen/src/furnishing/living.rs) · [Measured plan exporter](../../crates/worldgen/examples/living_room_plan.rs)

![Nine living-room blueprints with measured footprints, use zones, fixture positions, access routes, and decor supports](../media/domestic-living-plans-v128.png)

| Use | Examples from the plan sheet |
| --- | --- |
| Reading | A 29 m² compact grade room with 14 m² clear and a botanical print. A 32 m² standard grade room with 24 m² clear, a botanical print and potted jade. |
| Conversation | A 12 m² compact ground-floor flat with 8 m² clear. A 25 m² standard conversation room on level 7 with 20 m² clear. |
| Media | A 20 m² compact room with a book and vase group. A 30 m² standard upper flat with a display ledge and stoneware. A 46 m² generous room with a separate conversation area. |
| Dining | A 42 m² standard upper flat with 25 m² clear and a 48 m² generous flat with 34 m² clear. Both have seated dining positions beside separate media and seating areas. |

Finish and size are independent. At seed 42 apartment `(63124, -212034)`, both sampled 30 m² media rooms are standard. Level 1 receives Premium parquet, a display ledge and stoneware. Level 2 receives Serviceable oak and a botanical print. Another standard media room may use Refined strip boards and slate fabric. The Premium basketweave uses an original, metre-scaled color and bevel normal pair. [Floor recipe](../../tools/art_pipeline/build_living128_parquet.py)

The room's signed opaque bays and actual cabinet dimensions support six original groups. The cabinet's rear stock strip stays available. A movable houseplant takes priority at its surface. The cutaway retains the signed wall bay when its artwork is visible from the room side. [Decor fitting](../../crates/worldgen/src/furnishing/living/decor.rs) · [Original decor recipe](../../tools/art_pipeline/build_living128_decor.py) · [In-game projection](../../crates/bevy_client/src/assembly_view/dressing/living.rs)

The surveyed windows and targeted upper property contained 392 fitted rooms across seeds 42, 731 and 99173. They included 295 media, 85 conversation, eight reading and four dining plans. The plan set contains 205 compact, 99 standard and 88 generous rooms, with ten observed combinations of the new decor modules. The regression check compares v127 shell and fixture addresses, signed routes, non-overlapping zones, several finish tiers at equal gross area, and wall and cabinet clearances. [Regression check](..\..\crates\worldgen\tests\buildings\domestic_living_rooms.rs)

## Installed rooms measured for scale

The local survey measured 4,065 Muldraugh headers with a corresponding map pack. It unions the rectangles within each labeled room. It counted 6,705 grade living rooms with a 32 m² median and 4,452 upper living rooms with a 22 m² median. Explicit dining rooms have a 20 m² median at grade across 533 rooms and a 30 m² median upstairs across 160 rooms. These counts describe labeled floor area. The generated upper examples on the plan sheet combine dining, media and circulation in the same room. [Local measurement report](../../local/verification/domestic-living-v128/capture/installed-room-areas.json)

## Matched in-game visits

The same signed route in v127 and v128 starts at the property frontage, enters through the normal door and takes an item from an existing shelf before returning it. The dining visit climbs the normal stair and passes the private flat door. Each image pair uses matching camera and crop settings.

| Generated room | v127 | v128 |
| --- | --- | --- |
| Refined 20 m² media room, seed 42 | ![Original living room with its seated resident and cabinet](../media/living-compact-v127.jpg) | ![New strip boards, slate upholstery, and a book and vase group beside the live stock](../media/living-compact-v128.jpg) |
| Premium 42 m² upstairs dining room, seed 731 | ![Existing round dining table, media seating, and bare back wall](../media/living-dining-v127.jpg) | ![Basketweave parquet, warmer upholstery, and a wall ledge with original earthenware and books](../media/living-dining-v128.jpg) |
| Premium 32 m² reading room, seed 42 | ![Original reading room beside the kitchen and stair](../media/living-reading-v127.jpg) | ![Basketweave parquet following the reading room's actual boundary around the stair](../media/living-reading-v128.jpg) |

The final runs matched 28 recorded stops, all 61 signed positions, all route events, and 1,284,800 decoded mono audio samples per version. Terminal saves matched after normalizing the generator version. Notebook counts went from 3 to 2 and back to 3, cloth from 4 to 3 and back to 4, and pencil from 2 to 1 and back to 2. The six serial runs used DX12 on the docked RTX 4090, peaked at 37.45 °C, and logged no new hardware or display alerts. The first compact capture exposed overlapping floor layers. The final build uses the established finish height and the repeated capture shows clean boards. The stair and facade obscure the potted jade in the fixed reading-room view. [Native comparison](../../local/verification/domestic-living-v128/capture/comparison-warm-warm.json)

Nine focused tests passed across living layout, seating, houseplants, and upper-home visits. Strict workspace Clippy passed. The six decor models and both parquet maps rebuilt byte for byte.

## Reproduce the plans

To draw the two comparable media rooms at the seed 42 apartment, export its signed plans and select the two room addresses.

```powershell
cargo run --release -p worldgen --example living_room_plan -- 42 63124 -212034 > local/living.tsv
py -3 tools/draw_living_room_plans.py local/living.tsv --room '42:63124:-212034:1:63120:-212031' --room '42:63124:-212034:2:63120:-212031' --out local/living.png
```
