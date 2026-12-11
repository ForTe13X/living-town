# Fitted porcelain bathroom floors

The v118 finish follows the existing signed bathroom floor in mixed-use and dining hotels. Mixed-use rooms get sage accents and dining hotels get warm sand. The one-metre floor mesh retains its four 25 cm tiles across, with the same support plane and skirting. A room uses its registered hotel program to select the surface. [Bathroom projection](../../crates/bevy_client/src/assembly_view/dressing/lodging.rs) · [Room programs](../interior-programs-plan.md)

The original material graph bakes the color, glaze, grout relief and contact shading on the CPU. The new GLB files embed the color and tangent-space normal as lossless PNG. The packed linear image carries ambient occlusion, roughness and metallic. The writer also continues to accept the original JPEG inputs. [Porcelain recipe](../../tools/art_pipeline/build_guest_porcelain.py) · [GLB writer](../../tools/art_pipeline/build_court_props.py) · [MaterialCraft prototype](storytold-pipeline.md)

Two independent MaterialCraft CPU exports matched all six 512 × 512 PNGs per palette. A fresh recipe run also reproduced both GLBs byte for byte. Each is a two-triangle mesh with the archived floor vertices, normals and UVs, plus tangents for the new normal map. The three legacy guest floor models also rebuilt to their checked-in bytes. Existing Bevy feature resolution already enables PNG decoding.

| Native case | Palette | Floor | Signed approach and door crossing |
| --- | --- | ---: | --- |
| Seed 42 mixed-use | Sage | 2 | `(63697, -214169)` to `(63696, -214169)` |
| Seed 42 dining | Sand | 1 | `(-3613, -261050)` to `(-3613, -261049)` |
| Seed 731 dining | Sand | 1 | `(-55473, 136113)` to `(-55472, 136113)` |

The two seed 42 walks begin from the previous check-in evidence saves. Each enters a neighboring openly reachable suite with an unlocked bathroom. The seed 731 walk begins on the public stair landing of a separate generated dining hotel and opens both doors. All visits use the ordinary camera, including a fixed close stop in the bathroom and a wider view at the threshold. [Starting save evidence](hotel-check-in-v117.md)

## Native comparison

Both images in each row are crops from the same rectangle of the ordinary 1440 × 900 camera view. The mixed-use bathroom wall leaves a smaller part of the new floor visible. The two dining layouts make the grout and warm finish easier to read around the plumbing fixtures.

| Bathroom | v117 ceramic | v118 porcelain |
| --- | --- | --- |
| Seed 42 mixed-use | ![Bath doorway and original flat tile](../media/porcelain-mixed-42-v117.jpg) | ![Sage porcelain and grout visible through the same doorway](../media/porcelain-mixed-42-v118.jpg) |
| Seed 42 dining | ![Original ceramic below the sink and toilet](../media/porcelain-dining-42-v117.jpg) | ![Warm sand porcelain below the same fittings](../media/porcelain-dining-42-v118.jpg) |
| Seed 731 dining | ![Original tile in a differently oriented dining-hotel bath](../media/porcelain-dining-731-v117.jpg) | ![Sand glaze follows the floor between the door, tub and basin](../media/porcelain-dining-731-v118.jpg) |

The matched walks reproduce all 71 signed positions, four door-opening events, normalized terminal saves, and 1,020,800 decoded audio samples across the three pairs. The independent sage repeat matches the route, save bytes and decoded audio. Its doorway floor patch matches every decoded RGB pixel. Two pixels elsewhere in the close frame differ by one 8-bit step, and the earlier door approach frame matches all decoded RGB pixels.

All seven native visits ran serially on the docked RTX 4090 via DirectX 12. The longest took 80.50 seconds. Peak sampled temperature was 38.65 °C. The host stayed on the same boot with no new WHEA or display alert.
