# Fitted standalone stockists in v169

## Illinois drawings

- Plainfield's steel service center proposal has two truck approaches through opposed pairs of drive-in doors, crane spans across the warehouse, and a separate check-in and employee entrance. The Bridgeview operator stocks steel rounds and unloads flatbeds by overhead crane. These are precedents for keeping a freight apron clear of the signed staff approach and keeping steel on a dedicated carrier. [Plainfield site plan, p. 14](https://d3n9y02raazwpg.cloudfront.net/plainfieldil/7f9de033-e95f-11ea-9419-0050569183fa-a802ee97-cced-4ca0-98e5-b7ba7d6db94a-1598643354.pdf#page=14) · [Great Central Steel operations](https://www.greatcentralsteel.us/about.html)
- West Dundee's swissQprint fixture plan puts parallel rack rows beside an open warehouse floor and attaches shipping/receiving to both main and secondary storage. Yorkville's warehouse-store drawing adds cross aisles and sends staff to receiving separately from the public entrance. The generated sheds use the smaller combined-apron arrangement. [West Dundee fixture plan, p. 94](https://cms3.revize.com/revize/dundee/Documents/Government/Agenda%20%26%20MInutes/2025/02-17-25_Agenda%20PACKET.2.pdf#page=94) · [Yorkville warehouse-store plan](https://www.yorkville.il.us/DocumentCenter/View/10936/07_Costco_YorkvilleIL_Warehouse_Floor_PLan?bidId=#page=1)

The separate layout register covers grain elevators, production plants, repair shops, stores, markets, hospitals, libraries and recreation facilities. Each entry records the drawing's scale or status and the fit it can inform. [Illinois facility layout register](../illinois-facility-layouts.md)

## Warehouse floor fit

The loading door opens onto a 3 m interior freight aisle with staging at either side of the apron. The 2 m staff aisle begins at the original personnel entrance. A 3 m aisle lies between opposed five-bay rack runs, with cross aisles at rows 7 and 14. Outer racks fit against the long sides, and their working faces stop clear of the reserve partition and staff aisle. Halls with at least 21 m between front and rear wall centerlines fit two additional three-bay runs. The original reserve door and its shelves stay at their existing addresses. Warehouse heights, parcel extents and external doors remain those of the generated shells. The loading threshold remains one traversable game tile.

Linked warehouses carry the same eight finite steel rounds and hold up to four returned sleeves. The raw rack still faces the loading apron and the sleeve rack still faces the dispatch contact. Freight still advances on the linked shop schedule. Compact and deeper warehouses share the same fit rules, and this pass models a small hand-loading warehouse rather than the crane-served capacity of the Plainfield proposal.

![Measured generated stockist plans](../media/stockist-warehouses-v169-plans.png)

Powder-coated cradles carry removable steel rounds on two real decks. Sleeves return to a separate sheet-steel rack. An empty handling skid, two sealed returnable cases, a packing bench with a paper roll, and suspended battens distinguish receiving, storage and dispatch at player scale. The closed cases occupy their own fitted slots. Saw joints, freight and staff markings, and roughness and color variations are tied to the generated aisles and support surfaces. [Geometry rules](../../crates/worldgen/src/regional/industry_site/warehouse.rs) · [Rack contact fit](../../crates/worldgen/src/regional/industrial_stock.rs) · [Original fixture recipe](../../tools/art_pipeline/build_stockist169_fittings.py)

| Witness | Floor | Racks | Floor fixtures | Battens |
| --- | ---: | ---: | ---: | ---: |
| Ordinary warehouse, seed 42, `(-112026, -292027)` | 27 × 18 m | 29 | 34 | 13 |
| Linked stockist, seed 731, `(58326, -185837)` | 29 × 21 m | 33 | 38 | 13 |
| Linked stockist, seed 42, `(114072, -131750)` | 31 × 24 m | 39 | 44 | 15 |

The layout test covered 112 standalone warehouses on seeds 42 and 731, including 58 compact halls, 54 deeper halls, and seven linked stockists. It checked the original doors, site and freight addresses, usable floor connectivity from both entrances, three clear aisles, every rack face, and both typed contacts. The Works warehouse loading and rack regressions and the finite machine-shop supply test also passed. [Warehouse invariants](..\..\crates\worldgen\tests\buildings\stockist_warehouses.rs)

## Archived v168 control

The current executable replayed the old steel-source and sleeve-return saves through their original route files. Both signed routes and all 14 compared input and save files matched byte for byte. Five of six named stills matched byte for byte. The sixth differed by one intensity step in one pixel. Exact hashes matched 48 of 90 raw video frame slots. The sleeve visit matched all 104,000 samples of decoded lossless audio. The shorter steel stop had no audio cues in either recording.

## Native stock and circulation

| Receiving rack with its eight actual steel rounds | Bulk and outer racks during the staff-to-dispatch walk |
| --- | --- |
| ![Eight steel rounds in the fitted receiving cradle](../media/stockist-warehouses-v169-receiving.jpg) | ![Marked approaches and rack runs during a normal v169 warehouse visit](../media/stockist-warehouses-v169-aisles.jpg) |

The first visit dispatches two of the warehouse's eight rounds. The main walk takes 77 normal movement steps from the staff entrance through receiving, the center aisle, the enclosed reserve, and the dispatch contact. The reserve door opens through the normal input path. The return visit receives two finished sleeves, withdraws one, and puts it back on the original signed shelf. The seed 42 visit approaches the opposite-facing stockist and uses the extra rack run. The video follows four native scripted observation routes through the ordinary Bevy client.

All 14 watched stops matched restored saves. The 24.47 s recording contains 367 frames at 1,440 × 900 and 15 fps. Its lossless audio master decodes to the exact 587,200-sample native mix. The docked RTX 4090 recorded on DX12 and peaked at 34.16 °C across the four visits. Hardware and display logs reported no new errors.
