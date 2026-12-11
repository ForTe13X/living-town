# Fitted waiting groups at hotel receptions

The public fitter starts with the open floor graph between the lobby entrance, reception and stairs. It identifies a viable reception counter from its two working sides. It then fits a sofa or two armchairs, a coffee table and a rug to the available waiting space. The measured mixed-use sites also fit a side table. Each furniture footprint and reachable approach comes from the signed floor plan. [Public fitting](../../crates/worldgen/src/furnishing/lodging/public.rs)

| Seed 42 program | Entrance | Existing counter | Visitor position | Waiting photograph position |
| --- | --- | --- | --- | --- |
| Mixed-use | `(63728, -214184)` | `(63715, -214170)` | `(63716, -214170)` | `(63714, -214167)` |
| Dining hall | `(-3614, -261056)` | `(-3609, -261057)` | `(-3610, -261057)` | `(-3608, -261055)` |

The regression covers both programs on seeds 42 and 731. It preserves the reachable two-cell routes at the admitted counters and stairs. The compact roadside hotel serves as a control and keeps its established layout. The CPU walks start on the real street, open the public entrance and reach the desk, waiting area and stair foot. [Plan and access checks](..\..\crates\worldgen\tests\buildings\hotel_public_furnishing.rs)

The mixed-use lobby pairs a slate sofa with an earthenware side-table accent. The dining hotel uses paired sage armchairs. Both programs use a low oak table, reading material, a woven rug, and a plaque on the guest side of the existing reception counter. The oak tables expose their actual top surfaces to the stock renderer. [Furnishing and materials](../../crates/bevy_client/src/assembly_view/dressing/hotel_lobby.rs)

## In-game comparison

| Program | v114 | v115 |
| --- | --- | --- |
| Mixed-use | ![Open waiting area beside the reception counter](../media/hotel-waiting-mixed-v114.jpg) | ![Slate sofa and woven rug with two furnished tables beside reception](../media/hotel-waiting-mixed-v115.jpg) |
| Dining hall | ![Open floor opposite the dining hotel's reception desk](../media/hotel-waiting-dining-v114.jpg) | ![Paired sage chairs and a low oak table beside the dining hotel's reception](../media/hotel-waiting-dining-v115.jpg) |

The mixed-use walk matches all 83 signed positions, the entrance opening, six stops and all 561,600 decoded audio samples. After normalizing the generator field, the terminal save differs only in one person's state. That person is still walking with one work task completed in v115 and is resting with two completed in v114.

The dining route reaches all six of the same stops and opens the same entrance. It takes four extra steps around the new furniture. Its terminal save differs in the resident states and clock phase, and the longer recording contains 516,800 decoded audio samples instead of 504,000. Both programs round-trip every native save. The comparison checks access to reception and the stair foot. Check-in behavior remains open.

All four captures used the docked RTX 4090 via DirectX 12. The longest ran for 98.63 seconds. The highest sampled GPU temperature was 37.39 °C. There was no reboot or new WHEA or display alert.
