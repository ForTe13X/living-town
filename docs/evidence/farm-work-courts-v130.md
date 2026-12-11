# Fitted farm work courts in v130

An ordinary county farm can fit a two-cell branch from its existing shed apron to a separately paved work court. The fitter checks dry farmland, grade, road clearance, and the retained compound boundary. Packing courts try 7 × 5 m and fall back to 6 × 4 m where the frontage is tighter. Utility courts use 5 × 4 m. Each has one blocked bench square and a signed working side. The branch leaves the original farmhouse, shed, driveway, kitchen garden, and crop plots in place. [Court fitter](../../crates/worldgen/src/regional/farmsteads/work_court.rs) · [Farm and crop regression](..\..\crates\worldgen\tests\regional\farm_work_courts.rs)

![Farm footprints, county roads, and enlarged packing and utility court layouts](../media/farm-work-court-plans-v130.png)

| Generated court | Area | Working fit |
| --- | --- | --- |
| Broad packing court, seed 42 | 35 m² | South-facing wash bench with a recessed drain and a signed handling lane off the old apron. |
| Compact packing court, seed 42 | 24 m² | East-facing wash bench and a shorter approach on the same use program. |
| Utility court, seed 731 | 20 m² | East-facing oak workbench with an open lower shelf, a clear worktop, and painted standing marks. |

Seed 42 admitted 38,248 of 38,262 farmsteads and seed 731 admitted 37,070 of 37,088. The two seeds cover all four orientations and three court sizes. The atlas marks the retained shed approach, the new route from the same public road, and the actual working side beside the bench. The worktops and concrete surface are original assets. [Measured export](../../crates/worldgen/examples/farm_work_court_plan.rs) · [Workbench recipe](../../tools/art_pipeline/build_farm130_work_court.py) · [Concrete recipe](../../tools/art_pipeline/build_farm130_concrete.py)

Packing benches start with two apples and one cloth and accept apples, cloth, and soap. Utility benches start with one wrench and one box of nails and accept those items and cloth. Each has four places. The same inventory ledger handles taking, returning, and cold-loading those units. The gameplay and rendering both use the same registered bench and working square. [Outdoor stock binding](..\..\crates\sandbox_world\tests\stock\farm_workbench.rs)

## Installed farm support rooms

The local survey measured labeled interior rectangles from 4,065 headers with corresponding map packs. Sheds had a 9 m² median across 120 rooms, farm storage 36 m² across 162 rooms, and barns 77 m² across 199 rooms. These are interior bounds. The new outdoor courts take their dimensions from the clear frontage and existing approach of each generated farm. [Local measurement report](../../local/verification/farm-work-courts-v130/installed-farm-support.json)

## Matched in-game visits

Both version pairs start on the existing county road, enter and leave the retained work shed, turn on the old apron, and reach the same working-side address. The images use the same camera and crop within each pair.

| Generated court | v129 | v130 |
| --- | --- | --- |
| Packing court, seed 42 | ![Original cropland next to the shed apron](../media/farm-packing-v129.jpg) | ![Paved packing court with a zinc wash table, real apples, and a grated drain](../media/farm-packing-v130.jpg) |
| Utility court, seed 731 | ![Original field beside the retained apron](../media/farm-utility-v129.jpg) | ![Paved handling area and oak utility bench with wrench and nails on the worktop](../media/farm-utility-v130.jpg) |

The pairs agree on all 83 signed positions, route events, shed door states, and normalized terminal saves. The spatial checks found exactly 35 and 20 changed court tiles and 116 unchanged surrounding tiles. Across 1,388,800 decoded mono samples per version, 32,079 changed. All changes fall within 13 footsteps that moved from field to pavement after the old apron. [Native matched comparison](../../local/verification/farm-work-courts-v130/capture/comparison-warm-repeat.json) · [Spatial and stock regression](../../local/verification/farm-work-courts-v130/capture/cpu-comparison.json)

Separate in-game visits resumed from the two route endpoints and took and returned one item at each new bench. Apple stock changed from two to one and back to two. Wrench stock changed from one to zero and back to one. Cold-loading the held saves kept the item in the player's inventory and depleted the correct worktop. Eight serial native runs, including the initial captures, used DX12 on the docked RTX 4090, peaked at 37.11 °C, and logged no new hardware or display alerts. [Apple custody](../../local/verification/farm-work-courts-v130/capture/bench-42/v130/native-contact-proof.json) · [Wrench custody](../../local/verification/farm-work-courts-v130/capture/bench-731/v130/native-contact-proof.json)

The early runtime check caught an open bench square because the indoor collision rule only checked floor tiles. The new pavement check now blocks the bench and leaves its working side clear. The final rendering fills the exposed concrete edge, brings the explorer's grip up to the actual deck, and connects the wash drain to the grate. The two focused Rust regressions and strict workspace Clippy passed. Both workbench models and the two concrete maps rebuilt byte for byte.

## Reproduce the plans

Export the three generated farm addresses to plot their signed routes and workbench contacts.

```powershell
cargo run --release -p worldgen --example farm_work_court_plan -- 42 -106399 -299185 -95185 -188780 > local/farms42.tsv
cargo run --release -p worldgen --example farm_work_court_plan -- 731 -116414 -298107 > local/farms731.tsv
py -3 tools/draw_farm_work_courts.py local/farms42.tsv local/farms731.tsv --out local/farm-courts.png
```
