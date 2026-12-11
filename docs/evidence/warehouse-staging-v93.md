# Warehouse receiving staging

Each admitted v81-style receiving bay already supplies four hardstand squares apart from the shutter and its signed approach. Generator v93 fits two empty skids in the wall-side row of that pad. The pedestrian row stays open. Their placement reads the common fixture-envelope dimensions and the signed bay direction. Their height comes from the paved floor, and the pair remains in place when the render origin moves. Base and Detailed share the same placement and five deck supports. [Bay fit](../../crates/worldgen/src/regional/works_district/loading_bay.rs) · [Asset catalogue](../../assets/kits/fixture_catalog.json) · [Deterministic model builder](../../tools/art_pipeline/build_works_receiving_skid.py)

The loaded cart enters its final approach eight ticks before the scheduled receipt. That same phase admits the empty skids. An occupied rack can make the cart wait on the apron. The skids persist until the pending load is received, including after a cold load. The return cart carries the existing empty state. The actual stock still moves directly from cart to rack. [Freight projection](../../crates/sandbox_world/src/stock/yard.rs) · [Scene lifecycle](../../crates/bevy_client/src/assembly_view/work_block/cart.rs)

The saved layout census checks ten warehouses across six seeds and four headings. Each 2 × 1 m wall-side row leaves 0.20 m at each side of the pair, 0.06 m at either end, and 0.12 m between skids. Both model tiers measure 0.740 × 0.880 m with five support strips at 0.144 m above the floor. Across the two tiers, 4,410 support samples hit their expected heights and both GLBs rebuilt byte for byte.

The added regression assertions cover the approach boundary, delayed unload and cold state. A client test covers the four signed orientations and origin-relative rooting.

## Native Radeon capture

![Warehouse skids in the wall-side row while a loaded cart crosses the shutter](../media/warehouse-receiving-v93.jpg)

The seed-170219 v93 route ran in Bevy on the AMD Radeon 8060S with DirectX 12. The hardstand was empty at tick 946. The skids were on the wall-side row at tick 951 during the loaded approach and the pad was empty after delivery at tick 957. At tick 972 the observer entered the bay and read two delivered boards on the rack. The terminal save passed the native round-trip check. This run recorded the warehouse route and its stills.
