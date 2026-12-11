# A shift at the neighborhood market

In the recorded v39 visit on seed 42, the grocery had three bread rolls and one apple on the display by the door. Taking a roll changed both the tray and the player's bag. Tess Ross could accept the roll or take lunch herself. The clerk carried actual units from a reserve shelf to a sales counter. Current market starts discover a grocery in the generated region, so its address, people and inventory can differ from the recording. [Watch the 13-second native film](../../local/evidence/market-31122026/a-shift-at-the-market.mp4) · [Current discovery and gameplay](inhabited-worlds.md)

![The explorer shares lunch with the stock clerk beside the weighing scale while the shopkeeper walks past.](market-neighbors.jpg)

## Play the shift

```powershell
./tools/dev.ps1 -Action Market -Seed 42 -Kit survey
./tools/dev.ps1 -Action Market -Seed 42 -Kit survey -Resume
```

Use WASD to approach a shelf, table or counter. The inventory panel starts open at the market. Press **I** to open it anywhere else.

| Action | Key |
| --- | --- |
| Switch between fixtures that are within reach | Tab |
| Select a stack on the fixture | [ or ] |
| Take one unit | T |
| Select a stack in the bag | , or . |
| Return one unit to a fixture | R |
| Eat one unit of food | C |
| Offer the selected food to a hungry person beside you | G |
| Save or restore the game | F5 or F9 |

Seed 31122026 opens at a different grocery. Its counter held two tins of beans and one bottle of tea. The recorded visit shows the player returning a tin, eating one, sharing food and leaving with tea. Marta Lane completed two deliveries. Both markets saved and restored their stock, carried goods and people. To record a new visit, run the command below. The film includes sound from the player's in-game footsteps. [Seed 42 event record](../../local/evidence/market-42/market-day.json) · [Seed 31122026 event record](../../local/evidence/market-31122026/market-day.json)

```powershell
./tools/dev.ps1 -Action MarketDemo -Seed 31122026 -Kit survey -FixedCapture -RecordVideo local/evidence/market-film.mp4 -RecordFps 30
```

## Upstairs at home

An existing v39 bedroom checkpoint opens on the same floor. Walk to the kitchen and Lin Reed can help herself to a tin of beans. In the normal client, one resident meal left the pantry down one tin and the player's bag empty. The player then took a second tin and returned it. Saving and loading preserved both people and the one spent serving. The family pantry belongs to its dwelling. Staff and neighbors respect closed doors, occupied squares and private floor areas. [Native keyboard play and checkpoint receipts](../../local/evidence/market-interactive/verified.json)

![The player and Lin Reed meet at the kitchen counter in a furnished home above the street.](household-pantry.jpg)

## What the purchased games contributed

In Project Zomboid's compiled `ItemPickerJava`, the room-specific path selects a distribution using the room name and container type. Capacity checks also take place during insertion. Here a kitchen counter can hold food, a bathroom shelf can hold linen or soap, and a workshop can hold timber, nails or a wrench. The existing shop specialty governs both the retail floor and its stockroom. An independently seeded selection for each fixture makes its initial contents insensitive to visit order. Saves record changes to those quantities. [Original stock generator](../../crates/sandbox_world/src/stock.rs) · [Save reconciliation](../../crates/sandbox_world/src/stock/persistence.rs)

RimWorld's compiled `ThinkNode_Priority.TryIssueJobPackage` tries child jobs in order and accepts the first valid result. In this sandbox, people choose food, a delivery, work or rest from stations they can actually reach. One search per decision supplies distances and the first walkable step to the available stations. A clerk can return a parcel to a reserve shelf if the receiving counter fills during the trip. Detailed movement runs at the occupied site every 650 ms. An absent household accrues hunger from simulation time when revisited. [Station selection and movement](../../crates/sandbox_world/src/inhabitants/simulation.rs) · [Household persistence and occupancy](../../crates/sandbox_world/src/inhabitants.rs)

A five-seed survey sampled 80 shop-centered chunks containing 185 distinct buildings. It found **5,491 stocked fixtures and 25,232 units across all 12 item types**. All sampled fixtures had an unfurnished cardinal interaction side with an open edge or an operable door. The sample includes 513 kitchen fixtures and 85 workshop fixtures. Its shop-centered selection makes these counts unsuitable for estimating region-wide shop density. [Sampling method and room counts](../../local/evidence/stock-v40/coverage.json)

## The orchard print

The original generated pear-and-apple illustration is mounted on a single grocery display. The scale, empty trays and sign stay put as food disappears. The shipped 384 × 256 texture uses a direct reduction of the 1536 × 1024 image. On the configured RTX 4090, ComfyUI's RealESRGAN x2 run took 1.30 seconds from submission to observed completion. At a 192 × 128 preview size, mean absolute RGB error against the reduced original was 3.66 for the neural restoration and 0.27 for bicubic. Direct reduction retained the printed grain and border. [Game texture](../../assets/kits/models/orchard-crate-label.png) · [Comparison sheet](../../local/art/refinements/orchard-crate-label/comparison.png) · [Experiment receipt](../../local/art/refinements/orchard-crate-label/receipt.json)

## Verification

The two market floors began with 433 and 499 units respectively. For each item kind, the final fixture quantities, carried stock and consumed servings reconcile to its initial count. Both clerks completed two deliveries. The historical v39 gallery walkthrough also ran again. Its checkpoint bytes and the sales-floor and living-room images matched the archived run exactly. The kitchen image differed by one pixel. [Native records and film metadata](../../local/reports/verified-workspace-market-final/native-summary.json)

The workspace passed formatting and strict Clippy checks. Across 54 unit and integration suites, 306 tests passed and eight were marked ignored. Documentation tests and the district inventory example passed as well. [Test-by-test summary](../../local/reports/verified-workspace-market-final/results.json)
