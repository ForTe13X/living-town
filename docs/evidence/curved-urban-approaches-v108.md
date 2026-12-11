# Fitted curves on urban approaches

The v108 generator looks for enough straight approach between the existing highway mouth and the district loop. It reserves the first and last 12 m, then tests a 6 m lateral bend inside an 11 m cleared corridor. The middle must remain dry, level and clear of buildings, crops, parking, service surfaces and competing sites. Short or obstructed approaches keep their established layout. The accepted fit supplies the regional road tiles, connector route and visual geometry. [Curve fitter](../../crates/worldgen/src/regional/urban_link/curves.rs) · [District tile index](../../crates/worldgen/src/regional/urban_link.rs)

Bevy projects a 7 m asphalt carriageway, textured aggregate edges and worn center dashes onto the signed route. Dash ends follow the local perpendicular. Tiled geometry joins at the same signed half-metre coordinates on both sides of a chunk edge. Retired asphalt reads as inherited ground, and the camera can look along or across the approach with Q. [Surface and markings](../../crates/bevy_client/src/assembly_view/approach_curve.rs)

| Seed | Direction | Newly owned asphalt cells | Retired asphalt cells | Swept reserve cells |
| --- | --- | ---: | ---: | ---: |
| 42 | East | 228 | 204 | 715 |
| 13781 | South | 234 | 216 | 735 |

The two-seed CPU test verifies that the new route is cardinally contiguous and passes over true road tiles, with seven or eight paved cells at each station. It checks the original gates, the unchanged short seed-42 control, and chunk ownership where the new road reaches a neighboring chunk. The tests for the visual mesh check exact signed seams along both axes and perpendicular paint caps. [Regional regression](..\..\crates\worldgen\tests\transport\urban_approach_curves.rs)

Matched v107 and v108 starts use a strip of asphalt present in both versions. Sandbox walking and driving passed all 72 eastbound steps on seed 42 and all 74 southbound steps on seed 13781. Each terminal position restored after saving.

## Native road comparison

| Approach | v107 | v108 |
| --- | --- | --- |
| Seed 42, eastbound | ![Original eastbound straight approach](../media/curved-approach-42-v107.jpg) | ![Fitted eastbound bend and gravel edge](../media/curved-approach-42-v108.jpg) |
| Seed 13781, southbound | ![Original southbound straight approach](../media/curved-approach-13781-v107.jpg) | ![Fitted southbound bend and aligned center markings](../media/curved-approach-13781-v108.jpg) |

The RTX 4090 rendered all four native walks on DirectX 12. Both pairs matched the expected positions and five arrival records. Each pair's terminal save matched after normalizing the generator field. Decoded audio matched byte for byte across 483,200 samples on seed 42 and 488,000 on seed 13781. The higher camera shows the first fitter's three-span profile and its angular joins.

The four copied-save runs took 71–78 seconds each. They kept the same Windows boot, and the system and dedicated WHEA logs recorded no new hardware or display alerts. The temperature readings before and after capture ranged from 35.82 to 36.76 °C.
