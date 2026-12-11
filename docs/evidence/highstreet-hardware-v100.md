# Hardware shops on ordinary HighStreet parcels

Generator v100 can assign hardware to the second shop of a standard HighStreet compound. The fitter requires at least eight metres of shop frontage, an admitted side-street connection, a continuous path through the goods door to the existing rear shelf, and a 2 × 2 m unloading bay beside that path. The bay stays within the second shop's frontage and outside the approaches to both goods doors. Variants without a fit keep the stationery and repair use. The public shop doors, shared receiving apron, produce cooperative and separate private lobby retain their physical addresses. [Hardware fit](../../crates/worldgen/src/regional/tract/compound/highstreet/hardware.rs) · [Four-seed district regression](..\..\crates\worldgen\tests\buildings\highstreet_hardware.rs)

The hardware shop uses concrete underfoot, a coloured enamel sign, and four original fixtures for the standing display, low bench, glazed frontage and checkout. They mount at the existing signed supports. Seven shelf and counter planes were measured against those supports, and each fixture fits its one-metre tile. The five original GLBs regenerate byte for byte. The unloading marks trace the measured rectangle. [Asset builder](../../tools/art_pipeline/build_hardware_shop.py) · [Fixture binding](../../crates/bevy_client/src/assembly_view/tract_trade.rs)

The rear shelf starts with two wrenches, five boxes of nails and two boards. Retail fixtures have their own finite assortments. If a board order chooses the shop, the dispatcher uses its designated reserve shelf and checks available and already reserved capacity. The regression fills that shelf and confirms that the shop is excluded from the next order. [Stock rules](../../crates/sandbox_world/src/stock.rs) · [Receiving and regression](../../crates/sandbox_world/src/stock/freight.rs)

## Local reference study

The installed map's paired headers and tile packs include 39 buildings with a grade room labelled `toolstore`. The 57 signed sales rooms range from 6 to 355 tiles, with a median of 20. Five buildings also have `toolstorestorage`, and twelve share the building with a clothing sales room. The labels describe the baked floor program. The measurements support sharing commercial envelopes while keeping the specialized sales room and its service capacity distinct. The local iCity study likewise found separate placement branches for pavement, parking and each furniture layer after the boundary was established. [Header reader](../../tools/building_inventory.py) · [Local aggregate results](../../local/verification/hardware-v100/installed-cohort.json) · [Prior iCity study](../blender-pcg-study.md#from-authored-scenes-to-generated-districts)

## Native Radeon comparison

The AMD Radeon 8060S rendered the v99 and v100 visits on DirectX 12. Seed 731 takes the south-facing shop from the side sidewalk to the reserve and the front counter. Seed 99173 approaches an opposite-facing shop through the same sequence. Each v100 visit takes one wrench from the rear shelf and saves with the wrench in inventory. A fresh process loads that captured save and places the wrench on the counter. The two resulting ledger entries remove one unit from the reserve and add one at checkout. All eight visits passed their save round-trip checks.

| v99 stationery and repair | v100 hardware |
| --- | --- |
| ![Earlier shop fittings and paper stock on the same sales floor](../media/hardware-sales-v99.jpg) | ![Hardware counter, tool racks, and concrete floor at the same site](../media/hardware-sales-v100.jpg) |
| ![The earlier paved receiving apron](../media/hardware-apron-v99.jpg) | ![The signed two-by-two-metre unloading bay beside the existing goods approach](../media/hardware-apron-v100.jpg) |

![The explorer reaches to the hardware counter during the cold-load transfer](../media/hardware-checkout-v100.jpg)

| Seed | Matching signed positions on approach | Matching signed positions after reload | Byte-identical approach audio samples |
| --- | ---: | ---: | ---: |
| 731 | 30 | 7 | 884,800 |
| 99173 | 31 | 7 | 931,200 |

Arrival and door events matched across versions on every replay. The checkout audio contains the same footstep and door event counts, plus one handling cue from the v100 fitted counter. The explorer's reach uses the physical support on that counter, shared with the visible wrench placement.

A compact stationery shop provides the fixed-clock control. Its observed route and world samples match, and its terminal save matches byte for byte after normalizing the generator version. The two 1,440 × 900 captures differ at 15 pixels along a two-pixel-wide vertical strip. [Control comparison](../../local/verification/hardware-v100/compact-control/fixed-comparison.json) · [Native transfer comparison](../../local/verification/hardware-v100/native-comparison.json)
