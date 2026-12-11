# Fitted farm gardens and regional trees

Generator v99 fits two 0.8 m beds behind ordinary county-road farmhouses. The existing four-metre garden depth provides a full-cell service aisle, an outer walk and a clear headland at either end. The parcel bearing rotates the whole assembly. The two runs select cabbage, red-stemmed chard and staked beans from the site seed. Raised loam distinguishes the planted rows from the chipped bark walking surfaces. Crop geometry is batched with the ground chunk. Farm tiles retain their original terrain and movement rules. [Signed farm parcels](../../crates/worldgen/src/regional/farmsteads.rs) · [Garden projection](../../crates/bevy_client/src/assembly_view/farm_garden.rs)

Oaks use thicker branching, darker furrowed bark and broad overlapping sprays. Birches use pale, scarred bark, slimmer branch tiers and an original cutout of pointed, veined leaves. A deterministic builder produces six mipmapped KTX2 maps. The oak spray reuses the project's existing image with alpha-aware mipmaps. Bark uses separate colour and normal maps. Trunk and crown remain independent so the camera can clear the crown over the player. The three detail levels fit the same maximum radial and vertical bounds already used by the tree slots. Near, medium and far meshes use 1,184, 496 and 260 triangles for oak and 1,328, 572 and 300 for birch. [Canopy geometry](../../crates/bevy_client/src/assembly_view/canopy/refined.rs) · [Material builder](../../tools/art_pipeline/build_tree_materials.py) · [Local add-on study](../blender-pcg-study.md#garden-and-character-intake)

The working orchard uses four smaller trained trees. Each tree carries seven sockets derived from its own branches and fits a 0.70 m radius inside the plot. The existing harvest quantity selects occupied sockets. The earlier farm and tree presentation remains available when opening a v98 save. [Orchard projection](../../crates/bevy_client/src/gameplay/harvest_view.rs)

## Native Radeon comparison

The same build recorded the v98 and v99 scenes on an AMD Radeon 8060S using DirectX 12. Each row uses the same player position and camera in both versions.

| v98 | v99 |
| --- | --- |
| ![The bare rear soil plot beside the farmhouse](../media/farm-garden-v98.jpg) | ![Raised rows of cabbage, beans and chard with a bark aisle behind the farmhouse](../media/farm-garden-v99.jpg) |
| ![The earlier oaks and birches along the woodland crossing](../media/woodland-v98.jpg) | ![Species-specific branching, bark and canopies at the same crossing](../media/woodland-v99.jpg) |
| ![Earlier orchard projection with scattered apples](../media/trained-orchard-v98.jpg) | ![Compact trained trees with apples placed below individual branches](../media/trained-orchard-v99.jpg) |

![The fitted rear beds on a farm with a different bearing in seed 731](../media/farm-garden-cross-bearing-v99.jpg)

| Replay | Seed | Identical signed positions | Identical events | Byte-identical decoded audio samples |
| --- | ---: | ---: | ---: | ---: |
| County farm garden | 42 | 47 | 4 | 356,800 |
| Rotated county farm garden | 731 | 46 | 4 | 353,600 |
| Formal garden path | 731 | 73 | 5 | 481,600 |
| Woodland crossing | 42 | 41 | 3 | 292,800 |
| Orchard harvest | 191 | 24 | 3 | 289,600 |

All ten runs round-tripped their serialized worlds and matched their paired arrival and later observations. The four routes that write terminal save files matched byte for byte after normalizing the generator field. The orchard walkthrough picked one apple, left 14 on the plot and retained the eight-apple waybill. Its terminal state passed the same in-engine save and reload check. The farm crop beds are presentation. The orchard supplies the harvest interaction in this pass.
