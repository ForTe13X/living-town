# Working hotel reception and saved room access

The reception plaque, guest contact and staff post now resolve to the same counter. The reception adds an open register, a brass bell and a card tray. Their placement uses the height and depth of the built counter, with a clear signing area on the visitor side. The working fixtures and staff assignment apply to mixed-use and dining hotels with a fitted desk. [Shared reception geometry](../../crates/worldgen/src/furnishing/lodging/reception.rs) · [Fitted desk props](../../crates/bevy_client/src/assembly_view/dressing/hotel_lobby.rs)

The clerk keeps a stable resident identity. They walk to the staff side, face the counter while working, leave during their break and return. The ordinary interaction at the visitor tile requires that worker at the post. A check-in issues access to one furnished, initially locked suite at the property. Pressing interact again reports the same room. The save holds the exact suite and storey. The key opens the original suite latch from the signed hall side. [Clerk routine](../../crates/sandbox_world/src/inhabitants/reception.rs) · [Check-in and suite key](../../crates/sandbox_world/src/hotel_reception.rs)

| Property, seed 42 | Desk | Guest side | Staff side | Assigned suite | Hall side |
| --- | --- | --- | --- | --- | --- |
| Mixed-use | `(63715, -214170)` | `(63716, -214170)` | `(63714, -214170)` | `(63692, -214167)`, level 2 | `(63692, -214166)` |
| Dining | `(-3609, -261057)` | `(-3610, -261057)` | `(-3608, -261057)` | `(-3607, -261075)`, level 1 | `(-3606, -261075)` |

The direct interaction tests wait six clock ticks for the mixed-use clerk and two for the dining clerk. They exercise a staff-side attempt, a missing clerk, repeat check-in, reload, opening the assigned door, and a rejected interaction at another locked suite. The save validator rejects duplicate stays and a stay addressing the bathroom door. Independent resident tests cover leaving and returning to the post, cold shift repeatability and v116 roster compatibility. [Interaction and save test](..\..\crates\sandbox_world\tests\transit_facilities\hotel_reception.rs)

## In-game check-in and suite entry

| Program | Signed counter | Cold suite entry |
| --- | --- | --- |
| Mixed-use | ![The receptionist opposite the visitor at the register and bell](../media/hotel-check-in-mixed-v117.jpg) | ![The assigned suite opens on level two after the cold reload](../media/hotel-key-entry-mixed-v117.jpg) |
| Dining | ![An assigned clerk works at the furnished dining-hotel counter](../media/hotel-check-in-dining-v117.jpg) | ![The saved key opens the assigned dining-hotel suite on level one](../media/hotel-key-entry-dining-v117.jpg) |

The mixed-use route records 57 signed positions before check-in and 84 after a cold start, with two actual stair flights. The dining route records 35 and 33 positions with one flight. Both checkpoints still show the issued suite locked. Both cold walks open the assigned door from its signed hall side using the saved key. The final saves record just that suite's latch change.

An independent mixed-use repeat matches the route and interaction events, terminal save bytes, the check-in PNG, and all 358,400 decoded audio samples. All five new native visits ran serially on the docked RTX 4090 via DirectX 12. They completed under the watchdog on the same boot, with no new WHEA or display alerts. Peak sampled GPU temperature was 37.59 °C.

Stay expiry, checkout, and payment remain open.
