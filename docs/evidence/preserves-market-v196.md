# Preserves from the factory packing bench to the grocery shelf

## Fitted receiving and sales floors

The regional fitter pairs an existing preserves plant with a grocery that already has a certified delivery court. A road trace runs from the factory parking head to the van's measured entry pose. The van uses the grocery's signed reverse-in sweep, yields at crossings, and shares the bay with the apple delivery. An unloader takes the sealed case through the rear door to the dry receiving bench. Glenview's grocery site plan likewise checks turning movements on a separate rear service approach. [Glenview grocery site plan](https://glenview.granicus.com/MetaViewer.php?clip_id=1004&meta_id=42898&view_id=8#page=4)

The bench uses a free support in an existing staff or storage room. The sales shelf needs an opaque backing wall, a clear customer stand and a route from the public door. Replenishment runs from the bench through the stockroom door. Placement reserves the original produce fixtures, checkout, work stands and access paths. Chicago Market's schematic separates its loading entry, backstock and public sales floor. The procedural stores use the same functional separation with their own plans. [Chicago Market schematic](https://d3n8a8pro7vhmx.cloudfront.net/chicagocooperative/pages/119/attachments/original/1563814323/190613_-_Chicago_Market_SD_v2.pdf?1563814323=#page=3)

| Seed | Factory and grocery | Signed road |
| --- | --- | ---: |
| 42 | Compact at (-108922, -296673) to Compact at (-113656, -296457) | 4,989 m |
| 81 | Compact at (-113903, 201056) to Compact at (-113836, 196890) | 4,270 m |
| 81 | Extended at (1810, 292521) to grocer at (-1936, 292473) | 3,834 m |

Paired v195 and v196 generation checked these routes and the retained grocery, factory and apple-delivery geometry. [World generation checks](..\..\crates\worldgen\tests\ecology\preserves_market.rs)

## Fixtures and stock

Dispatch removes one real sealed case from the plant's finished stock at the packing bench. The receiving rack holds two cases and the sales shelf has six fitted jar positions. The player can lift a delivered case, open it at dry receiving, and carry two jars together to the public shelf. Stocking credits both jars in one action. The regular inventory panel takes a jar from the occupied pocket, and the item can be eaten through normal food controls.

The original fitted shelf, bench, glass jar and kraft tray share the Prairie Orchard label. The pine shelf uses stepped product heights and a backing panel, while the receiving bench has an open case rack beneath the worktop. Jar positions, case positions and the player's reach follow the ledger. [Original model builder](../../tools/art_pipeline/build_preserves196.py) · [Illinois orchard store](https://www.curtisorchard.com/country-store)

A CPU run used real orchard and factory production. Warm and cold restores preserved the loaded trip, sealed case in hand, opened tray and partly depleted shelf. Four archived v194 and v195 saves reloaded byte for byte. [Runtime verification](../../crates/sandbox_world/src/preserves_market/tests.rs)


## Native gameplay

The factory visit follows the case from the packing bench to the loading-room dispatch contact, then revisits the cleared bench. The two grocery visits show a reverse-in delivery, the worker carrying the case, dry receiving, unpacking, stocking two jars and taking one through the existing inventory panel. The factory and grocery videos begin from separate saved checkpoints produced by the actual supply chain. Staging moved the player to the local camera position after the trip had run on the shared clock. [Factory walkthrough](../../local/verification/preserves-v196/native/packout-42/v196/warm/visit.mp4) · [Seed 42 grocer](../../local/verification/preserves-v196/native/grocer-42/v196/warm/visit.mp4) · [Seed 81 grocer](../../local/verification/preserves-v196/native/grocer-81/v196/warm/visit.mp4)

The two full grocery clips contain 851 and 832 native frames at 1440 × 900 and 15 fps. The selected case and stock handoffs round-trip exactly. The RTX 4090 DX12 capture receipts show no new hardware or display events. The seed 81 shelf sits against an opaque side wall, preserving its frontage glazing. [Seed 42 staging receipt](../../local/verification/preserves-v196/stage/seed-42/receipt.json) · [Seed 81 staging receipt](../../local/verification/preserves-v196/stage/seed-81/receipt.json) · [Paired v195/v196 layout test](../../local/verification/preserves-v196/paired-worldgen.log)

A cold replay from the captured sealed-case checkpoint checks the retained jar and tray models. It pauses after unpacking, stocking and pickup so the native stills show the actual carried tray and the occupied shelf pockets. The four original GLBs match their deterministic rebuild hashes and pass glTF validation with zero errors and warnings. [Gameplay stills](../../local/verification/preserves-v196/preserves-gameplay.png) · [Shelf detail replay](../../local/verification/preserves-v196/native/shelf-detail-42/v196/warm/visit.mp4) · [Native archive hashes](../../local/verification/preserves-v196/native/archive-manifest.json) · [Model validation](../../local/verification/preserves-v196/art/validator.json)
