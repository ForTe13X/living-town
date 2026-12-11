# Soil, garden beds, and people at the game camera

## Ground

Exposed soil uses a 6.25 m loam material with darker moisture patches, fine sediment, clods, and embedded grit. The 3.7 m bark material puts coarse chips over finer fragmented fibres on maintained beds and paths. Both mix albedo, normal relief, and occlusion with roughness. The builder separates large-scale moisture from small relief and staggers periodic layers so the edges have the same variation as the tile interior. It regenerates six KTX2 files with ten mip levels each. [Material authoring](../../tools/art_pipeline/build_grounded_soils.py) · [Ground material projection](../../crates/bevy_client/src/assembly_view/surfaces.rs)

## Vegetation

Ordinary farm gardens divide the two signed 0.8 m beds into four crop runs. The parcel seed rotates cabbage, chard, beans, and tomatoes through the runs. Individual profiles vary in size, leaf shape, and, for tomatoes, fruit ripeness. Canes and cages fit inside the bed alongside the plants they support. The crop fit tests check the bed width on all four bearings and preserve the clear aisle and headlands. The planted stages are generated appearance. The existing orchard remains the playable harvest example. [Garden rules](../../crates/worldgen/src/regional/farmsteads.rs) · [Crop meshes](../../crates/bevy_client/src/assembly_view/farm_garden/planting.rs)

Woodland and managed oak and birch slots select spreading, upright, or forked forms. The branches and their attached foliage change together. Each form fits its existing placement slot and uses the same three detail levels and triangle counts as the preceding models. The archived mesh check compared positions, normals, UVs, colours, tangents and index streams across all 18 species, form and detail combinations. [Canopy geometry](../../crates/bevy_client/src/assembly_view/canopy/refined.rs)

## Characters

Residents gain age-shaped cheek and jaw profiles, eyes, brows and lips, six hairstyles, and fitted work and kitchen headwear. Clothing remains fitted to the existing skeleton. The new walk layer on the explorer uses rendered travel to advance the stride and solves both legs against the ground. At full stride on a straight path the support boot stays flat and stationary to within 0.1 mm in the rig test. Turns, origin shifts and stairs reset or suspend the walk layer. The existing grips and task poses still drive fixture interactions. [Resident faces](../../crates/bevy_client/src/assembly_view/inhabited/face.rs) · [Explorer walk layer](../../crates/bevy_client/src/explorer_walk.rs)

The local add-on work takes branch and crown separation from the measured botaniq tree and the material layering approach from Sanctus Dirt. A 25-frame Blender test also baked two animation layers on the Human Generator rig and compared sampled matrices on five thigh, spine and foot joints before and after baking. The game uses original character geometry and poses. [Private Blender study results](../blender-pcg-study.md#garden-and-character-intake)

## Native Radeon comparison

Both versions ran the same seven visits on the AMD Radeon 8060S with DirectX 12. Each pair below uses the same position, camera and crop. At the usual gameplay distance, crown shape and crop supports are easier to read than individual facial details.

| Scene | v101 | v102 |
| --- | --- | --- |
| Exposed field beside the service passage | ![Earlier orange soil](../media/grounded-field-v101.jpg) | ![Darker exposed loam with clods and sediment](../media/grounded-field-v102.jpg) |
| County farm, seed 42 | ![Earlier farm garden with flat leaves and thin stakes](../media/grounded-garden-v101.jpg) | ![Cabbage, chard, beans and tomatoes in four runs](../media/grounded-garden-v102.jpg) |
| Woodland crossing | ![Earlier oak and birch crowns](../media/grounded-woodland-v101.jpg) | ![Spreading, upright and forked crowns at the same tree positions](../media/grounded-woodland-v102.jpg) |
| Repair shop resident and clinical supply aide | ![Cropped native frames of the earlier resident heads](../media/grounded-residents-v101.jpg) | ![The same residents with new head silhouettes and graying](../media/grounded-residents-v102.jpg) |

![Farm garden on a different bearing in seed 731](../media/grounded-garden-731-v102.jpg)

The stride comparison shows five evenly spaced samples during the walk from the farm aisle to the back turn. The v101 sequence is above v102. [Native frame sequence](../media/grounded-walking-v102.jpg)

| Replay | Seed | Matching signed positions | Matching events | Identical decoded mono samples |
| --- | ---: | ---: | ---: | ---: |
| Exposed field | 76423 | 1 | 1 | — |
| Woodland crossing | 42 | 41 | 3 | 292,800 |
| Farm garden aisle | 42 | 7 | 2 | 139,200 |
| Rotated farm garden | 731 | 1 | 1 | — |
| Repair shop | 731 | 1 | 1 | — |
| Bonsai transfer | 42 | 3 | 34 | 369,600 |
| Upstairs bandage delivery | 42 | 1 | 22 | 353,600 |

All 14 visits round-tripped their saves. All seven terminal save pairs and eight pairs of interaction checkpoints matched byte for byte after normalizing the generator field. The four visits with audio matched all 1,155,200 decoded samples. The bonsai replay takes, carries and returns the planter through the ordinary inventory. The medical replay moves a bandage to the existing counter and verifies the resulting stock.
