# Pasture, cut turf and road verges in v197

The prior grocery cameras showed grass tiles with a substrate weighted 62–66% toward exposed mineral soil. The available loose ground therefore read as sand even though the regional classifier found no sand in either unloading view. v197 gives open pasture a continuous mixture of green leaves, straw and small exposed breaks. Moisture and fine-scale cover fields still distinguish damp and dry patches. The signed shoreline keeps its sediment profile.

Signed lawns use a separate short-turf material in tract parks, civic grounds, public courts, employment estates and roadside residential parcels. Shared corner samples soften and lower the rough pasture relief on the grass side of an actual road or paved walk. Bed, curb, crossing, threshold and loading-court geometry still selects its own finish. Illinois Extension describes both cool-season lawn mixtures and the practice of maintaining short growth beside pavement with more varied growth farther away. [Illinois lawn grasses](https://extension.illinois.edu/lawns/preparing-your-lawn) · [Illinois roadside management](https://extension.illinois.edu/blogs/ilriverhort/2026-09-01-late-summer-look-illinois-roadsides)

The two original PBR sets use different repeats and foliage proportions. The short-turf repeat is 2.5 m, and the pasture repeat is 5 m. Separate pigment, height and density fields follow the distinctions studied in Sanctus Dirt and Geo-Scatter. Six KTX2 files with ten periodic mip levels rebuild byte for byte. [Original texture recipe](../../tools/art_pipeline/build_regional_turf.py) · [Private add-on study](../blender-pcg-study.md) · [Local map validation](../../local/verification/landscape-v197/art/ART.md)

## Regional habitat checks

The denser distribution applies to exposed rough grass. Existing site reservations still exclude paths, courts, planted beds, water and canopy contacts. The old v196 grocery saves restore byte for byte and reproduce the original root placements. Six worldgen tests and three Sandbox tests verified deterministic grass mixes, exact shaded and riverbank controls, and ordinary regional plots.

| Ordinary 25 × 25 m sample | v196 rough grass roots | v197 rough grass roots |
| --- | ---: | ---: |
| Seed 42 grocery unloading court surroundings | 86 | 118 |
| Seed 81 grocery unloading court surroundings | 84 | 125 |
| Seed 20261117 pasture | 379 | 514 |

[Root and save receipts](../../local/verification/landscape-turf-v197/cpu-fit) · [Signed regional habitat tests](..\..\crates\sandbox_world\tests\inhabitants\habitat_cover.rs)

## Native comparisons

The pocket park shows short turf between the benches and signed curb. The adjacent meadow and mulched bed remain distinct. All 11,703 pixels in the matched asphalt control crop are identical across the two versions. [Exact crop coordinates and RGB check](../../local/verification/landscape-turf-v197/park-path-pixel-check.json)


Six guarded native replays compared the same cameras and gameplay in the pasture, the Pocket park and the grocery loading yard. The signed routes, decoded game audio and saved checkpoints match after normalizing the generator version. The grocery replay includes the van reversing into the loading court, unloading, stocking and picking up the first jar. The visits recorded 175, 388 and 851 frames per build at 1440 by 900 and 15 fps. All six ran on the RTX 4090 via DX12 on the same boot. Ten focused renderer tests, formatting and strict workspace Clippy passed.

[Matched native frame crops](../../local/verification/landscape-turf-v197/native-rgb-crop-grid.png) · [Pasture replay](../../local/verification/landscape-turf-v197/native/pasture-20261117/v197/warm/visit.mp4) · [Pocket park replay](../../local/verification/landscape-turf-v197/native/pocket-13781/v197/warm/visit.mp4) · [Grocery replay](../../local/verification/landscape-turf-v197/native/grocer-42/v197/warm/visit.mp4) · [Replay and archive verification](../../local/verification/landscape-turf-v197/native-archive-receipt.json)
