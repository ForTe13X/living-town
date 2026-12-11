# Fitted apartment entrances and tower façades

## Door assemblies

The legacy apartment renderer stretched its leaf to the 2.62 m storey height. It extended to 2.45 m and showed above the independently mounted canopy. Eligible regional apartment entrances now use a 2.04 m leaf, a fixed 0.78 m opening, and a separate glazed head with masonry up to the floor seam. Both jambs must be walls, and the door must face a real interior landing. The existing signed threshold and its crossing determine placement. A mixed-use block qualifies when it has a separate residential entry beside the retail bays. Attached bays and high-street compounds use their specialized entrances.

The Arts and Crafts head fits a segmental arc to the jambs. Its 178 mm rise leaves room for a divided fanlight. Nine shallow clay voussoirs use the host wall colour, with bevels and narrow recessed joints. The surrounding courses continue to the springing on each side. The soffit continues back to the slim casing and recessed glazing. Eligible public entrances use the same assembly. Art Deco apartments use a stepped lintel and Bauhaus apartments use a straight lintel with a drip edge. The glazed entrance leaf follows its actual hinge and carries a round pull. Existing fitted solid house doors use a muted timber stain and a lever on each face. [Brick Industry Association arch terminology and details](https://www.gobrick.com/media/file/31-brick-masonry-arches.pdf)

## Operable-looking openings and materials

Regional apartments with seven or more resolved storeys schedule windows from the actual exterior wall, adjacent room and signed stair landings. Real floor-edge window marks take precedence. A continuous eligible band admits two openings per three cells, with stable alignment on successive floors that share the same band. Corners, grade door cells, and service-core walls that cannot support a window stay closed. Storefront glazing retains its fitted bays.

A lobby or living room supports a broader sash. Corridors use narrower glazing, landings admit light near stairs, bedrooms gain restrained fabric backing, and baths and service rooms use higher privacy panes. The wall opening has physical sides and head. The sash sits 95 mm behind the wall face. The deeper backing keeps the shell able to occlude actors when the storey is inactive. The same opening dimensions apply at each mesh detail level. The podium, parapet and window sills use a locally authored seamless limestone albedo, OpenGL normal and packed ambient occlusion, roughness and metallic set. The repeat is 1.25 m and each original 512² map carries a full mip chain. Roof surfaces use the existing felt material on the resolved main and setback caps.

When an upper storey becomes the active cutaway, it rebuilds the lower apartment shell with the same room-backed openings and grade entrance. It reads the actual grade door state for the leaf. A recessed lining closes the inactive room behind an open threshold. The active scene key also includes the grade leaf state so a save restored on the same storey can refresh the supports.

The plan-driven assignment uses the run, corner and podium distinction studied in the local modular building tools. The limestone separates pigment and fine relief and uses the same height recipe for its normal and roughness variation. Period Chicago brick and limestone apartments provide architectural context for the palette. [Local procedural-building study](../blender-pcg-study.md) · [National Park Service survey of Chicago residential hotels](https://npgallery.nps.gov/GetAsset/d77d5810-f34c-4aa7-afce-fd6bb94a9ed3#page=18)

## Plan checks

| Generated tower | Grade door | Storeys | Fitted bays |
| --- | --- | ---: | ---: |
| Seed 42 Arts and Crafts Metro | `(62972, −212471)` | 10 | 212 |
| Seed 42 Art Deco Metro | `(63069, −212471)` | 9 | 156 |
| Seed 42 Bauhaus Metro | `(62795, −212471)` | 13 | 446 |
| Seed 731 Bauhaus Metro | `(53599, −206579)` | 9 | 150 |

The 964 fitted openings in these plans serve lobbies, corridors, landings, bedrooms and service rooms. The four plans keep ten grade door cells clear and repeat 40,484 face decisions exactly on a second fit. Twenty pairs of identical floor topologies and 31 pairs of equivalent south-facing bands retain alignment. The generated cases above have no exposed living-room bay. A synthetic plan exercises the signed living-room opening.

Mesh checks cover all four entry orientations, visible fanlight, springing, wall above the opening, and a leaf that clears the passage around its hinge. The tower checks sample all seven bay purposes and all four orientations, with the recessed backing still present. Twenty-four focused tests passed, along with workspace formatting and strict all-target Clippy.

## Native replays

Matched 1440 × 900 captures use the Bevy game camera and the docked RTX 4090 through DirectX 12. The Prairie Post and Arts and Crafts Metro visits show each door closed and open from the pavement. The Metro sequence also crosses the original sill and enters the lobby. Native crop coordinates and camera settings are identical within each before-and-after pair.

| Visit | Generator | Stops | Frames at 15 fps |
| --- | ---: | ---: | ---: |
| Prairie Post, seed 13781 | 191 | 3 | 111 |
| Arts and Crafts Metro, seed 42 | 198 | 7 | 241 |
| Art Deco Metro, seed 42 | 198 | 9 | 328 |
| Bauhaus Metro, seed 42 | 198 | 7 | 254 |

The Art Deco visit follows the signed common stair to level 1 and shows the fitted open ground-floor doorway and recessed windows below. The Bauhaus visit approaches a separate residential door alongside the fitted retail frontage. Each visit replayed one actual door opening. The input saves, route traces, terminal saves and decoded 24 kHz PCM matched their controls byte for byte. Each native run completed in the same boot with no new hardware or display events.

The local evidence directory is `local/verification/tower-facades`. It contains the native footage, entrance and window comparisons, the frame and audio checks in `native-match.json`, the crop measurements in `entrance-contact-sheet.json`, and the generated-plan census in `bay-census.json`. The captures and local saved games are ignored by Git.
