# Site-fitted park beds in v87

Formal gardens, neighborhood squares and village greens derive their planting from the final signed park. A connected bed gets a stable address, a program-dependent intake and a spaced group of shrubs. A .40 m horizontal envelope checks the neighboring cells it touches. Shrub centers keep at least 3 m from each official gate and 2 m from one another and the established trunks. The minimum center distance to a bench is about 2.24 m. Pavilion roofs and occupied ground are excluded from the new understory.

The shorter layer responds to the nearest selected shrub or canopy stem and the distance to the actual protected ground edge. Short flowers can give an existing formal bed a low color layer. Village greens admit more bare ground and use less flowering cover. Compact parks with no usable bed or canopy can fit a low patch in the deepest legal lawn verge. Civic beds and parks share the component and clearance functions. Their placement recipes differ with the site program.

The park projects shrubs with rooted branches and the existing civic foliage builder in its terrain batch. Existing grass, leaf-litter and soil scans give lawns and beds their own materials. Short flower cards remain the general layer. A stable selection of near 40 cm accents uses the existing measured flowering mesh slot. The default slot uses the original asset, with a private botaniq comparison through a local asset root. Planting comes from ordinary site generation and the client selects detail from the signed records.

## Survey results

Seeds 42, 731, 13781 and 99173 produce 54 parks. All 33,855 ground cell records and 91 canopy records match v86, including geometry, routes and chunk addresses. All 49 parks spanning a chunk seam can be reconstructed in reverse order. Every admitted understory disc passes the independent v87 obstruction checks. The 24 parks with no former beds or canopy have 44–88 lawn cells and receive 28 low patches in total. [Private survey](../../local/reports/landscape-fit87/census/summary.md)

| Placement | v86 | v87 |
| --- | ---: | ---: |
| Trees | 91 | 91 |
| Shrubs | 1,189 | 423 |
| Flowers | 2,535 | 1,435 |
| Ground cover | 861 | 273 |
| Understory cells adjacent to pavement | 1,500 | 358 |

The movement proof followed both gates and the existing pavilion or center walk at four parks. The 33-step compact formal garden, 72-step full formal garden, 72-step neighborhood square, and 94-step village green preserve their exact signed paths. Both generator versions reproduce their start and terminal saves on cold load. The raw saves match across versions after normalizing the version field. [Movement and save receipts](../../local/reports/landscape-fit87/census/receipt.json)

## In-game comparison

One Bevy executable rendered versions 86 and 87 through the same compact and full formal garden routes. All five run logs report the NVIDIA GeForce RTX 4090 and DX12. The compact controls record 225 frames and 360,000 identical decoded PCM samples in each version. The full garden records 301 frames and 481,600 identical samples in all three runs. Captured player positions and terminal save bytes match after normalizing the generator field. The matched game frames show the new ground finishes, spaced shrubs and the compact verge patch. [In-game frames](../../local/evidence/landscape-fit87/final/matched-parks.jpg) · [Full garden walk](../../local/evidence/landscape-fit87/final/formal-garden-731/v87-original/visit.mp4) · [Compact walk](../../local/evidence/landscape-fit87/final/compact-witness/v87-original/visit.mp4) · [Native comparison receipts](../../local/evidence/landscape-fit87/final/image-and-binary-comparison.json)

The private asset run swaps the 1,920-triangle default flowering mesh for three purchased botaniq coneflowers sharing one mesh and two textures. The private assembly has 7,752 instance triangles and measures a 0.326 m radius at one metre normalized height. It uses the same near scene slot and fits the signed envelope. Its visual effect at the standard game camera is small. The video and the saved positions provide the controls for a later near-detail or performance evaluation. [Flowering slot comparison](../../local/evidence/landscape-fit87/final/flowering-slot-comparison.jpg) · [Private assembly measurements](../../local/evidence/civic-planting82/botaniq-cluster-receipt.json) · [Native route and audio comparison](../../local/evidence/landscape-fit87/final/formal-garden-731/comparison.json)

Workspace formatting and strict all-target Clippy passed. The workspace library sweep passed 166 tests with one ignored. The focused park and civic suites passed six tests, and the final compact fit has its own passing regression. [Private logs](../../local/reports/landscape-fit87)

[Source observations and next milestones](../blender-pcg-study.md#source-backed-generator-work-v87) · [Park fit](../../crates/worldgen/src/regional/neighborhood_park/planting/beds.rs) · [Shared clearance](../../crates/worldgen/src/regional/landscape.rs)
