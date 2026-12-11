# Skinned explorer in regional play

Generator v97 presents the explorer as one deforming mesh in ordinary regional play. The original field jacket, backpack, cap, jeans and boots use shaped garment pieces and vertex colours. Four-weight skinning blends the geometry around shoulders, elbows, knees and ankles. The asset stands 1.527 m tall in its bind pose, with the soles at ground level. It has 3,137 vertices, 5,884 triangles and one opaque primitive. Blender 5.2.2 imported the mesh with the expected 12-bone skin, and the builder regenerated the GLB byte for byte. [Original mesh builder](../../tools/art_pipeline/build_explorer_skin.py)

The mesh uses the existing explorer joints. The game still derives steps, heading and grip from the simulation and existing interaction poses. Bevy checks inverse bind matrices, index limits and normalized weights before showing the skin. The rigid figure supplies the visible fallback as the asset loads or if validation fails. Older regional saves and the specialized industry demo use their established presentation. [Skin binding](../../crates/bevy_client/src/explorer_skin.rs) · [Explorer pose driver](../../crates/bevy_client/src/explorer_figure.rs)

## Native Radeon comparison

| v96 explorer | v97 explorer |
| --- | --- |
| ![Rigid explorer from the native garden camera](../media/explorer-v96.jpg) | ![Skinned field explorer with curved sleeves, raised pockets, and fitted boots in the same native view](../media/explorer-v97.jpg) |

The Radeon 8060S rendered both versions on DirectX 12. The formal garden walk checks gait in an open scene. The cabinet route lifts, transfers and returns the player's real bonsai. A fresh process loads the checkpoint with the bonsai in hand and completes the transfer. The captures use the ordinary game camera. The crops above enlarge the same native region in both versions.

![The skinned explorer holding the bonsai during its return to the cabinet](../media/explorer-bonsai-v97.jpg)

| Replay | Identical signed positions | Identical events | Byte-identical decoded samples |
| --- | ---: | ---: | ---: |
| Formal garden | 73 | 5 | 481,600 |
| Cabinet transfer | 3 | 34 | 369,600 |
| Held-save resume | 3 | 24 | 275,200 |

All six runs round-tripped their native saves. The held checkpoint and all three paired terminal saves matched after normalizing the generator field. The binding regression rejects swapped joint matrices and indices beyond the rig.

The public pilot covers the player explorer. The v98 resident pass applies the same approach to body and wardrobe variation. Baked Animation Layers clips remain in the character overhaul. [Skinned resident evidence](skinned-residents-v98.md) · [Private Blender intake and rig measurements](../blender-pcg-study.md#garden-and-character-intake)
