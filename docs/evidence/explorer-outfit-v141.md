# Fitted explorer materials in v141

The existing field surveyor gains a fitted clothing atlas. The canvas body and sleeves, denim, two pack surfaces, and leather boots have separate color and roughness fields. Panel wear, cuffs, knees, and the pack flap use the original garment geometry and dyes. Face, hands, hair, and trim share a neutral chart. The bake adapts the Living Town study’s practice of repairing materials on an approved asset and comparing its protected data after export. Here the protected data include the rig and bind pose. [Atlas authoring](../../tools/art_pipeline/build_explorer141_outfit.py) · [Shader fields](../../tools/art_pipeline/bake_explorer141_outfit.py)

## CUDA bake and rig preservation

Blender 5.2.2 baked six original shader charts on the docked RTX 4090 through CUDA. Packing adds measured gutters around each chart and embeds the 1024 × 512 color and roughness maps in the GLB. The two guarded runs took 4.60 and 4.57 seconds and produced byte-identical GLBs. Neither run logged a new hardware alert. [First bake](../../local/verification/explorer-outfit-v141/cuda-001/maps/explorer141-outfit.json) · [Repeat bake](../../local/verification/explorer-outfit-v141/cuda-002/maps/explorer141-outfit.json)

The new asset appends UVs to the 3,137 existing vertices. Its original 236,840-byte binary payload is exact. All 5,884 triangles, vertex dyes, normals, weights, 12 joints and inverse bind matrices preserve their original values. Each triangle samples one padded atlas chart. The original model remains the asset for archived saves. [Independent asset audit](../../local/verification/explorer-outfit-v141/independent-asset-audit.json)

The pass uses color and roughness to express wear. The cylindrical garment pieces share planar charts, so the model retains its existing surface normals. A tangent-space relief map would need the front and back surfaces charted separately.

Bevy validates the loaded rig and image handles before showing the textured explorer. It uses the existing joint entities and pose driver. The neutral chart retains the original runtime roughness. The same material selection follows the active generator version when a skinned save is restored. [Runtime binding](../../crates/bevy_client/src/explorer_skin.rs)

## Native play

Paired RTX 4090 captures compare ordinary movement and wrench transfers in the seed 21911 service yard, a two-handed bonsai transfer in the seed 42 house, and a cold return from each run’s exact native held save. The wardrobe difference is subtle at the normal camera. The first two sample frames change 1,546 and 1,697 pixels around the explorer, with a maximum difference of eight in any 8-bit color channel. All three sampled backgrounds and the 1,984-pixel indoor resident sample match exactly. [Native comparison](../../local/verification/explorer-outfit-v141/capture/native-explorer-comparison.png)

The three pairs matched 34 signed states, timed actions and 1,105,600 decoded 16-bit PCM samples per version. The starting, checkpoint and terminal saves matched byte for byte after normalizing the generator field. The v141 executable loading the v140 service-yard save selected the original skin. All archived save bytes and 460,800 decoded samples matched. Of 288 raw frame hashes, 202 matched. Six of nine stop shots were exact and each remaining stop shot differed by one pixel. All seven native launches selected RTX 4090 DX12 and logged no new hardware or display errors. [Paired replay](../../local/verification/explorer-outfit-v141/capture/native-comparison.json) · [Archived replay](../../local/verification/explorer-outfit-v141/capture/historical-comparison.json)

Strict workspace Clippy passed, together with eight explorer tests, six audio tests, and the regional save generator test. The focused explorer coverage includes rig validation, gait, two-handed reach, and planted feet.

## Rebuild

```powershell
blender -b --factory-startup --python-exit-code 1 -P tools/art_pipeline/build_explorer141_outfit.py -- local/verification/explorer-outfit-v141/rebuild
```
