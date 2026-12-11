# Fitted domestic bathroom programs in v124

Each fitted bathroom starts at its signed threshold. The program traces the interior walks to the basin, toilet, and shower or tub from that point. The plumbing fixtures and their working sides assign the dry and wet floor areas. Shared routes remain open. A tub can expose two working positions and a shower retains its signed screen. The blueprint draws the existing walls, screens, and openings from the floor plan. [Bathroom fitting](../../crates/worldgen/src/furnishing/domestic/bath_program.rs) · [Measured plan exporter](../../crates/worldgen/examples/domestic_bath_plan.rs)

![Domestic bathroom atlas comparing three uses, each in two generated sizes and finish tiers](../media/domestic-bath-plans-v124.png)

| Layout | Generated examples |
| --- | --- |
| Washroom | 4 m² Premium in a detached house on seed 20261117. 12 m² Refined at grade on seed 42. |
| Shower room | 9 m² Premium in a detached house and 10 m² Serviceable in a High Street apartment, both on seed 20261117. |
| Tub bathroom | 24 m² Refined on the first upper level of the seed 42 house. 32 m² Serviceable on the first upper level of a seed 731 house. |

The finish draw is independent of the layout. The projection uses grouted dry tile, smaller wet-area tiles, and sage or sand porcelain where the fitting calls for it. Accessories assemble from four original models. The small vanity soap dish sits on the measured rim opposite the live stock tray. The wall dish, towel rail, and toiletry ledge use solid backing beyond the door and fixture envelopes. A room can take a different combination when it has fewer suitable mounts. [Floor projection](../../crates/bevy_client/src/assembly_view/room_floors.rs) · [Accessory projection](../../crates/bevy_client/src/assembly_view/dressing/domestic/bath.rs) · [Accessory recipe](../../tools/art_pipeline/build_bath124_decor.py)

## Matched in-game visits

Three routes use ordinary movement, bathroom doors, and stairs. They visit four of the six rooms in the atlas. The camera settings and crop bounds match within each pair.

| Generated room | v123 | v124 |
| --- | --- | --- |
| Refined grade washroom, seed 42 | ![Original washroom floors and fittings](../media/domestic-wash-v123.jpg) | ![New washroom finish, basin and mounted soap dish](../media/domestic-wash-v124.jpg) |
| Refined upper tub bathroom, seed 42 | ![Original floor around the tub](../media/domestic-tub-v123.jpg) | ![Large dry tiles, glazed wet area and a towel fitting at the vanity](../media/domestic-tub-v124.jpg) |
| Serviceable High Street apartment shower, seed 20261117 | ![Original upper shower in the High Street apartment](../media/domestic-shower-v123.jpg) | ![Shower, wet area and wall-mounted towels in the same apartment](../media/domestic-shower-v124.jpg) |
| Premium compact detached shower, seed 20261117 | ![Original compact shower in the detached house](../media/domestic-premium-v123.jpg) | ![Compact shower with sand porcelain and a wall-mounted toiletry group](../media/domestic-premium-v124.jpg) |

The three final pairs matched all 27 signed stops, movement and door events, and decoded audio. All three terminal saves matched byte for byte after replacing the generator version. Eight serial native runs, including the first camera checks, used the docked RTX 4090 on DX12 and peaked at 38.39 °C. The guard recorded no new hardware or display alerts. All four original accessory GLBs rebuilt byte for byte. Seven focused tests checked archive compatibility, rotations, clear working sides, finish variation, and the threshold requirement. Strict workspace Clippy passed. [Focused tests](../../crates/worldgen/src/furnishing/domestic/tests.rs)
