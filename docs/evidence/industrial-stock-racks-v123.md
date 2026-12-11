# Fitted industrial storage in v123

Warehouses use low two-deck racks at receiving and staging and taller three-deck bays in bulk storage. Shelves join a bulk run when their original approaches face the same way and the intervening edges permit circulation. Wood, textile, and food plants use different three-deck frames for timber, woven goods, and washable food handling. Factory fixtures may front directly onto a free working aisle. Each rack retains the original shelf address, facing, and stock container. [Fitting rules](../../crates/worldgen/src/regional/industrial_stock.rs)

![Three generated warehouse plans with measured shelf footprints, working sides and dock contacts](../media/warehouse-stock-plans-v123.png)

The two 25 × 31 m warehouses have 32 and 20 low racks and 63 and 54 bulk bays. Both have two signed docks, including a depot with its shutters on the opposite side. The 19 × 24 m single-dock warehouse uses an open handling area with 13 low racks and 42 bulk bays. The plan shows the actual working sides and storage envelopes. [Warehouse exporter](../../crates/worldgen/examples/warehouse_partition_plan.rs) · [Drawing tool](../../tools/draw_warehouse_partition_plan.py)

The five original GLBs rebuilt byte for byte from the CPU recipe. They share an approximately 0.89 × 0.61 m footprint and a 0.74 × 0.42 m loading area on each deck. The low rack's load planes are 235 and 770 mm above its feet. Tall racks use 250, 780, and 1,310 mm. Actual bin contents draw on those planes, so the same rack can present mixed stock and an empty bin keeps its physical carrier. The focused world test covers six ordinary properties across three seeds and checks collisions, reciprocal bulk joins, and the original floor and shelf identities. [Art recipe](../../tools/art_pipeline/build_industrial123_racks.py) · [Focused test](..\..\crates\worldgen\tests\buildings\industrial_stock_racks.rs)

## Native receiving and production

| Site | Observed stock at the same signed shelf |
| --- | --- |
| Seed 57241 dual-dock warehouse | Boards rise from 0 to 2 on the cart's unload tick 869. The player uses a fitted opening to reach the bulk row. |
| Seed 170219 compact warehouse | Boards rise from 0 to 2 at tick 955. The player walks the painted aisle into bulk storage. |
| Seed 170219 opposite-facing depot | Timber goes from 3 to 2 and back to 3 on an ordinary withdrawal and return. |
| Seed 57241 food plant | Preserves rise from 0 to 1 at tick 230 after the filling operation. |
| Seed 21013 textile mill | Cloth rises from 0 to 1 at tick 524 on an existing aisle-facing shelf that also holds fiber. |

The images compare the same crop and camera in each version. The dock operator can obscure part of the shelf at the handoff. The empty and loaded columns include the movements of the real cart and workers.

| Receiving and staging | Washable food shelf |
| --- | --- |
| ![Matched v122 and v123 shelf frames before and after the two-board unload](../media/industrial-rack-dock-v123.png) | ![Matched v122 and v123 food racks before and after preserves reach the stock bin](../media/industrial-rack-food-v123.png) |

![Matched textile shelf captures while the same aisle-facing bin gains one cloth](../media/industrial-rack-textile-v123.png)

All 19 final stops, observed events and pedestrian routes matched their paired visits. The five terminal saves matched byte for byte after replacing the generator version. Each pair also produced identical decoded PCM. Twelve serial runs, including the first factory fits, used the RTX 4090 on DX12. The peak reported temperature was 38.39 °C and the guard recorded no new hardware or display alerts. The integrated focused test, build, and strict workspace Clippy passed.
