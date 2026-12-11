# Mechanical oilseed works, v192

## Process and parcel

A historical Urbana equipment schedule distinguishes grain cleaning and feed preparation, mechanical pressing, meal conditioning and oil filtration. It lists unrefined oil and soy meal as separate products. Agricultural extension guidance identifies screw pressing as a practical equipment choice for smaller processors. The Gilman plant provides a modern Illinois example of separated receiving, processing, and product distribution. [FAO equipment schedule, example 3](https://www.fao.org/4/t0532e/t0532e15.htm) · [Oklahoma State Extension](https://extension.okstate.edu/fact-sheets/oil-and-oilseed-processing-ii) · [Incobrasa in Gilman](https://www.incobrasa.com/soybeans/)

The fitter reserves a shell, a truck loop, a separate staff spur and a cropland strip along a retained county road. An 11 × 25 m compact shell fits a 4 × 8 m soybean strip for 24 received units. A 15 × 33 m expanded shell fits a 5 × 10 m strip for 40 received units. The signed aisle connects the receiving hopper, guarded expeller, meal deck and enclosed oil packout. Loading doors connect the receiving and dispatch stations to separate truck contacts. The press reserves six fixture cells and a clear operating stand. [Parcel fit](../../crates/worldgen/src/regional/oilseed_presses/site.rs) · [Interior plan](../../crates/worldgen/src/regional/oilseed_presses/interior.rs)

## Equipment and stock

Eight original models cover the hopper, expeller, meal deck, oil tank, filled sack, crude oil can, facility sign and a planted soybean row. The shell follows the signed cells and uses a gabled sheet-metal roof, a masonry plinth and industrial sash windows. The planted rows share the surrounding field's loam. Floor paint follows the signed working aisles and machine envelopes. The expeller starts with a synthesized motor cue and its indicator lights while a batch is active. Meal sacks and a can appear on measured equipment supports when stock is ready. [Plant projection](../../crates/bevy_client/src/assembly_view/oilseed_press.rs) · [Model generation and support checks](../../tools/art_pipeline/build_oilseed192.py)

The finite received lot starts in the hopper. One batch takes four gameplay units of soybeans and yields three meal units and one crude oil unit after twelve ticks. The signed oil station transfers one can into player inventory. The paired mill can reserve up to two meal units per shipment. One truck follows the fitted plant exit, county road and mill approach, and the meal becomes available at the mill on unloading. Mills without a local fit can draw from the finite terminal reserve. [Press state and save validation](../../crates/sandbox_world/src/oilseed.rs) · [Feed mill delivery](../../crates/sandbox_world/src/stock/feed.rs)

## Verification

The focused generator survey fitted 24 presses across seeds 7, 42 and 81, with 12 of each size. It checked the retained county pavement, grade, freight and staff access, room reachability, equipment clearance and crop-backed intake capacity. The runtime checks covered finite reserves, both output limits, shipment custody, exact warm and cold restores, and the v191 terminal supply. All eight glTF files rebuilt byte for byte and passed Khronos validation with zero errors and warnings. Workspace formatting, the native build and strict all-target Clippy passed. [Generator checks](../../crates/worldgen/src/regional/oilseed_presses/tests.rs) · [Stock and restore checks](../../crates/sandbox_world/src/oilseed/tests.rs)

The seed 81 plan compares both sites at identical scales and records the county connection, freight circuits, staff walks, crop plots, blocked fixture cells and work stands. The ordinary visit is available with `sandbox --seed 81 --visit oilseed-works --kit survey`. [Measured site plans](../../local/verification/oilseed-press-v192/stage/oilseed-seed81-blueprint.png)

The clean expanded visit confirmed the first local meal receipt at tick 448 after the mill's initial corn deliveries. Its four action checkpoints and final route save round-tripped exactly. The complete gameplay recordings begin at tick 1568 after ordinary deliveries stocked each mill with corn. Both presses retain their full initial soybean lots at the start. Each visit opens the plant, starts a batch, collects one can and follows the county route to the linked mill. Both mills received two units while the third remained at the press.

| Native seed 81 visit | Stops | Receipt tick | Recorded frames |
| --- | ---: | ---: | ---: |
| Compact press to its mill | 15 | 1704 | 1,342 |
| Expanded press to its mill | 15 | 1713 | 1,430 |
| Cold restore at the expanded mill | 1 | 134 | 47 |

Both full recordings contain game audio at 1440 × 900 and 15 fps. The cold run loaded four ticks before unloading and received the exact two-unit load. The RTX 4090 rendered the visits through DX12 on the same system boot without new hardware or display events. Each action checkpoint and final route save round-tripped byte for byte.

The native recorder now allows finalization time based on the recorded duration. Seven recorder tests and the FFmpeg round-trip at both supported frame rates passed. [Recorder and regression checks](../../crates/bevy_client/src/native_movie.rs)
