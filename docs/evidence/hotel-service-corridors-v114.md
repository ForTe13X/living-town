# Separate service corridors in mixed-use hotels

Generator v114 can enclose a two-cell-wide passage between a mixed hotel’s rear entrance and kitchen. It signs the passage only when both lanes are clear of furniture, working positions and stairs. The original service doors and prep contact stay in place. The fit preserves the reachability of the public floor when the service doors are closed. A blocked proposal leaves the original plan intact. [Passage fit](../../crates/worldgen/src/hotel/service.rs) · [Worldgen regression](..\..\crates\worldgen\tests\buildings\hotel_service_corridor.rs)

Both measured hotels fit 15 rows and 30 side-wall edges. The wall edges govern movement and the cutaway, with a taller wall on the far side when the player occupies the passage. The concrete and side strips follow the same outline. An enamel sign identifies the actual staff door. [Wall and sign projection](../../crates/bevy_client/src/assembly_view/hotel/service.rs) · [Floor finish](../../crates/bevy_client/src/assembly_view/room_floors/service_landing.rs)

| Seed | Rear door | Kitchen door | Prep fixture |
| --- | --- | --- | --- |
| 42 | `(-86854, -171037)` | `(-86854, -171052)` | `(-86851, -171054)`, beans |
| 13781 | `(-114428, -14857)` | `(-114443, -14857)` | `(-114445, -14854)`, apple |

Sandbox movement crossed the proposed partition line on both v113 layouts. The v114 movement check stopped at the new walls. The original staff route still took 22 steps through the two doors to prep on each site. Cold CPU replays returned the same finite item to its original fixture and matched the uninterrupted save bytes. The seed 42 lobby-to-dining route matched its 33 steps and terminal save, clear of the service corridor.

## In-game comparison

| Site | v113 shared hall | v114 staff passage |
| --- | --- | --- |
| Seed 42 | ![Rear service entry opens into the hotel's existing hall](../media/hotel-service-42-v113.jpg) | ![The staff door and near cutaway wall frame a dedicated passage](../media/hotel-service-42-v114.jpg) |
| Seed 13781 | ![Rotated hotel shows the service door and open landing](../media/hotel-service-13781-v113.jpg) | ![The same staff passage fits the rotated property](../media/hotel-service-13781-v114.jpg) |

Both matched staff visits retain all 23 signed positions, both door openings, the same stock transaction and a byte-identical terminal save after normalizing the generator field. Cold starts return the beans to two units and the apple to one. Each recording yields 585,600 decoded audio samples. The new walls change the sound mix near the open rear door. On seed 42 the enclosure value there changes from 0.9375 to 0.5. The passage still relies on the hotel's existing lighting.

The matched guest walk retains all 34 signed positions, both door openings, the normalized save and all 545,600 decoded audio samples. Seven new serial DirectX 12 captures complete on the docked RTX 4090 with no reboot or new WHEA or display alert. Each run watches GPU telemetry and has a 150-second process watchdog.
