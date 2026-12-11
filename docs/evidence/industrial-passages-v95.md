# Pedestrian passages in industrial blocks

The industrial district fits its mill, tenant buildings, public footway, and rear service lane first. Generator v95 projects each tenant's actual grade footprint into the signed mill frame and checks the gap between adjacent same-facing parcels. A candidate needs a continuous strip two to four metres wide, an existing footway across its entire public end, and an existing service shoulder across its rear end. Every new cell must be unclaimed and dry, with at most one metre of elevation change between neighboring cells along or across the strip. A blocked cell or a partial landing rejects the whole passage. [Signed placement](../../crates/worldgen/src/regional/works_district/passage.rs)

The placement pass runs after the surrounding district geometry and the loading bays. It can fit one passage per side of an arterial block. Among usable gaps it favors a site beside a fitted receiving bay, then prefers width and a shorter walk. The dedicated surface projects through the ordinary chunk and movement queries. Bevy draws textured concrete with exposed aggregate along the edges, transverse slab joints, occasional repairs, and flush threshold markings aligned to the signed frame. [Material projection](../../crates/bevy_client/src/assembly_view/work_block/passage.rs)

## Ordinary seed survey

| Seed | Public landing | Inward | New paving |
| --- | --- | --- | --- |
| 170219 | (18987, 263947) | (0, −1) | 3 × 31 m |
| 170219 | (18981, 263981) | (0, 1) | 2 × 27 m |
| 57241 | (100889, 291556) | (0, 1) | 2 × 34 m |
| 76423 | (−100840, 34623) | (−1, 0) | 2 × 31 m |

All four passages cross chunk boundaries. The test checks 277 new cells against v94 and verifies the two landings, unique streaming ownership, walkability, and protection of the receiving bays, loading pads, and saved tenant routes. The depot estates retain their single-employer program. A separate mirrored case checks rejection of an occupied cell, a steep edge, and an incomplete service landing. [District regression](..\..\crates\worldgen\tests\regional\works_district.rs)

## Radeon playthroughs

The Radeon 8060S rendered both versions on DirectX 12 at fixed 15 fps. The seed-170219 walk took 28 steps and the west-facing seed-76423 walk took 32. Every position stayed on the signed strip between its two landings. Seed 170219's matched v94 and v95 recordings have the same positions, route events, and terminal saves after normalizing the generator field. The footfalls changed from earth to pavement across the new concrete. Every native replay passed its save round trip.

| v94 service edge | v95 passage at the same service edge |
| --- | --- |
| ![The visitor reaching the service lane across grass](../media/works-passage-v94.jpg) | ![The visitor using the fitted concrete passage beside the warehouse](../media/works-passage-v95.jpg) |

The standard camera can lose sight of the visitor behind a roof. While on the passage, press **Q** to cycle between views from either end, a steeper view, and the standard angle. The two Radeon replays checked all three passage views and reproduced the same signed trails. [Camera selection](../../crates/bevy_client/src/bin/sandbox.rs)

![The visitor visible between both buildings in the steeper passage view on seed 76423](../media/works-passage-aligned-v95.jpg)

The separate matched warehouse replay retained all eight positions and twelve events, including the delivery of two boards to the rack. All 492,800 decoded audio samples matched byte for byte. Its terminal saves matched after normalizing the generator field.
