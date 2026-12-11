# Door joinery and masonry heads

The previous post office entrance read as a pale line across the brick. At the play camera, the shallow stone band, its mortar and its jambs had similar values. The print shop leaf blended into its display windows, and the house panel bevels flattened into the shadow below its hood.

The revised masonry opening uses a 198 mm segmental rise and seven radial brick units. Recessed mortar defines the joints. The brick ring bears on short limestone spring blocks, with brick facing carried up the jambs. A curved timber sash and three fanlight bars sit back from the soffit. The fixed fanlight stays in the same place as the leaf swings. The one-metre facade bay and the 780 mm signed door opening still govern the fit. [Brick arch details and terminology](https://www.gobrick.com/media/file/31-brick-masonry-arches.pdf#page=8)

House doors have a thicker lock rail, recessed wood grain, a shaped panel bead, and brass-toned lock hardware. The public leaf separates lights, the lower panels and the handle. On supported multistorey houses the grade entrance takes the same two-metre leaf, with the facade material filling the band up to the first storey seam. This applies to existing v197 houses with two wall jambs and a signed interior landing.

This pass lives in the Bevy presentation layer. The signed door cell, pivot, floor contact, traversal, and persisted open state are the same ones the simulation uses. The public and private floor geometry use their existing plans. [Door assembly](../../crates/bevy_client/src/assembly_view/commercial_entry.rs) · [Material recipe](../../tools/art_pipeline/build_door_timber.py)

## Native gameplay verification

The post office on seed 13781, single-storey house on seed 42, print shop on seed 731, and two-storey house on seed 20261117 each replayed the same start save and camera route on both builds. The player opened the leaf and crossed the signed threshold at each site. For the two-storey house the replay returned to the same exterior camera with the leaf open. The post office lobby is dark from the outdoor camera, and the threshold view shows the clear passage and inset jamb.

The observed routes, final saves and decoded PCM audio match byte for byte. The four updated recordings contain 111, 111, 117 and 143 frames at 1440 × 900 and 15 fps. The recordings ran on the RTX 4090 via DX12 with no new display or hardware events. The mesh checks exercised both leaf poses, the fixed upper wall and fanlight, and the spring supports in every orientation at three levels of detail. All four focused tests and strict workspace Clippy passed.

[Before and after](../../local/verification/door-craft/entrances-before-after.png) · [32-second gameplay reel](../../local/verification/door-craft/entrances-gameplay.mp4) · [Matched replay checks](../../local/verification/door-craft/matched-entrances.json)
