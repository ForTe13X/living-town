# Fitted warehouse work zones in v121

## Receiving, storage, and dispatch

The fit starts with the open dispatch warehouse, its real shutters and racks, the public front entrance, and the staff and washroom partitions. A transverse line can divide rear receiving from bulk storage where a gate fits at each signed rack route. Each gate uses two or three contiguous clear floor crossings. Mesh occupies the other eligible spans, with both adjacent floor squares free of fixtures. The steps from the original entrances and working faces to the dispatch desk, receiving stands, and staff counters stay the same. Every other previously reachable side remains usable, with at most six extra steps from the evaluated starts. Compact halls can fit the same zones and a marked handling aisle with the floor open.

| Generated warehouse | Work floor | Divider | Exterior cart and interior handling |
| --- | --- | --- | --- |
| Arterial block, seed 57241, `(100877, 291558)` | 25 × 31 m | 12 mesh spans, two 3 m openings | 74/79 cart steps, 15/16 foot handling steps |
| Depot estate, seed 170219, `(113654, 105467)` | 25 × 31 m | 13 mesh spans, two 3 m openings | 73/79 cart steps, 14/15 foot handling steps |
| Compact arterial, seed 170219, `(18992, 263983)` | 19 × 24 m | Open plan with a 2 m aisle guide | 78 cart steps, 10 foot handling steps |

Across seeds 42, 191, 731, 170219 and 57241, the sampled regions generated eight dispatch warehouses. Seven admitted mesh and one used the marked open plan. Seed 42 generated no dispatch warehouse in its works districts.

![The two dual-dock layouts and the compact open plan compared with their original warehouse floors](../media/warehouse-work-zones-v121.png)

The original cart moves to its signed shutter and unloads into the existing rack. The interior handling line begins at that shutter, passes the existing rack contact, and leads through its opening or clear aisle. The blueprints compare the two routes separately. The previous warehouse study measured a similarly proportioned installed bulk warehouse with two roll-up bays and separate staff access. Both the new layouts and their depiction are generated from this project's own fixtures and doors. [Original dock fit](dual-bay-warehouses-v105.md) · [Warehouse layout rules](../../crates/worldgen/src/regional/works_district/warehouse.rs) · [Signed plan exporter](../../crates/worldgen/examples/warehouse_partition_plan.rs)

The three original mesh assemblies carry welded rods, scuffed kick plates, bolt-down feet and amber sleeves at exposed ends. A foot stays within its blocked span at each opening. The rail casts the shadow of its own geometry, and sound still sees the open interior above and through the mesh. The floor uses the existing concrete color, normal and roughness scan with distinct receiving and storage tints. Worn lines follow straight portions of the signed handling route, and corner marks identify the rack's usable face. A fresh CPU rebuild reproduces all three GLBs byte for byte. [Art recipe](../../tools/art_pipeline/build_works121_fittings.py) · [Floor and divider projection](../../crates/bevy_client/src/assembly_view/work_block/floor_zones.rs)

## Native freight and circulation

| Ordinary warehouse | v120 | v121 |
| --- | --- | --- |
| Arterial dual dock, seen from bulk storage after walking through the secondary opening | ![Open arterial storage before receiving was divided](../media/warehouse-zones-arterial-v120.jpg) | ![Same arterial storage view with its welded dividers and marked crossings](../media/warehouse-zones-arterial-v121.jpg) |
| Opposite-facing depot, seen from the other side of its secondary opening | ![Original parallel racks in the north-facing depot](../media/warehouse-zones-depot-v120.jpg) | ![Depot racks and separate marked entries through the mesh line](../media/warehouse-zones-depot-v121.jpg) |
| Compact warehouse, seen at the signed aisle crossing | ![Compact warehouse before receiving and storage finishes were fitted](../media/warehouse-zones-compact-v120.jpg) | ![Open compact warehouse with its new concrete zones and handling aisle](../media/warehouse-zones-compact-v121.jpg) |

The arterial visit observes a loaded two-board cart, an independent secondary shutter, the empty return, and both boards in the signed rack. It then walks through the fitted opening. The opposite-facing depot uses the secondary wall control and leaves the primary shutter closed through the same walk. The compact visit observes its own two-board delivery, verifies stock, and walks across its marked aisle. The three paired visits match all 32 stops, 61 signed positions and event sequences. The terminal saves match byte for byte after normalizing only the generator field. The visits also match all 1,377,600 decoded audio samples. [Player crossing and save test](..\..\crates\sandbox_world\tests\transit_facilities\works_block.rs) · [Warehouse fit invariants](..\..\crates\worldgen\tests\buildings\dual_bay_warehouses.rs)

A fourth pair resumes the warehouse keeper's committed delivery from the secondary receiving rack. The observed worker positions and stock event match, and both runs deposit the board on the same separate storage shelf at tick 1038. Their normalized terminal saves match byte for byte. These two recordings have no audio track. Across all eight DX12 captures, the docked RTX 4090 reached 38.13 °C, with no new hardware or display alerts. [Keeper routing and stock rules](warehouse-keeper-v107.md)
