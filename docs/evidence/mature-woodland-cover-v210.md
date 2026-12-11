# Fuller woodland and ground cover, v210

The ground-cover fitter fills selected gaps with grass, ferns, moss, litter, rushes, and sedges according to moisture, shelter, and distance from water. Existing roots retain their species, variant, and density. The new patches use the finished ground and keep the existing exclusions for cultivated fields, entrances, drives, and managed plantings. Additions keep space for exposed soil and protect a one-tile buffer from hardscape on dry sites. [Habitat fitter](../../crates/worldgen/src/ecology/habitat_cover.rs) · [Ground reservations](../../crates/sandbox_world/src/habitat_cover.rs)

Natural oak and birch fill more of the view where their wider crowns fit inside the finished forest footprint. The fit includes crown overhang and the sub-tile planting offset. At openings and forest edges it uses the compact forms wherever the extended canopy would cross another ground type. The original trunks, roots, planting positions and species stay in place. Lateral scaffold branches support the wider leaf sprays. The mature forms use the same number of vertices, triangles and per-tree render entities at each distance as their earlier forms. [Canopy fit](../../crates/bevy_client/src/assembly_view/canopy.rs) · [Branch geometry](../../crates/bevy_client/src/assembly_view/canopy/refined.rs)

Illinois natural-area classification distinguishes open savanna, woodland and closed forest by canopy cover. This pass uses a wider canopy in compatible interior conditions and keeps the transition from woodland to grass readable. The purchased Geo-Scatter border mask computes spatial clearance separately from placement. Its source was inspected locally. Here the bound comes from the original tree mesh and is checked against signed forest tiles. The previous botaniq analysis provided the reference for separate trunk and leaf geometry. [Illinois Natural Areas Inventory](https://naturalheritage.illinois.gov/content/dam/soi/en/web/naturalheritage/documents/INAI%20Standards%20and%20Guidelines_NAEC%20Approved%202-28-23.pdf#page=44) · [Blender study](../blender-pcg-study.md)

The original grass, straw, fern, and sedge variants add layered basal foliage while keeping the broad silhouette inside the signed metre tile. The detailed Near ground-cover mesh is limited to 48,000 triangles per chunk. Lower-cost forms carry the remaining roots within the same mesh. In matched prototype renders at 46 px per metre, the new light forms increased silhouette area by 24% for grass, 60% for ferns, and 77% for sedges. [Ground-cover projection](../../crates/bevy_client/src/assembly_view/outdoors/habitat_cover.rs) · [Authoring recipe](../../tools/art_pipeline/build_dense_habitat_cover.py) · Prototype comparison (external artifact: `verification/dense-habitat-cover-v210/art/prototypes.png`)

## Cover in ordinary worlds

The census reads the composed terrain in nine 24 m chunks around each signed witness. The bank sample is centered on the stop by the water. All earlier roots remain at the same addresses with the same species, variant, and density. The estimated crown areas are the union of the measured crown envelopes on a half-metre grid, with the adjoining tree placements included at the window edge. [Census records](../../local/verification/mature-woodland-v210/census.json)

| Witness | v209 ground-cover roots | v210 ground-cover roots | Changes |
| --- | ---: | ---: | --- |
| Seed 42 woodland | 3,152 | 3,875 | Added 260 ferns, 367 litter patches, and 96 moss patches |
| Seed 20261117 pasture | 4,158 | 4,520 | Added 134 bunchgrasses and 228 dry-grass patches |
| Seed 731 lake fringe | 1,318 | 1,478 | Added 40 rush and sedge roots and 120 grass roots |

The woodland window's 178 trunks admitted wider crowns. Their estimated plan coverage grew from 1,770 to 2,952 m², or from **34.1% to 56.9%** of the sample. The signed source still supplies the original root identities, vertical scales, and species. Crown fit and sampling program (external artifact: `verification/mature-woodland-v210/measure-habitat.rs`)

## Live woodland performance

The same v210 development executable ran both generator versions through the 58-step woodland route at 1440 × 900 on the docked RTX 4090 using DirectX 12. Both windows stayed focused. Recording was disabled and the route profiler warmed the scene for two seconds before sampling. It now times a newly attached outdoor chunk separately from the earlier stream mesh timer. [Live route measurements](../../local/verification/mature-woodland-v210/woodland-live-profile.json)

| Version | Update samples | Update p50 | Update p95 | Outdoor chunk CPU p95 |
| --- | ---: | ---: | ---: | ---: |
| 209 | 852 | 16.66 ms | 17.71 ms | 2.21 ms |
| 210 | 850 | 16.66 ms | 17.47 ms | 2.52 ms |

The larger woodland held a similar update cadence on this route while increasing the sampled outdoor chunk p95 by 0.30 ms. Each p95 uses one run per version. The existing 16.67 ms p95 target remains open. GPU pass time, startup, and larger camera distances still need their own measurements.

## Matched native walks

The woodland, pasture, and lake-fringe itineraries covered 58, 36, and 95 signed steps. The matching v209 and v210 recordings on the docked RTX 4090 preserved signed routes, stop arrivals, terminal saves apart from the generator version, and decoded PCM audio. The three v210 walks total 740 frames at 15 fps. The woodland comparison shows fuller crowns and stronger shade on the existing pale substrate between plants. [In-game comparisons](../../local/verification/mature-woodland-v210/matched-vegetation-views.png) · 49-second gameplay reel (external artifact: `verification/mature-woodland-v210/woodland-and-meadow-gameplay.mp4`) · [Native verification](../../local/verification/mature-woodland-v210/native-checks.json)

Six canopy tests, five client ground-cover tests, and eight worldgen habitat tests passed. The authored plant catalog rebuilt byte for byte. Workspace formatting and warning-denying Clippy passed.
