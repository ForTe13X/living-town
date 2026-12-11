# Fitted kitchen runs

Generator 72 fits cabinetry to the resolved kitchen walls. Detached houses and upper apartments can receive a straight run or a return when the whole fit leaves the original kitchen accessible. The narrow HighStreet flats can take one shallow cupboard. Existing counters keep their positions, facing, and stock addresses.

![Native kitchen comparison and fitted cabinet details](kitchen-runs-v72.jpg)

## Layout and construction

A room fit starts from the final walls, door and window openings, stair landings and existing working squares. The fitter tests the proposed cabinets together. The reachable floor before and after the fit must differ only by the new cabinet cells. This allows a return to leave a clear working square between its new shelf and an occupied corner. The full plan is resolved before chunk projection, including cabinetry on either side of a chunk seam. [Kitchen fitter](../../crates/worldgen/src/furnishing/kitchen.rs) · [Geometry tests](..\..\crates\worldgen\tests\buildings\kitchen_runs.rs)

The production survey revisited 485 kitchens in 96 buildings across three seeds. It fitted 55 straight runs, 139 returns and 72 single cupboards. It added 506 slots and reused 15 fixture addresses. The 219 rooms without a fit retained their original plan and fixtures. The sampled room shapes include repeated apartment floors. [Counts by building family and storey](../../local/reports/kitchens72/adoption/adoption.md)

Four original GLBs supply a recessed sink and draining board, prep drawers, a pantry counter and a shallow cupboard with walnut stiles. The stiles and low brace keep its support visible when the cutaway removes the adjacent wall. The floor modules join at one-metre intervals with worktops at 0.920 m. Geometry checks verified the seams, the sink recess, and the working supports that carry mugs, folded cloth and bowls. These surfaces also locate the hand during the take and return animations. The models rebuilt byte for byte. [Asset builder](../../tools/art_pipeline/build_kitchen_wall_run.py) · [Geometry and build receipt](../../local/evidence/kitchens72/art/asset-receipt.json)

## Native checks

| Site | Layout | Stops | Working modules | Stair flights |
| --- | --- | ---: | ---: | ---: |
| Seed 731, detached home at (53743, −206245) | Four-module west-wall run | 16 | 4 | 0 |
| Seed 42, detached home at (63138, −212120) | Three-module return with retained corner counter | 13 | 3 | 0 |
| Seed 42, HighStreet lobby at (63114, −212303), +1 flat | Single shallow cupboard | 10 | 1 | 1 |
| Same HighStreet lobby, +2 flat | Single shallow cupboard | 12 | 1 | 2 |

Each route starts outside, crosses a real doorway, and uses the fitted face of each fixture to take and return a particular item. A new game process loads the saved checkpoint with that item in hand and returns it to the same fixture. All four visits and four cold loads rendered on the RTX 4090 with DirectX 12. In a fitted kitchen, **Q** can turn the camera toward the working face. [Straight run](../../local/evidence/kitchens72/straight-final/kitchen-proof.json) · [Return](../../local/evidence/kitchens72/return-final/kitchen-proof.json) · [First flat](../../local/evidence/kitchens72/single-supported/kitchen-proof.json) · [Second flat](../../local/evidence/kitchens72/single-upper2-supported/kitchen-proof.json)

The prior generator provides a matched control for the detached kitchen. It uses the same seed, doorstep and in-room standing square. The longer run preserves the window corner while joining the existing counters. The surrounding kitchen still contains older freestanding furniture and open floor beyond the new worktop. The upstairs cupboards fit a three-cell kitchen, so their visual and usable capacity remains small. [Matched control footage](../../local/evidence/kitchens72/straight-v71-control/visit.mp4) · [Prior survey of narrow kitchens](../../local/reports/addon-pcg/kitchen-census/census.md)

Three archived v71 district visits reproduced all 12 CPU route, report and save files byte for byte. The native v71 development replay matched the signed route, all saved checkpoints and 2,467,200 decoded audio samples exactly. It matched 1,070 of 1,542 rendered frames exactly. Of 49 checkpoint images, 32 matched exactly and the largest change affected 74 pixels. [Archive export receipts](../../local/reports/kitchens72/archive-v71) · [Native archive replay](../../local/reports/kitchens72/archive-v71-native-replay.json)

## Workspace verification

The resumed workspace run covered 107 harnesses. It recorded 537 passing tests, eight ignored and one failed assertion. The assertion was using the latest generator to exercise a v71 HighStreet case. The corrected test explicitly loads v71. All three compound tests passed on rerun. Doctests, formatting and strict workspace Clippy passed. [Workspace run](../../local/reports/kitchens72/workspace-resumed/fb9757a/report.json) · [Corrected compound tests](../../local/reports/kitchens72/tract-compound-final.log) · [Clippy](../../local/reports/kitchens72/clippy-final.log)

## Reproduce the straight run

Run from the repository root in PowerShell.

```powershell
cargo run --release -p sandbox_world --example kitchen_run_visit -- local/visits/kitchens72 731 straight 53743,-206245
$env:WGPU_ADAPTER_NAME = 'NVIDIA GeForce RTX 4090'
$env:WGPU_BACKEND = 'dx12'
$env:RUST_LOG = 'warn,bevy_render::renderer=info'
cargo run --release -p bevy_client --bin sandbox -- --region --resume --kit survey --hide-hud --save local/visits/kitchens72/curb-start.json --observe-route local/visits/kitchens72/route.json --capture-fixed --record-fps 15 --capture local/visits/kitchens72/frames --record local/visits/kitchens72/visit.mp4
```
