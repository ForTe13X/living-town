# GPU-baked cabinet walnut in v140

The existing lounge cabinet gets a new walnut finish using the material-repair approach tested in the Living Town asset pipeline study from 28 November 2026. That study kept the approved counter mesh and changed its material maps. Survival Lab uses the same order of work on its own cabinet. The original cabinet provides the color reference, UVs, physical fixture, and measured supports. The retained parts include the drawer pulls and the separately mounted reading lamp. [Original cabinet](../../tools/art_pipeline/build_parlor_seating.py) · [Versioned lounge projection](../../crates/bevy_client/src/assembly_view/dressing/lounge.rs)

## Bake and asset preservation

Blender 5.2.2 ran two light-free Cycles passes on the RTX 4090 CUDA device. The first added finer grain to the existing cabinet color. The second baked the relief and roughness fields. Wrapped derivatives of the relief produce an OpenGL tangent-space normal map. The resulting 512 × 256 color, normal, and packed roughness images are embedded in the new GLB. Original material color factors and the roughness multiplier are retained. Bevy generates the tangent frame at load from the original normals and UVs. [Bake tool](../../tools/art_pipeline/bake_parlor140_materials.py) · [First bake receipt](../../local/verification/parlor-polish-v140/cuda-001/maps/walnut-bake.json)

The two bounded CUDA runs took 3.49 and 3.35 seconds end to end. They produced byte-identical images and identical GLBs. The warmer run peaked at 34.79 °C with no new hardware or display alert. The appender kept all 35,988 bytes of the original binary payload and the original 14 buffer views. The research comparator confirmed identical decoded geometry, UVs, normals, and scene hierarchy. The book and cup arrangements, stock tray, and lamp share the original 720 mm cabinet deck. [Append tool](../../tools/art_pipeline/polish_parlor140_cabinet.py) · [Exact structural check](../../local/verification/parlor-polish-v140/asset-contract.json) · [Research comparator report](../../local/verification/parlor-polish-v140/research-preservation.json) · [GPU guards](../../local/verification/parlor-polish-v140/cuda-002/gpu-guard.json)

## Native comparisons

The material change is subtle at the ordinary camera. The compact seed 42 media room shows the walnut in dim ambient light. The separate reading room shows it under the cabinet lamp. The test found 2,675 changed pixels around the compact cabinet and 2,008 around the lamp-lit cabinet. The largest channel differences were 14 and 15. All 163 sampled tray and lamp pixels matched exactly. [Native before and after with detail insets](../../local/verification/walnut-cabinets-v140/capture/native-walnut-detail.png) · [Retained components](../../local/verification/walnut-cabinets-v140/capture/retained-components.json)

The pairs matched all 42 signed states, timed events, notebook and pencil transfers, and 777,600 decoded PCM samples per version. Initial, stock checkpoint, and terminal save bytes matched after normalizing the generator version. Loading the v139 reading room in the new executable selected the original finish and matched its saves and audio exactly. It matched 99 of 238 raw frame hashes and three of eight held images. Each other held image differed by one pixel. All five guarded DX12 captures selected the RTX 4090 without new hardware or renderer alerts. Strict workspace Clippy and the three focused lounge tests passed. [Matched route data](../../local/verification/walnut-cabinets-v140/capture/native-walnut-cabinet-verification.json) · [Archived replay](../../local/verification/walnut-cabinets-v140/capture/historical-native-verification.json) · [GPU guards](../../local/verification/walnut-cabinets-v140/capture/guard-summary.json)

## Reproduce the asset

```powershell
blender -b --factory-startup --python-exit-code 1 -P tools/art_pipeline/bake_parlor140_materials.py -- local/verification/parlor-polish-v140/rebuild
py -3.12 -B tools/art_pipeline/polish_parlor140_cabinet.py --maps local/verification/parlor-polish-v140/rebuild --output local/verification/parlor-polish-v140/rebuilt-cabinet.glb
```
