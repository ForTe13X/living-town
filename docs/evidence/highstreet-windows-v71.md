# Stocked windows on ordinary HighStreet

Each qualifying shop can now fit a second group near a glazed frontage. The produce cooperative adds a low green and cream market stall. The stationery and repair shop can add a blue writing cabinet with recessed pockets, drawer pulls and brass feet. A real wall bay follows the fitting. Openings, approaches and merchandise all keep their own positions in the same generated plan.

![HighStreet windows and the same stock approached from the sales floor](highstreet-windows-v71.jpg)

## Fitting the sales room

The generator fits the existing central display, then looks for a forward shop wall with a clear view to a second fixture. The new footprint has to preserve both continuous sales lanes and all current operating positions. Running the reachability check after the fit verifies that only the new footprint leaves the public reachable set. The fitter uses actual free floor area, and deeper rooms can put the display three cells behind its wall instead of one. [Fit and signed glazing](../../crates/worldgen/src/regional/tract/compound/displays.rs) · [Compound tests](..\..\crates\worldgen\tests\regional\tract_compound.rs)

Across 163 ordinary compounds on seeds 42, 731 and 99173, 125 gained both displays, 17 gained one, and 21 retained the original two. The model decks are 0.737 m for the produce stall and 0.824 m for the writing cabinet. Both assets were independently rebuilt with identical GLB bytes, and each deck passed 169 support and clearance samples. The same support pose drives item placement and the hand contact during a take or return. [Asset builder](../../tools/art_pipeline/build_highstreet_window_displays.py) · [Asset verification](../../local/evidence/highstreet71/art/asset-receipt.json) · [Live stock and hand pose](../../crates/bevy_client/src/assembly_view/inhabited/stock.rs)

## In-game views

At a signed window, press **Q** to cycle the viewing angle. The centered inspection view looks below the covered landing at a shallow angle. It keeps the existing path, glass, cabinet and stock. Visible tiles behind the window use the same shop fittings and inventory as the indoor view, with the window lamp aimed at the fitted depth. The normal isometric camera remains available. [Street sightline and stock projection](../../crates/bevy_client/src/assembly_view/retail_sight.rs) · [Exterior camera and foreground probes](../../crates/bevy_client/src/room_probes.rs)

The first recordings showed dark panes and the stationery canopy obscured the low cabinet. The final camera reveals the pane, door and produce trays from the street on both orientations. At the stationery pane the player and canopy still overlap some individual stock. The paired interior checkpoints give a full view of the stocked worktop. [Initial visual comparison](../../local/evidence/highstreet71/art/window-baseline-diagnostic.jpg)

| Seed and host address | Fitted window displays | In-game stops | Native frames |
| --- | --- | ---: | ---: |
| 42 at (63109, −212306) | Market stall and writing cabinet | 49 | 1,542 |
| 731 at (54080, −206321) | Both fittings on the opposite side of the road | 49 | 1,511 |
| 99173 at (63581, −209142) | Market stall. The compact stationery room keeps its existing repair display. | 47 | 1,476 |

Each walk crosses seven doorways at grade and climbs two flights. The player takes and returns an apple at each fitted produce support and moves one notebook from receiving to the stationery counter. A new game process resumes at +2 with the expected stock and player position. The RTX 4090 rendered all three routes and cold loads through DirectX 12. The main recordings are 1,440 × 900 with lossless ALAC sound. [Seed 42 film and checks](../../local/evidence/highstreet71/development-final/compound-proof.json) · [Seed 731 checks](../../local/evidence/highstreet71/opposite-final/compound-proof.json) · [Compact seed checks](../../local/evidence/highstreet71/compact-final/compound-proof.json)

The v70 archive reproduced all four exported files byte for byte. Its native replay matched the signed route, all checkpoint saves and 2,280,000 decoded audio samples exactly. The image stream matched 928 of 1,425 raw frames. Of 43 milestone stills, 26 matched exactly, and the largest change affected four pixels. All 106 workspace harnesses ran on the native runtime revision. They recorded 536 passed, zero failed and eight ignored. [Archive export hashes](../../local/reports/highstreet71/archive-v70-sha256.json) · [Archive replay comparison](../../local/reports/highstreet71/archive-v70-native-replay.json) · [Workspace report](../../local/reports/highstreet71/workspace/85ccd42/report.json)

## Reproduce the walk

Run in PowerShell from the repository root. The existing `--highstreet` exporter retains the v70 route. Use `--window-street` for the current generator.

```powershell
cargo run --release -p sandbox_world --example tract_compound_visit -- local/visits/highstreet71 42 --window-street 63109,-212306
$env:WGPU_ADAPTER_NAME = 'NVIDIA GeForce RTX 4090'
$env:WGPU_BACKEND = 'dx12'
$env:RUST_LOG = 'warn,bevy_render::renderer=info'
cargo run --release -p bevy_client --bin sandbox -- --region --resume --kit survey --hide-hud --save local/visits/highstreet71/curb-start.json --observe-route local/visits/highstreet71/route.json --capture-fixed --record-fps 15 --capture local/visits/highstreet71/frames --record local/visits/highstreet71/visit.mp4
```
