# Fitted resident clothing in ordinary play

Generator v103 fits nine clothing cuts to stable resident profiles. Pullover and cardigan silhouettes suit homes. Vests, aprons and chore coats distinguish public and trades work. Kitchen jackets, lab coats, scrubs and patient gowns follow the resident's room assignment. Cuffs, hems, pockets and shoes are part of the fitted geometry. The projection rebuilds available garment surfaces as the resident's assignment changes and keeps the same animation joints and carried-item anchors. [Resident cuts](../../crates/bevy_client/src/assembly_view/inhabited/wardrobe/tailoring.rs) · [Skinned surfaces](../../crates/bevy_client/src/assembly_view/inhabited/skin.rs)

Original knit, twill, denim, scrub weave and leather use separate albedo, normal, roughness and occlusion maps. Vertex colours still express each outfit's dye. UVs repeat over 0.25–0.36 m in the rest mesh, with an explicit tangent frame for normal mapping. The material builder regenerated all 15 KTX2 files byte for byte. Its verification decoded all 150 mip levels. The local Human Generator source study used the separation of tint, pattern coordinates and baked material channels as a reference. [Material builder](../../tools/art_pipeline/build_character_fabrics.py) · [Blender intake](../blender-pcg-study.md#garden-and-character-intake)

## Radeon comparison

The seed-731 repair shop shows two work outfits on the same floor. On seed 42 the upstairs clinical handoff shows scrubs and shoes at an existing supply counter. The home visit exercises an actual two-handed carry and returns the bonsai to its prior support. The paired stills use crops from the ordinary game camera with v102 on the left.

| Repair-shop apron | Repair-shop vest | Clinical scrubs |
| --- | --- | --- |
| ![Resident at the repair counter, v102 and v103](../media/tailored-retail-1-v103.jpg) | ![Second repair-shop resident, v102 and v103](../media/tailored-retail-2-v103.jpg) | ![Supply aide at the upstairs clinical counter, v102 and v103](../media/tailored-clinical-1-v103.jpg) |

![Home visit after the bonsai is returned to its fixture](../media/tailored-bonsai-1-v103.jpg)

| Visit | Matching signed positions | Matching events | Identical decoded mono samples |
| --- | ---: | ---: | ---: |
| Repair shop | 1 | 1 | — |
| Upstairs bandage delivery | 1 | 22 | 353,600 |
| Home and bonsai transfer | 3 | 34 | 369,600 |

All six matched visits ran on AMD Radeon 8060S with DirectX 12 and passed the native save round trip. Three terminal save pairs and eight interaction checkpoint pairs matched byte for byte after normalizing the generator field. Reloading the archived v102 repair shop in the new build reproduced its route report and terminal save exactly. The repeated stop image differed in 21 of 1,296,000 pixels.
