# Fitted planting for hospital parking courts

The hospital fits the four stalls, driveway and public walk before it places the raised beds. Generator v94 fits planting inside those signed beds. It subtracts the 106 mm curb from the soil envelope and reserves the sign and bollard squares. It puts taller shrubs farther from the pavement, fits a group of flowers along the public edge where space permits, and fills the remaining soil with lower leaves. One seeded palette ties the flower group together. Each plant has its own heading and a measured root, radius and height. [World fit](../../crates/worldgen/src/regional/medical_district/public_parking/islands.rs)

The Bevy projection reads the fitted roots from each island cell. It uses folded leaf surfaces, stems, raised petals and darker textured mulch to distinguish a tended bed from the field behind it. Near, Mid and Far geometry share the same envelopes. Saves through v93 select their original island dressing. [Foliage geometry](../../crates/bevy_client/src/assembly_view/parking/island_foliage.rs)

## Fit verification

Seeds 42, 97 and 13781 produced 12 shrubs, 15 flowering groups and 15 ground-cover groups. The test compares the v93 and v94 stalls, driveway, public walk, hospital approaches and island footprints. It checks each new root against the curb, the hardware and the actual terrain blocker. At least one root crosses from the island's origin chunk into the next chunk. [Regional regression](..\..\crates\worldgen\tests\regional\medical_district.rs)

## Native Radeon comparison

The same Bevy build captured both versions at fixed 15 fps on the Radeon 8060S using DirectX 12. The close views cover seed 42 and the rotated court on seed 13781. Both versions of the full seed-42 road-to-door walk recorded the same 79 signed positions, 10 events and 427 frames. All 683,200 decoded audio samples matched byte for byte. Every replay passed the native save round trip. Each paired terminal save matched byte for byte after normalizing its generator field.

| Seed 42, v93 | Seed 42, v94 |
| --- | --- |
| ![Original repeated shrubs and soil in the raised hospital beds](../media/medical-court-v93.jpg) | ![Fitted taller planting, ground cover and flowers in the same beds](../media/medical-court-v94.jpg) |

The two native seed-42 close frames differ in 38,113 pixels within the raised beds and their immediate edges. Repeating the v93 close capture from the previous executable produced three differing pixels near the parked car.
