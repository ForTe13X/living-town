# Rounded urban approaches

The road axis now uses a smooth profile that meets the straight gates at the same tangent. Fixed-point samples at quarter-metre intervals fit the asphalt and clear corridor. Those same samples supply the drivable tile route. Bevy projects the shoulder and lane paint from the analytic profile and aligns the meshes at signed chunk edges. The footprint takes the same dry, unobstructed approach between the published mouths while preserving frontage and crossing space. [Road and sweep](../../crates/worldgen/src/regional/urban_link/curves/rounded.rs) · [Shoulders and paint](../../crates/bevy_client/src/assembly_view/approach_curve.rs)

| Witness | Rounded middle length | Offset | Asphalt cells newly paved since v111 | Signed drive steps |
| --- | ---: | ---: | ---: | ---: |
| Seed 42, eastbound | 55.591 m | 6 m | 36 | 91 |
| Seed 13781, southbound | 57.536 m | 6 m | 40 | 93 |

The tests check both road axes, seven to eight drivable cells per cross-section, the preserved straight 12 m at each end, and the short cinema control. Sandbox CPU runs drove and walked the full signed connector on both versions. [Rounded-road regression](..\..\crates\worldgen\tests\transport\rounded_urban_approaches.rs)

`--approach-tour X Y TAP in|out` uses one of the same two generated approaches by district key. It exercises the normal vehicle movement check and records the successful road tiles and terminal save. With `--resume --save CHECKPOINT` it uses the generator and direction-specific start in that save. The save path receives the terminal state. [Native drive entry point](../../crates/bevy_client/src/road_tour.rs)

## Native drive comparison

| Route | v111 three spans | v112 rounded profile |
| --- | --- | --- |
| Seed 42 | ![Survey vehicle at the angular join](../media/rounded-approach-42-v111.jpg) | ![Survey vehicle on the rounded eastbound lane](../media/rounded-approach-42-v112.jpg) |
| Seed 13781 | ![Survey vehicle on the original offset](../media/rounded-approach-13781-v111.jpg) | ![Survey vehicle on the rounded southbound lane](../media/rounded-approach-13781-v112.jpg) |

The six RTX 4090 DirectX 12 drives exercised the original inbound centerlines and both directions of the new centerlines. The outbound report is the exact reverse of the inbound report on each rounded road. Inbound terminal saves match the corresponding archive after normalizing the generator field. All six terminal saves reopened byte for byte, and all 1,011 sampled frames met the chunk-coverage check. The drive survey uses its lightweight regional materials and records video only.

## Textured road in ordinary play

The same two asphalt strips used for the v108 walk comparisons stay available in v112. Seed 42 matched all 73 signed positions and 483,200 decoded audio samples. Seed 13781 matched all 75 positions and 488,000 samples. Both pairs matched the five stops and normalized terminal saves. The in-game views use the ordinary asphalt, aggregate and meadow materials. [Seed 42 textured bend](../media/rounded-approach-42-texture-v112.jpg) · [Seed 13781 textured bend](../media/rounded-approach-13781-texture-v112.jpg)
