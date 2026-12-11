# Fitted retail reserves in v125

Stockrooms start with the clearance on the existing sales divider, the goods door when the shop has one, and the working sides of the signed shelves. The floor plan assigns a landing at the threshold, an open handling route and a stock area. Where two doors serve one reserve, both routes reach the original working side and connect through the room. The finish follows those areas at ground level. [Fitting rules](../../crates/worldgen/src/regional/retail_reserve.rs) · [Bevy projection](../../crates/bevy_client/src/assembly_view/retail_reserve.rs)

![Four generated retail reserve plans showing door locations, routes and working sides](../media/retail-reserve-plans-v125.png)

| Layout | Measured example |
| --- | --- |
| Compact | Hardware and stationery reserves fit 8 m² rooms. The interior divider and goods door share access to a single original rack. |
| Wall-run | Two produce reserves measure 14 and 17 m². Their shelf backs onto a wall and can be worked from either approach. The 17 m² example assigns 3 m² to landings, 2 m² to handling and 12 m² to stock and its surrounding floor. |
| Cross-aisle | An ordinary grocery podium has a 28 × 2 m reserve. Its existing divider opens onto a continuous transverse aisle with 17 independently addressed bins. Adjacent carriers form groups of up to four, with a working side at every bay. |

The exporter reads the original floor boundaries and the fitted use map. Each square is one metre. The six-property test checks three seeds, both hardware orientations, all three layouts, original topology and shelf slots, and clear signed approaches. [Plan exporter](../../crates/worldgen/examples/retail_reserve_plan.rs) · [Blueprint renderer](../../tools/draw_retail_reserve_plan.py) · [Focused test](..\..\crates\worldgen\tests\buildings\retail_reserve.rs)

## Shelving and live goods

Produce uses low ventilated pine and green enamel. Dry goods use slotted oak and enamel. Hardware uses punched steel and orange rails. The three original models share a centered 0.74 × 0.42 m loading rectangle. Produce uses two decks at 235 and 770 mm above the feet, while dry goods and hardware use three at 250, 780 and 1,310 mm. Mixed finite stock is drawn on those planes from each original bin. All three GLBs rebuilt byte for byte. [Original asset recipe](../../tools/art_pipeline/build_retail125_reserve.py) · [Stock projection](../../crates/bevy_client/src/assembly_view/inhabited/stock.rs)

## Local reference measurements

A grade-only census of 4,065 paired map headers in the supplied 42.22.2 installation found 76 grocery rooms in 70 buildings. Sales rooms span 8–806 tiles, with a median of 80. Thirty-five of those buildings also have a labelled grocery reserve at grade, with a median reserve size of 25 tiles among those buildings. The 57 labelled hardware sales rooms have a median of 20 tiles, and five of the 39 hardware buildings also have a labelled hardware reserve at grade. Eighteen labelled bakery kitchens, with a median of 42 tiles, form a separate work area alongside bakery sales in 14 buildings. These measurements describe the baked floor areas and room labels. [Header reader](../../tools/building_inventory.py) · [Earlier room and container bytecode observations](neighborhood-market.md)

## Matched in-game visits

Both hardware visits take one of two wrenches from the reserve shelf and put it on checkout. The produce visit carries one apple from the sales counter to the reserve, where the count grows from four to five. The stationery view records four notebooks among six units in the existing bin. The grocery visit walks from the public frontage through the sales divider and sees the length of the 17-rack aisle.

| Case | v124 | v125 |
| --- | --- | --- |
| Compact hardware, seed 731 | ![Original hardware reserve shelf at the linked entries](../media/retail-hardware-reserve-v124.jpg) | ![Punched steel rack, staging marks and handling floor at the same entries](../media/retail-hardware-reserve-v125.jpg) |
| Produce after receipt, seed 42 | ![Original produce reserve after the apple is carried in](../media/retail-produce-reserve-v124.jpg) | ![Vented produce rack and marked zones after the same receipt](../media/retail-produce-reserve-v125.jpg) |
| Dry goods, seed 42 | ![Original stationery stock from the working side](../media/retail-stationery-reserve-v124.jpg) | ![Three-tier oak and enamel rack with its actual stationery stock](../media/retail-stationery-reserve-v125.jpg) |
| Grocery cross-aisle, seed 42 | ![Original rear grocery aisle](../media/retail-grocery-bank-v124.jpg) | ![Grouped produce racks along the original continuous aisle](../media/retail-grocery-bank-v125.jpg) |

All five pairs matched 28 signed stops, movement and door events, and decoded audio. The paired terminal saves matched byte for byte after replacing the generator version. The ten guard receipts report the docked RTX 4090 on DX12, a peak of 38.3 °C and zero new hardware or display alerts. The focused Worldgen regression and strict workspace Clippy passed.
