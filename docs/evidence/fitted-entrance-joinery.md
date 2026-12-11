# Door joinery and masonry bearings in the game camera

The apartment entrance, public entrance, detached-house leaf and workshop personnel door take their placement from the existing signed opening. The 780 mm clear width, sill, hinge and open state govern the whole assembly. The generation and save formats are independent of the finishes.

The Arts and Crafts masonry head has a 148 mm circular rise. Seven brick units step around the curve, with recessed radial mortar joints. The two stone bearings meet the sloping end faces of the brick ring. A continuous soffit leads to the fanlight, which sits 111 mm behind the wall face. One glazing bar divides the fanlight. The warm apartment joinery and muted painted public joinery keep their respective identities. [Brick Industry Association masonry arch details](https://www.gobrick.com/media/file/31-brick-masonry-arches.pdf#page=7)

Glazed leaves have a broad base panel, thicker framing and recessed glass beads. Solid domestic leaves use one or two shaped panels according to the building's design school. The existing timber maps now follow the grain of each stile, rail and panel through both hinge poses. The surface extraction carries that projection with the visible geometry. [Entrance assembly](../../crates/bevy_client/src/assembly_view/commercial_entry.rs) · [Solid leaf proportions](../../crates/bevy_client/src/assembly_view/commercial_entry/solid_leaf.rs) · [Texture projection](../../crates/bevy_client/src/assembly_view/surfaces.rs)

The v199 street workshop at `(44651, −221194)` has two storeys and a signed person-sized entrance. Its previous door used the full storey height and showed above the canopy. A fitted steel leaf and frame occupy the signed grade doorway below a separate folded hood. The wall material fills the band between the door frame and the next storey. The fit requires side walls and a supported inner landing. It applies to ordinary workshops whose resolved entrance provides that support. [Street canopy and grade assembly](..\..\crates\bevy_client\src\assembly_view\mod.rs) · [Folded hood](../../crates/bevy_client/src/assembly_view/design.rs)

## Verification

Mesh tests inspect the masonry and fanlight above the opening, sight through the open passage, and both leaf poses in all four directions. The timber test rotates a joinery face, extracts it into the textured surface batch, and checks that its UVs stay with the leaf. Workspace formatting and strict all-target Clippy passed. The complete Bevy client unit binary passed 260 tests, with one ignored. [Client test log](../../local/verification/entry-door-arch/bevy-client-tests.log)

| Ordinary entrance | Seed | Generator | Matched frames at 15 fps |
| --- | ---: | ---: | ---: |
| Arts and Crafts apartment in warm brick | 42 | 198 | 241 |
| Arts and Crafts apartment in cool brick | 731 | 198 | 291 |
| Solid house entrance | 42 | 198 | 312 |
| Prairie post office | 13781 | 191 | 111 |
| Bauhaus apartment beside retail | 42 | 198 | 254 |

The Bevy routes walk through the signed thresholds. All five pairs match input and terminal save bytes, signed events, frame counts, and decoded 24 kHz game audio. The street view into the open apartment door still has a dark recess. The same walk shows the lobby once the player crosses the sill. [Before and after from matching camera stops](../../local/verification/entry-door-arch/doors-before-and-after.png) · [Replay receipts](../../local/verification/entry-door-arch/matched-replays.json)

A separate 219-frame workshop visit opens the personnel door at the signed threshold, enters the working floor, and returns to the same pavement. Its first view matches the camera of the previous v199 workshop recording. All candidate visits ran on the docked RTX 4090 through DirectX 12 in the same host boot with no new hardware or display alerts. The combined 95.2-second recording carries all 1,428 gameplay frames and the game audio. [Workshop comparison](../../local/verification/entry-door-arch/workshop-before-and-after.png) · [Native gameplay with lossless audio](../../local/verification/entry-door-arch/entry-gameplay.mp4)
