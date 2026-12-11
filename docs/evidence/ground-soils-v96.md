# Worked loam and managed garden beds

The old field renderer drew flat strips of crop colour over a single dry-mud scan. Generator v96 gives exposed land and managed beds separate materials. Unworked field patches show loam directly. Worked patches add low ridges shaded by the same texture, with tapered row ends beside pavement and other field edges. World-space tone varies across the field and matches at shared tile corners, including negative chunk seams.

Formal gardens, neighborhood squares, library planting beds and raised hospital beds use bark mulch at their existing fitted coordinates. The mulch has a separate grain, bark-chip relief, and roughness. It remains inside the bed footprint. Village-green beds keep their leaf-litter finish. [Ground projection](..\..\crates\bevy_client\src\assembly_view\mod.rs) · [Material batches](../../crates/bevy_client/src/assembly_view/surfaces.rs)

The two original materials repeat over 3.5 m for loam and 2.4 m for mulch. Each set contains sRGB albedo, OpenGL normals, and packed occlusion, roughness and metalness. Bevy 0.20.1 decoded all six 512 px KTX2 images and their ten mip levels. The builder reproduced all six files byte for byte. [Material builder](../../tools/art_pipeline/build_ground_soils.py)

## Native ground comparison

The final Bevy build recorded ordinary sites on the Radeon 8060S with DirectX 12. Seed 76423 shows exposed loam beside the industrial passage. Seed 731 shows bark mulch along the formal garden's central walk. A seed-42 raised hospital bed provides a tighter view of the same bark material. The renderer tests cover the graded ridge envelope, matching world-space tone across negative and positive chunk edges, and correct batching for both flat and raised beds.

| Original ground | v96 material |
| --- | --- |
| ![Old flat tan crop bands beside the industrial passage](../media/soil-field-v95.jpg) | ![New exposed loam beside the same industrial passage](../media/soil-field-v96.jpg) |
| ![Original garden ground colours](../media/soil-formal-garden-v95.jpg) | ![Original bark mulch material in the existing formal garden beds](../media/soil-formal-garden-v96.jpg) |

| Visit | Matched signed positions | Byte-identical decoded samples |
| --- | ---: | ---: |
| Industrial passage | 33 | 356,800 |
| Formal garden | 73 | 481,600 |
| Hospital bed still | 1 | — |

Each pair produced exact route events and terminal saves after normalizing the generator field. All six runs passed their native save round trip. [Blender tree, material and character intake](../blender-pcg-study.md#garden-and-character-intake)
