# Warehouse keepers on a working shift

In v107, an existing warehouse support resident can take a delivered board from its signed receiving rack and move it to a separate usable storage shelf. The job fits warehouses with a dispatch counter, a route through the staff door, and a reachable staff meal counter. The fitter uses the floor plan and fixture contacts at generation time, so the same rules apply to single- and dual-bay layouts. [Keeper fit and schedule](../../crates/sandbox_world/src/inhabitants/warehouse.rs)

The keeper has a scheduled shift and carries one board with its original rack address. When the storage shelf fills, the keeper waits or returns the board to that address if there is space. Hunger can interrupt a trip at a staff counter with finite provisions. The meal consumes actual food and retains the board and its original rack address. When the item changes hands, ordinary stock operations update the same shelves the player can inspect. One planed board follows the left forearm, leaving the right arm free for the meal gesture. [Stock operations](../../crates/sandbox_world/src/stock.rs) · [Resident figure](../../crates/bevy_client/src/assembly_view/inhabited/figure.rs)

The local Project Zomboid Java study examined the separation of survivor profiles and instances in `SurvivorDesc` and `SurvivorFactory`, and the room and container context. The installed build's sampled human population methods in `IsoWorld` are stubs. Living Town revision `f204276b` supplies the comparable shift clock, legal fixture selection, commitment and replay pattern. The sandbox uses its own resident identities, room plans, occupancy and stock rules. [Implementation plan](../building-implementation-plan.md#district-landscape-streets-interiors-and-residents)

## Replay and save checks

On seed 57241 a regular freight waybill put two boards in the second receiving rack. The CPU replay collected one, ate from the staff counter while both shelves were full, and returned the board after the player freed room. After space opened at the storage shelf, the keeper collected again and stocked it. A world restored mid-carry matched the resident and saved stock during the paired ticks. A forged order pointing at a floor square failed validation. Seed 170219 exercised single-bay scheduling and verified the same roster and absent keeper state in the v105 archive. [Simulation regressions](../../crates/sandbox_world/src/inhabitants/warehouse_tests.rs)

## Native observations

| Staff meal with the board in custody | Deposit at the storage rack |
| --- | --- |
| ![Keeper at the staff counter](../media/warehouse-keeper-v107-meal.jpg) | ![Keeper at the signed storage rack](../media/warehouse-keeper-v107-stock.jpg) |

Four native observations on the docked RTX 4090 and DirectX 12 started from copied checkpoint saves. The camera watched the existing keeper and could only complete at the expected tick, fixture and carrying state.

| Scenario | Tick | Fixture | State after contact |
| --- | ---: | --- | --- |
| Staff meal, normal delivery | 987 | `(100865, 291586)` | Consumed beans, holding the board |
| Storage deposit | 1038 | `(100887, 291561)` | Deposited the board, hands clear |
| Staff meal with both racks full | 939 | `(100865, 291586)` | Consumed bread, holding the board |
| Return after one nail was removed from the source | 965 | `(100883, 291587)` | Returned the board, hands clear |

Every observed event wrote a checkpoint, and each visit passed the save round trip. Captures ran one at a time, with a 150-second process watchdog, adapter verification, temperature checks, and Windows hardware and display event checks. All finished in 62–68 seconds on the same Windows boot with zero new alerts in the checked event sources.

A fifth run repeated the normal meal from the same cold start. The route report, contact PNG and both checkpoint saves matched byte for byte. The renderer produced 67 identical raw frames out of 114. Across the two decoded 1440 × 900 videos, 99.03% of pixels matched exactly and the largest channel change was 20 levels. This indoor route produced no recorded audio cues.
