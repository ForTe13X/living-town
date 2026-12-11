# Woodland floor material, v211

The floor combines an original dark humus base, grouped ochre and russet leaf litter, fine twigs, and small moss patches. Its albedo, tangent normals, and packed occlusion and roughness use the existing five-metre repeat. Authoring separates the pigment and relief fields, a technique observed in the local Sanctus material study. Illinois upland woodland supplies the ecological reference for leaf litter and organic soil in the ground layer. [Map authoring](../../tools/art_pipeline/build_woodland211_floor.py) · [Blender study](../blender-pcg-study.md) · [Illinois DNR upland forest](https://dnr.illinois.gov/education/cdhabitatmain/cdhabitatuplanddeciduousforest.html) · [Forest floor layers](https://www.govinfo.gov/content/pkg/GOVPUB-A13-PURL-gpo237486/pdf/GOVPUB-A13-PURL-gpo237486.pdf#page=25)

The surface now samples shelter from the same signed natural crowns that supply the understory. Damp shade favors the organic layer. Exposed forest retains more mineral soil and herbs, and the existing shoreline weights continue to mix down to silt. Four shared tile centres contribute to each ground corner. The 26 × 26 shelter field is prepared once when a material chunk first encounters an eligible forest tile in its footprint. Grass-only chunks bypass the field. [Signed shelter](../../crates/worldgen/src/ecology/habitat_cover.rs) · [Substrate mix and material selection](../../crates/bevy_client/src/assembly_view/substrate.rs)

The floor occupies the original litter slot. The material cache distinguishes the woodland version when the game restores a save. Artist variants keep one ground mesh, the same shader bindings, and the earlier litter maps for v210 and older worlds. The three new 512² KTX2 files total 1.53 MB with ten mip levels each. They rebuilt byte for byte. In mip 2 the map's median luma fell from 153 to 98 while local luma standard deviation increased from 8.76 to 13.47. This comparison measures the material input at an estimated camera mip. Material swatch (external artifact: `verification/woodland-floor-v211/art/woodland-floor-camera-swatch.png`) · Map audit (external artifact: `verification/woodland-floor-v211/art/woodland-floor-audit.json`)

## Shelter on the composed surface

The two nine-chunk samples used finished ground near the recorded woodland starts. Their median forest shelter values were 52 and 49 on the fitter's 0–95 scale. All 3,492 sampled quarter-metre seam coordinates agreed between adjacent chunks. [Seed 42](../../local/verification/woodland-floor-v211/shelter-audit-42.json) · [Seed 20261117](../../local/verification/woodland-floor-v211/shelter-audit-20261117.json)

## Native woodland comparisons

The seed 42 walk covered 58 signed steps in the mesic stand. The seed 20261117 walk covered 52 steps beside a retained, graded county road. Both v210–v211 pairs matched routes, stop arrivals, terminal saves apart from the generator version, and decoded PCM audio on the docked RTX 4090 using DirectX 12. The seed 42 control reuses the v210 capture at the same signed stops. The two v211 walks total 481 frames at 15 fps. They were recorded before the canopy lookup optimization. [Before-and-after views](../../local/verification/woodland-floor-v211/matched-woodland-soil.png) · 32-second gameplay (external artifact: `verification/woodland-floor-v211/woodland-floor-gameplay.mp4`)

The displayed forest-interior and roadside shots both show darker organic ground and more legible leaf patches. In the corresponding full frames, pixels whose RGB values changed by more than five in any channel had a median luma of 154→120 on seed 42 and 159→121 on seed 20261117. [Native comparison receipt](../../local/verification/woodland-floor-v211/native-checks.json)

## Streaming workload

The final build filters crown candidates to the required six-metre halo before querying their terrain. The full and bounded queries returned the same ordered stems and shelter fields in the signed test fixtures. The bounded queries made 71–76% fewer terrain calls in those fixtures. On the two composed woodland sites, all 12,168 sampled shelter centres matched byte for byte before and after the optimization. The small resident-chunk probes measured median preparation of 0.46→0.48 ms for seed 42 and 0.46→0.55 ms for seed 20261117. [Bounded canopy query](../../crates/worldgen/src/ecology.rs) · [Exact shelter comparison](../../local/verification/woodland-floor-v211/shelter-exact-comparison.json)

The live runs used the same 58-step route at 1440 × 900 with recording disabled and a focused window. Each paired comparison used one executable for both generator versions.

| Build and generator | Game-update p95 | Stream CPU p95 | Outdoor chunk CPU p95 |
| --- | ---: | ---: | ---: |
| Initial v211 build, v210 control | 17.91 ms | 3.66 ms | 2.23 ms |
| Initial v211 build, v211 floor | 17.48 ms | 7.01 ms | 2.30 ms |
| Final v211 build, v210 control | 17.71 ms | 3.39 ms | 2.26 ms |
| Final v211 build, v211 floor | 17.53 ms | 5.20 ms | 2.24 ms |

Each value comes from one run. The new material still adds CPU work to the stream step on this route. The final game-update p95 remained close to the control and above the existing 16.67 ms target. [Live and video checks](../../local/verification/woodland-floor-v211/native-checks.json)

Four client substrate tests, five focused worldgen ecology tests, workspace formatting, and warning-denying Clippy passed.
