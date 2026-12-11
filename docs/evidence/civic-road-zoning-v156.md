# Civic frontage follows connected streets in v156

Civic land use now starts at a facility’s signed public entrance and reaches nearby ordinary parcels along the public road network. The maximum walk is 150 m, including the signed approach between the door and the road. A connection follows consecutive road or bridge tiles and allows up to one metre of grade change at each step. The parcel is checked against its own signed frontage road. The nearest reachable institution supplies demand, with a stable entrance-address tie break. Earlier generators retain their prior zoning rules. [Road and approach fitter](../../crates/worldgen/src/regional/zoning/civic_access.rs) · [Frontage admission](../../crates/worldgen/src/regional/zoning.rs)

Libraries contribute the curb at their front walk. Inpatient campuses contribute public approaches, excluding receiving. Bank and cinema approaches come from their fitted street and door routes. Simpler tract and urban venues use the signed outward direction through their owned walk. The search compiles once during zoning allocation. Ground routes count as public where the underlying grid, regional network, or district street owns them. Private drive surfaces cannot carry demand away from a public road. The existing Works, HighStreet, and residential rules supply the program when the civic connection falls outside the walk budget.

## Streamed districts

The independent audit compares v155 and v156 in 39 source windows across seeds 42, 731, 97, 191, 83557, and 170219. Thirteen ordinary settlements supplied frontage samples. Of 589 addresses, 202 lose a civic assignment and 86 have a different streamed building plan. All 125 accepted routes stay within 150 m, use final feature-free Road or Bridge tiles, match the signed public curb, and respect the grade limit. An independent flood also rejects all 202 removed influences within that distance. Its larger search confirms cases where a nearby parallel street requires a longer trip through a junction. Source library, hospital, bank, and cinema plans match in the audited worlds. The accepted ordinary frontage routes in these windows all start at libraries. [Audit receipt](../../local/verification/civic-road-zoning-v156/audit-receipt.txt) · [Audit implementation](../../local/verification/civic-road-zoning-v156/audit.rs)

| Seed | Ordinary frontage | Changed building | Measured reason |
| --- | --- | --- | --- |
| 42 | `(115751, −288322)` | Shop to house | The road from the library entrance reaches the frontage only beyond the civic walk budget. |
| 731 | `(58915, 174786)` | Shop to house | The frontage is about 127 m from the library curb in a straight line. Its parallel street requires a longer trip. |
| 83557 | `(−47962, −269956)` and `(−47962, −269946)` | Shop and house to workshops | The same signed works street serves both parcels. The library road detour exceeds 150 m. |

## Native street visits

Matched street visits on RTX 4090 DX12 show the former shop becoming a house in seed 42, and both frontages becoming workshops in seed 83557. Each paired visit matched the three signed player states, all timed events, start and terminal saves after removing the generator version, and 172,800 decoded PCM samples. All four runs used the same executable, preserved the boot session, and reported no new hardware or display alerts. [Matched native views](../../local/verification/civic-road-zoning-v156/native-civic-road-zoning.png) · [Route and capture measurements](../../local/verification/civic-road-zoning-v156/native-civic-road-zoning.json)

## Native gameplay recording

The edited 2:52 recording uses nine chapters from native Bevy footage and retains gameplay audio. It begins with both matched frontage comparisons and a fresh v156 walkthrough. Later chapters show the garden and house, bookshop stock, pottery lesson, separate factory approaches, hotel escalator, and matched cabinet finishes. The reel labels the world generator used in each recording. [Chaptered gameplay recording](../../local/verification/civic-road-zoning-v156/gameplay-recording/survival-lab-native-gameplay.mp4) · [Source and chapter receipt](../../local/verification/civic-road-zoning-v156/gameplay-recording/gameplay-receipt.json)

The continuous v156 workshop visit lasts 28.8 seconds. It follows the signed entrance, opens two doors, walks the workroom aisle while the mechanic and stores clerk work, then crosses to the opposite workshop. The 4090 DX12 receipt records 67 signed player states, a save round trip, and no new hardware alerts. The initial stock approach ended at a square occupied by the mechanic. The recorded route uses the central aisle. The cutaway still shows how sparsely the main workroom is furnished. [Unedited workshop visit](../../local/verification/civic-road-zoning-v156/native-tour/workshop-visit-83557/v156/warm/visit.mp4) · [Recorded route](../../local/verification/civic-road-zoning-v156/native-tour/workshop-visit-83557/v156/warm/frames/observed-route.json)

## Archived replay

The v156 executable replayed the existing v155 seed 731 bookshop save and route on the docked RTX 4090 through DX12. All 16 signed states, 15 timed events, five save files, and 369,600 decoded PCM samples matched. Of 231 raw frames, 79 were identical. The eight selected stills differed by at most five pixels each and four levels in any 8-bit channel. Both capture receipts reported the same boot and no new hardware alerts. [Archive comparison](../../local/verification/civic-road-zoning-v156/archive-bookshop-155.json)

Workspace formatting, strict workspace Clippy, and both focused zoning tests passed. The new test exercises signed approach cost, a parallel street detour, excess grade, and deterministic source ordering.
