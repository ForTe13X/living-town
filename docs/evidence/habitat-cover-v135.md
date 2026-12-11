# Habitat-fitted ground cover in v135

The v135 region fits a low layer of plant cover among existing taller plants and trunks. Dry pasture has bunchgrass and straw. Woodland mixes fern, curled litter, and moss, with the fern and moss weights increasing under mature crowns. Along streams, sedge and rush spread only from water that can reach the plant over the finished ground. [Shared fitter](../../crates/worldgen/src/ecology/habitat_cover.rs) · [Climate fields](terrain-climate-v134.md)

## Fit and placement

The fitter combines 13 m and 5 m patch fields with long-run moisture and warmth. Separate seeded draws set capacity and choose species. Each tile owns at most one root, with up to 180 mm of spread along either horizontal axis. Adjacent roots stay at least 0.64 m apart. A six-tile bank search follows signed water and grade through eligible ground. Crowns contribute shelter within five metres while keeping the trunk tile free. [Habitat checks](..\..\crates\worldgen\tests\ecology\habitat_cover.rs)

The sandbox supplies the committed terrain together with the exact reserved cells for parks, civic sites, public courts, HighStreet planting, frontage yards, working plots, log landings, and planted road verges. The rounded approaches use their signed clear envelopes. Diagonal roads reserve corners touched by the projected shoulder. Roads, bridges, cultivated tiles, and buildings stay clear. Existing movement, ecology, and stock continue to use the established world rules. [Site reservations](../../crates/sandbox_world/src/habitat_cover.rs) · [Integrated regression](..\..\crates\sandbox_world\tests\inhabitants\habitat_cover.rs)

## Original plant assemblies

Seven plant groups have three authored forms and two detail levels each. All 42 prototypes touch ground at their local origin. Vertices stay within 0.277 m of that origin horizontally and reach at most 0.515 m vertically. At maximum scale this leaves clearance between the visible plant and the edge of its owning tile. Each streamed chunk uses one indexed mesh for the whole layer. Both detail levels retain the signed roots and material family. [Art builder](../../tools/art_pipeline/build_habitat_cover.py) · [Bevy batch](../../crates/bevy_client/src/assembly_view/outdoors/habitat_cover.rs)

Native observations report `low_cover_patches` by family in the 25 × 25 m window around the player. This is a root count, so it measures placement independently of camera and plant projection. [Observation](../../crates/bevy_client/src/site_observation.rs)

## Measured site fits

The dry-pasture and mesic-woodland checks count roots on 57–61% and 56–63% of their sampled 25 × 25 m windows, respectively. The authored park received zero wild roots on its 48 owned cells. Signed curve reservations stayed clear over 2,799 cells on four ordinary approaches. Those same 23 chunks still supported 4,447 roots outside the reserved curves. Both signed chunk-seam comparisons reproduced the same plants in their full overlap. [Thirty-window census](../../local/verification/habitat-cover-v135/cpu/cover-census.json)

| Seed and camera stop | Center | Fitted low cover in the window |
| --- | --- | --- |
| 20261117 pasture seam | `(94992, 133000)` | 181 bunchgrass, 198 straw |
| 42 mesic woodland seam | `(−10512, −260500)` | 157 fern, 181 leaf litter, 43 moss |
| 731 damp bank | `(−39366, 129694)` | 39 sedge, 17 rush |

The first dry take showed thin shoots against broad soil. The revised grass and straw models add wider blades and short curved leaves at their bases within the same root envelopes. At 25 pixels per metre, the projected area of every revised form at both detail levels more than doubled when averaged across 16 camera yaws. The other five plant families reproduced their original prototype bytes. The complete 83,900-byte catalog also rebuilt byte for byte. [In-game art revision](../../local/verification/habitat-cover-v135/capture/pasture-20261117/v135/candidate/dry-art-revision.png)

## Native comparisons

Four matched native walks cover the dry pasture, mesic woods, wet bank and its bridge, and the authored pocket park with both gates. They reproduce 122 signed positions, timed actions and cues, and all 1,432,000 decoded audio samples. Initial and terminal save bytes match after normalizing the generator version. [Comparison gallery](../../local/verification/habitat-cover-v135/capture/native-habitat-cover-comparison.png) · [Native receipt](../../local/verification/habitat-cover-v135/capture/native-habitat-verification.json)

The fixed ground-window image measure rose from 5.49% to 6.76% in the dry pasture, 8.60% to 9.07% in the mesic woods, and 0.60% to 1.60% on the damp bank. It counts pixels with a calibrated vegetation color and contrast signature. The signed root counts are measured separately. The park’s lawn, brick, court, and bench samples matched all 47,879 pixels. All 367,125 pixels sampled on the bridge deck matched. [Annotated image windows](../../local/verification/habitat-cover-v135/capture/visible-cover-paired.png) · [Image measure and preserved surfaces](../../local/verification/habitat-cover-v135/capture/visible-cover-paired.json)

Running the same v134 pasture save in the final client reproduced 175 raw frame hashes, all three stop PNG files, the signed route, the raw save bytes, and all 280,000 decoded audio samples. All five final runs used DX12 on the docked RTX 4090. The counted 11 runs include the reused v134 controls and reported no new display, driver, or hardware alerts. Peak GPU temperature was 35.88 °C. The final executable SHA-256 starts `BD0B1F8866C640D4`, and the embedded art SHA-256 starts `EB350E14C7C7F49B`. [Archived-save replay](../../local/verification/habitat-cover-v135/capture/historical-native-verification.json) · [Guard summary](../../local/verification/habitat-cover-v135/capture/guard-summary.json) · [Binary and asset hashes](../../local/verification/habitat-cover-v135/capture/binary-assets-receipt.json)

## Reproduce the CPU checks

Ten focused worldgen tests, three focused Sandbox tests, and 204 client tests passed. One existing client test remains ignored. Workspace formatting and strict all-targets Clippy passed.

```powershell
cargo test --locked -p worldgen --test habitat_cover --test ecology --test regional_climate
cargo test --locked -p sandbox_world --test habitat_cover
cargo test --locked -p sandbox_world --lib habitat_cover::tests
cargo test --locked -p bevy_client --bin sandbox assembly_view::outdoors::habitat_cover::tests
py tools/art_pipeline/build_habitat_cover.py --output local/verification/habitat-cover-v135/art-rebuild/habitat-cover-v135.bin
```
