# HighStreet side and rear understory

The low planting fit starts from the built street, the shops' signed service routes, and natural ground that can take cover. Both compact and standard HighStreet compounds can use it. The shop front stays legible, and the vegetation gains density and height variation along the sides and beyond the working court. The earlier concept plate shows the intended hierarchy. [Original concept and placement survey](compact-highstreet-v90.md#visual-direction-and-reusable-fitting)

The prior installed mixed-use sample counted authored ground cover and ornament on 46 of 296 remaining natural cells facing the street and on 459 of 1,531 along the sides or rear. That samples baked map dressing. Geo-Scatter's source separates the hard placement mask, density and scale. The sampled botaniq composite mixes separate height bands. This fit applies that separation to the signed Bevy parcels and uses original visuals. [Local reference survey](../../local/reports/compact-trade90/coverage/README.md) · [Add-on source measurements](../blender-pcg-study.md#source-backed-generator-work-v87)

The installed Java build screens the floor and exterior condition before admitting a plant category. A separate update resolves the seasonal form and bloom for the selected plant. The flowerbed category recognizes placed plants and leaves admission to the authored map. Keeping admission and presentation separate also lets a Bevy plant keep its root when the visual tier changes. [Private Java bytecode study](../../local/reports/highstreet-cover92/java/README.md)

## Placement and coverage

The fitter uses the finished regional plan. It looks up to six metres beyond the compound's signed bounds and stays behind the public thresholds. Each Grass anchor needs eight feature-free natural neighbours and clear overhead space. Active compounds, gardens, civic sites, yards, tracts, drives and parking take precedence. Where two eligible halos overlap, the nearer compound owns the plant. The compound address resolves exact ties, and each anchor is emitted only by its own chunk. A seeded density field gives the planting fuller groups and intervening gaps. Independent fields select the form, size, yaw and root offset. The root can move up to 22 cm along either axis. Even the widest plant extends at most 62 cm along either axis from the cell centre, within the checked natural neighbour ring. [World generator](../../crates/worldgen/src/regional/tract/compound/highstreet/cover.rs) · [Clearance and archive regression](..\..\crates\worldgen\tests\buildings\highstreet_cover.rs)

The five-seed census found 68,559 roots on 123,688 eligible cells, or **55.43% coverage**. All 342 surveyed sites received plants, including 76 compact sites. The population contains 34,361 grasses, 29,943 forbs, and 4,255 flowers. A reverse-order check reproduced 145 nonempty chunk outputs exactly. On seed 99173, all 14,524 placements also passed the building ownership and ground blocker checks. [Final census](../../local/reports/highstreet-cover92/world/final-census.log) · [Blocker census](../../local/reports/highstreet-cover92/world/final-blocker-census.log) · [Reproduction](../../local/reports/highstreet-cover92/world/README.md)

## Compatible art tiers

The survey kit accepts `--fixture-tier base|detailed`. Each HighStreet plant passes the same root, yaw, radius and height to either tier. Both tiers group grass fans, broad leaves and flower heads into one opaque mesh per planted Near or Mid chunk. Detailed adds shorter inner leaves under longer blades, varies the base and tip shading, and divides the flower centres and petals. Across 110,592 paired placements, both tiers had identical bounds, grounded roots, and the same maximum height. The measured radial extent stayed inside the signed radius across every yaw, representative variants, four scale pairs, and varied root offsets. [Bevy projection](../../crates/bevy_client/src/assembly_view/outdoors/highstreet_cover.rs) · [Geometry audit](../../local/reports/highstreet-cover92/art-qa/envelope.log)

| Plant family | Base triangles | Detailed triangles |
| --- | ---: | ---: |
| Grass | 14 | 60 |
| Forbs | 14 | 60 |
| Flowers | 38 | 114 |

## Native verification

Bevy captured all seven fixed-step recordings on the NVIDIA GeForce RTX 4090 using DX12. The compact route tests both shops, both rear doors, four real stock actions and the upstairs flat. The standard route approaches the actual shoulder from the street via the service lane. With the same executable and camera stops, the v90 and v91 runs have identical signed trails and decoded audio. Terminal saves differ only in the generator field. The v91 Base and Detailed short visits both transfer the notebook through the rear door and produce byte-identical saves. [Compact video](../../local/evidence/highstreet-cover92/final/compact-731/v91-detailed-full/visit.mp4) · [Standard video](../../local/evidence/highstreet-cover92/final/standard-42/v91-detailed-full/visit.mp4)

| Matched visit | Exact recorded positions | Stock actions | Decoded PCM | Terminal saves |
| --- | ---: | ---: | --- | --- |
| Compact v90 and v91 | 111 | 4 | Exact | Exact after generator field normalization |
| Standard v90 and v91 | 21 | 0 | Exact | Exact after generator field normalization |
| Compact v91 Base and Detailed | 38 | 2 | Exact | Byte-identical |

The standard site gives the clearest view of the mixed grass, broadleaf and flower groups. The compact view shows the shorter grass along the pavement. Open lawn remains between groups in both views. [Compact comparison](../../local/evidence/highstreet-cover92/final/compact-shoulder.jpg) · [Standard comparison](../../local/evidence/highstreet-cover92/final/standard-shoulder.jpg) · [Exact compact receipt](../../local/evidence/highstreet-cover92/final/compact-full-archive.json) · [Exact standard receipt](../../local/evidence/highstreet-cover92/final/standard-archive.json) · [Exact visual-tier receipt](../../local/evidence/highstreet-cover92/final/compact-close-tiers.json)

The focused HighStreet regressions, workspace library tests, formatting and strict all-target Clippy pass. [Clearance regression](../../local/reports/highstreet-cover92/final-world-regression.log) · [Workspace library tests](../../local/reports/highstreet-cover92/final-workspace-lib-tests.log) · [Strict Clippy](../../local/reports/highstreet-cover92/final-workspace-clippy.log)
