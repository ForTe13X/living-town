# Fitted doors and wall heads, v191

## Door construction and lower masonry arch

Fitted entrance leaves use full-depth stiles and rails with panels recessed into the leaf. Arts and Crafts public doors place two tall lights above a raised lock rail and two lower panels. Solid house doors use four panels. Flat glazed doors use a single light and a solid lower panel. The inset hinge pin keeps the open leaf clear of the casing. The cutaway uses the same pivot as the full assembly.

The masonry opening has a 152 mm segmental rise and a 127 mm sandstone band. The seven radial stones sit 48 mm ahead of the facade and bear on dressed side courses. A shallower reveal brings the fanlight forward while keeping it behind the curved sash. Chicago masonry precedents and the Brick Industry Association details informed the arch and upper glazing proportions. [South Park Manor inventory](https://nara-media.s3.amazonaws.com/electronic-records/rg-079/NPS_IL/04000076.pdf#page=9) | [Brick masonry arch details](https://www.gobrick.com/media/file/31-brick-masonry-arches.pdf#page=7)

Fitted house entries have a standing-seam hood with a drip edge and wall brackets. Eligible Arts and Crafts workshop entrances use a shortened folded hood above the opening. The carton works plaque now includes the W in its enamel lettering.

The post office on seed 13781, tract house on seed 42 and print shop on seed 731 each replayed the archived v191 start save and camera route. Each visit opens the door and crosses its threshold. The timed routes, final saves and decoded PCM audio match the previous build byte for byte. The native clips contain 111, 111 and 117 frames respectively at 1440 by 900 and 15 fps. The focused geometry tests, formatting and strict workspace Clippy passed.

The seed 81 v194 carton workshop was recorded at two exterior zoom levels. Its first still uses the archived player position and camera. Both views show the smaller hood and the complete plaque above it. The final four captures used DX12 on the RTX 4090 and recorded no new hardware or display events. [Before and after](../../local/verification/door-joinery/door-joinery-before-after.png) | [Post office replay](../../local/verification/door-joinery/native/post-13781/v191/smoke/visit.mp4) | [House replay](../../local/verification/door-joinery/native/fitted-house-42/v191/repeat/visit.mp4) | [Print shop replay](../../local/verification/door-joinery/native/shop-731/v191/repeat/visit.mp4) | [Workshop exterior](../../local/verification/door-joinery/native/extended-81/v194/repeat/visit.mp4) | [Replay parity](../../local/verification/door-joinery/door-match.json) | [Archive hashes](../../local/verification/door-joinery/native/archive-manifest.json)

## Door and arch readability pass

The fitted Arts and Crafts masonry opening uses pale stone and painted timber. A 214 mm segmental rise carries seven stones with radial joints. The dressed side courses seat the ends of the arch. Each stone returns into the mortar joint, and the sash sits behind the stone soffit and the thin curved liner. The glazed transom stays fixed when the leaf swings. The stone pattern fits the existing one-metre facade bay. [Masonry terminology and profiles](https://www.gobrick.com/media/file/31-brick-masonry-arches.pdf#page=7) · [Door and arch geometry](../../crates/bevy_client/src/assembly_view/commercial_entry.rs)

Fitted solid entrance leaves have four bevelled panels and separate lever hardware. Fitted flat glazed entries use a darker casing and a visible pull plate. A fitted house on a tract parcel carries a shallow, sloped porch hood above the head, with brackets fastened to either side of the signed opening. The renderer uses the same saved hinge, threshold, and door state. [Parcel hood](../../crates/bevy_client/src/assembly_view/tract.rs)

The matched native replays covered an arched post office on seed 13781, a solid house door on seed 42, and a glazed print-shop entry on seed 731. Each used the previous start save and camera route, opened the existing door once, and ended with a byte-identical save and decoded audio track. The recordings contain 111, 111, and 117 frames at 1440 by 900 and 15 fps. All three ran on the RTX 4090 through DX12 on one boot. [Before and after from the native frames](../../local/verification/corrugated-v194/doors-before-after.png) · [Save and audio digests](../../local/verification/corrugated-v194/door-match.json)

## Earlier joinery and masonry pass

The Arts and Crafts opening uses a 205 mm segmental rise with nine wedge-shaped stones. Their joints follow the radius and end on dressed jambs. The glass sits behind the curved timber reveal, and the leaf has two lower panels, a glazed upper section, and a bronze-toned kick plate. The shared joinery also gives fitted flat-front and paneled house doors bevelled panel edges. The existing door cells, threshold and hinge govern the open and shut poses. [Brick Industry Association arch details](https://www.gobrick.com/media/file/31-brick-masonry-arches.pdf) · [Door and arch geometry](../../crates/bevy_client/src/assembly_view/commercial_entry.rs)

The matched Prairie Post visit in seed 13781 starts from the same v191 save and camera as the initial fitting pass. The player opens the door at tile (43361, -228912), steps to the threshold, and returns to the original viewpoint. The print room in seed 731 and the single-storey house in seed 42 check the flat glazed and solid panel variants. The three clips have 111, 117 and 111 native frames with game audio at 1440 × 900 and 15 fps. Each recorded exactly one opening and an exact final save round trip. The RTX 4090 DX12 captures completed on the same boot without new display or hardware events. [Initial view](../../local/verification/door-heads/candidate/post-13781/v191/warm/frames/stop-closed-public-door.png) · [Revised gameplay](../../local/verification/precast-v193/native/post-13781/v191/warm/visit.mp4)

The three focused door tests and strict workspace Clippy passed. The tests cover the masonry arc and joint geometry, jamb and landing fit, and independent clearance checks in all four facings.

## Initial fitting pass

The door cell, its two wall neighbors, the exterior face and the interior landing determine whether the assembly fits. The opening owns its threshold, jambs, leaf, and the matching wall finish above. The leaf reaches a little over two metres at every admitted storey height. Open and shut poses rotate about the same sill and jamb. Cutaway views use the installed threshold and the lower section of the same leaf. [Opening fit and assembly](../../crates/bevy_client/src/assembly_view/commercial_entry.rs) · [Exterior and cutaway projection](..\..\crates\bevy_client\src\assembly_view\mod.rs)

Eligible Arts and Crafts masonry entrances use a 154 mm segmental rise above the spring line. The transom glass, trim return, masonry band and façade infill share its profile. The shop display system retains its horizontal transom and adds a shallow casing head in the same wall plane. The postal staff door has a painted service leaf, kick plate, sign and wall-mounted drip hood. Single-storey exterior doors that use the generic grade projection gain shaped panels, a fitted lintel and wall above. Single-storey houses can combine the fitted door with a shelter assigned by the parcel.

The work is in the presentation layer. v191 uses the new projection at eligible openings, including on existing v191 saves. Older generator versions select their previous projection.

## Native verification

Three client tests check jamb and landing admission, the arch profile, and the open leaf in all four directions. Formatting, the native build and strict Clippy passed.

In seed 13781, the player approached the closed arched public door, opened it through normal interaction, entered the cutaway lobby, and carried parcel 1 out through the staff door to its cart. All seven postal action saves and the final save round-tripped exactly. The 22-stop recording contains 591 frames and game audio at 1440 × 900 and 15 fps. Renderer logs identify the RTX 4090 through DX12. The capture finished on the same boot without a new hardware or display event.

The seed 731 print shop used the flat head. The player opened the shop door and stepped into reception. The 117-frame visit includes the closed approach, opening and entry, and its final save round-tripped exactly.

The District branch in seed 42 shows the service door and drip hood from the working side of the wall. A nearby single-storey house shows the solid paneled leaf under its parcel shelter, then the player opens it and crosses the cutaway sill. The visits contain 76 and 111 frames respectively. Both final saves round-tripped exactly.
