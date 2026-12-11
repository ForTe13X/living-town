# Larger warehouses with two working docks

The sampled installed bulk warehouse occupies a 24 × 33 m envelope with 686 named floor squares. Its three-cell roll-up bays have centers six metres apart, and a separate personnel entrance reaches the interior. The generated 25 × 31 m variant fits a clear terminal column around the existing central aisle. Each fitted shell has 656 named floor squares. A site must also fit a distinct three-cell shutter, a two-by-two staging pad, a control, a shelf and a clear route branching off the shared apron. The fit preserves existing approaches, pedestrian passages and the primary receiving address. [Installed comparison](industrial-work-blocks-v52.md) · [Fitter](../../crates/worldgen/src/regional/works_district/secondary_bay.rs)

| Generated site | Seed | Fixture-free floor | Bay spacing | Primary and secondary cart routes |
| --- | ---: | ---: | ---: | ---: |
| Arterial warehouse | 57241 | 557 m² | 5 m | 74 and 79 steps |
| North-facing depot | 170219 | 578 m² | 6 m | 73 and 79 steps |

The original numbered frames hang a graphite weather surround and drip hood outside the 2.72 × 3.00 m moving aperture. The surround projects up to 0.53 m. The hood narrows as it meets the wall to clear adjacent windows, and every aperture, controller and shutter belongs to its signed chunk. Both 818-triangle frames rebuilt byte for byte. [Art builder](../../tools/art_pipeline/build_works105_docks.py) · [Bay placement regression](..\..\crates\worldgen\tests\buildings\dual_bay_warehouses.rs)

![The loaded cart and staging skids at the secondary shutter, with its neighbor closed](../media/warehouse-overflow-v105.jpg)

On the arterial run, the primary rack starts full. The real two-board shipment uses the second berth, with the primary shutter closed in every observed phase. The cart reaches the secondary apron at tick 862 and unloads by tick 869. A fresh process resumed the return checkpoint at tick 869 and retained the same waybill and secondary berth. The player followed the signed threshold inside and read two boards among the nine units on the separate rack. [Freight and reload regression](../../crates/sandbox_world/src/stock/freight/overflow_tests.rs)

| North-facing depot | Secondary shelf after reloading the arterial cart |
| --- | --- |
| ![Secondary shutter opened from its wall control in the north-facing depot](../media/warehouse-depot-v105.jpg) | ![Player beside the separately stocked receiving shelf](../media/warehouse-receipt-v105.jpg) |

All five native visits used AMD Radeon 8060S on DirectX 12 and passed the save round trip. The depot walk followed 179 ordinary steps from the district road through the public entrance and back along the separate service lane. The player used the second wall control, then walked through its shutter. The first shutter remained closed. The compact seed-170219 arterial paired replay matched its eight positions, twelve events, terminal save after normalizing the generator field, and all 492,800 decoded audio samples. Two of ten stills matched every pixel, and the other eight differed by one pixel each.

![Both weather surrounds and shutters before the overflow arrival](../media/warehouse-paired-v105.jpg)
