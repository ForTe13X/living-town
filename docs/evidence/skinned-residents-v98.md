# Skinned residents in regional play

Generator v98 gives regional residents seeded body profiles, faces and hairstyles. Room use supplies the base outfit, from domestic shirts and shop aprons to utility gear, scrubs and patient clothing. Each figure combines two skinned meshes for woven cloth and matte surfaces. The meshes share ten existing pose joints. Weights blend around bent elbows and knees while palms and soles bind to the joint that controls each contact. When the room requires a new outfit, the game replaces both meshes in place and retains their joints and held-item anchors. The v97 save still selects the v97 figure. [Wardrobe geometry](../../crates/bevy_client/src/assembly_view/inhabited/wardrobe.rs) · [Skinning and contact regression](../../crates/bevy_client/src/assembly_view/inhabited/skin.rs) · [Resident projection](../../crates/bevy_client/src/assembly_view/inhabited/figure.rs)

## Native Radeon comparison

All six visits used the AMD Radeon 8060S with DirectX 12. Each pair enlarges the same region of a native game frame. The player is the explorer with the orange jacket and backpack where visible. The visual changes are clearest at the hairline and shoulders in these views.

| v97 | v98 |
| --- | --- |
| ![Resident walking past the sofa while the explorer returns the bonsai](../media/resident-home-v97.jpg) | ![Skinned resident walking past the same sofa and bonsai](../media/resident-home-v98.jpg) |
| ![Nurse in the previous cap and uniform at the clinical counter](../media/resident-clinic-v97.jpg) | ![Nurse with a distinct hairstyle and fitted scrubs at the same counter](../media/resident-clinic-v98.jpg) |
| ![Two residents in a mixed-use repair shop wearing the previous block-shaped caps](../media/resident-shop-v97.jpg) | ![Two skinned residents with different hair and clothing silhouettes in the same repair shop](../media/resident-shop-v98.jpg) |

| Replay | Seed | Matching signed positions | Matching events | Byte-identical decoded samples |
| --- | ---: | ---: | ---: | ---: |
| Home and bonsai transfer | 42 | 3 | 34 | 369,600 |
| Upstairs bandage delivery | 42 | 1 | 22 | 353,600 |
| Mixed-use repair shop | 731 | 1 | 1 | No audio track |

All six runs round-tripped their saves. The three terminal pairs and eight checkpoint pairs matched byte for byte after normalizing the generator field. The nurse took a bandage from reserve, brought the counter from one unit to two and recorded one delivery in both runs. Existing poses still drive the visible actions. The next animation pass can use these fixture contacts to evaluate baked motion from Blender. [Local Human Generator and Animation Layers study](../blender-pcg-study.md#garden-and-character-intake)
