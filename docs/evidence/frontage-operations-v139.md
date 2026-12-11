# Working frontage courts in v139

An ordinary industrial service yard can fit a workbench on surplus paving. A shop court can fit an outdoor stock counter on the same type of signed apron. A 1 × 3 m fit provides a fixture, a working tile, and a clear approach tile. A 2 × 3 m fit can also carry a pallet stack or a pair of crate trays. The second object occupies its own signed tile. [Frontage operations](../../crates/worldgen/src/regional/zoning/operations.rs)

The fitter starts with the admitted yard, its road and curb, the driveway, and all existing stalls. It checks the entire concrete apron against the old parking pavement, stall rectangles, the driveway throat, grade, and other sites. The route can use existing walking space beside parking. Before accepting a station, the fitter checks that every curb-reachable paving tile outside the solid fixtures stays connected. The work surfaces and stock contacts use the same facing and standing position. [Yard and drive rules](../../crates/worldgen/src/regional/zoning/yards.rs) · [Parking geometry](../../crates/worldgen/src/regional/parking/yard.rs)

## Ordinary parcels

| Site | Existing parcel and operation | Signed fixture and working side |
| --- | --- | --- |
| North service yard, seed 21911 | 22 × 16 m yard, eight parking bays, 2 × 3 m apron with a workbench and pallets | Bench `(7076, −296557)`, working side `(7076, −296558)` |
| East-facing shop counter, seed 21911 | 16 × 17 m court, five parking bays, 2 × 3 m apron with a counter and crate trays | Counter `(5939, −297865)`, working side `(5940, −297865)` |
| Compact shop counter, seed 42 | 11 × 12 m court, three parking bays, 1 × 3 m apron with a west-facing counter | Counter `(116876, 292924)`, working side `(116875, 292924)` |
| South service yard, seed 21911 | 22 × 20 m yard, twelve parking bays, paved access isolated from suitable edge space | This yard retains its original parking court. |

The workbench carries one wrench and a box of nails. Shop counter stock follows the surviving operator's existing books, groceries, clothing, or hardware program. The outside fixture uses the operator's ordinary stock ledger and the existing save format. Taking and returning items require the signed outside contact. Other positions can display the goods as scenery. [Outside stock and custody](../../crates/sandbox_world/src/stock/outdoor.rs)

![Measured frontage courts, including the retained road and parking plan, fitted work apron and stationary fixture contacts](../media/frontage-operations-v139-plans.png)

The survey examined 42 distinct yards in targeted windows across the two seeds. It found 25 extended fits, seven compact fits, and ten declined fits. Four admitted aprons span two chunks. A focused regression covered the four cases above and two more rejected courts. It compared every existing parking bay and surviving operator plan, exact pavement and curb-reachable areas, the chunk seam, and a nearby pocket park. The stock regression checked finite custody, rejection from the wrong side, byte-identical cold restore, and the earlier farm worktops. [Sampled yards](../../local/verification/frontage-operations-v139/cpu/yard-census.tsv) · [Worldgen test](..\..\crates\worldgen\tests\regional\frontage_operations.rs) · [Stock test](..\..\crates\sandbox_world\tests\stock\frontage_stock.rs)

## Surfaces and fixtures

The service fixture has a galvanized frame, a rear tool rail, and under-bench slots. The shop counter has timber rails and a canvas fascia. Both have a 620 × 320 mm measured loose-stock support at a height of 800 mm. Two fitted models and the albedo, normal, and packed surface maps for broom-finished concrete rebuilt byte-identically. The original finish and fixture geometry remain inside their reserved cells. [Fixture builder](../../tools/art_pipeline/build_frontage139_fittings.py) · [Concrete builder](../../tools/art_pipeline/build_frontage139_concrete.py) · [Measured support](../../local/verification/frontage-operations-v139/art/frontage139-art-geometry.json)

## Native visits

The player walked from the street to the signed worktop in each fitted plan. The service yard's wrench went from one to zero and back to one. The extended shop counter's cloth and the compact counter's apples each went from two to one and back to two. All three held-item saves also passed the CPU cold-replay checks. [In-game stock gallery](../../local/verification/frontage-operations-v139/capture/native-stock-gallery.png)

Two v138/v139 paired walks matched 37 signed states, route timing and events, save bytes after normalizing the generator version, and 796,800 decoded audio samples per version. The v138 archived service route replayed in the v139 executable with matching saves and audio. It matched 196 of 287 frame hashes and five of eight held PNGs. The remaining held images differed by one pixel apiece. All nine guarded DX12 launches used the RTX 4090 and logged no hardware or renderer alerts. Peak temperature was 36.22 °C. The focused Cargo tests and strict workspace Clippy checks passed. [Native comparisons and guard receipts](../../local/verification/frontage-operations-v139/capture/native-comparison.json)
