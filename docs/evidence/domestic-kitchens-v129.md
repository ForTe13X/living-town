# Fitted domestic kitchens in v129

The fitted kitchen plan traces the signed entrance to existing preparation, storage, and utility positions. Single-cupboard, straight, and L-shaped runs keep their original floor and fixture addresses. A galley can add an opposing cabinet bank when both working sides remain usable. A peninsula can extend a sound cabinet end into the room when an operator and someone passing can both fit. Every admitted extension preserves the original operating distances and threshold routes. Its added cabinets occupy real squares and hold finite stock. [Program fit](../../crates/worldgen/src/furnishing/kitchen/program.rs) · [Cabinet fit and route checks](../../crates/worldgen/src/furnishing/kitchen/program/annex.rs)

![Nine measured kitchen blueprints with signed doors, furniture, use zones, and circulation paths](../media/domestic-kitchen-plans-v129.png)

| Layout in the atlas | Measured examples |
| --- | --- |
| Single cupboard | Two compact 3 m² kitchens on the first and second upper storeys of the same apartment. The rooms receive Refined and Serviceable finishes. |
| Straight and return | Straight runs at 27 and 32 m², with a separate 18 m² Premium L-shaped return. |
| Peninsula | A 30 m² Refined house kitchen fits an attached prep counter alongside an original south-facing counter. The working side and pass-through stay clear. |
| Galley | A 36 m² Serviceable upper flat fits two additional cabinets. Two houses fit a galley at 40 and 45 m² with Premium and Refined finishes. |

The survey covered 747 existing fitted runs in two ordinary seeded districts, producing 743 valid programs. Sixteen accepted an opposing bank and six accepted a peninsula. The regression covers seven properties, all five layouts, all three size classes, and all three finish tiers. It checks the v128 floor and fixture addresses, signed thresholds, domestic fits, and exact distances to existing working sides. [Focused regression](..\..\crates\worldgen\tests\buildings\domestic_kitchen_programs.rs)

Floor tile uses a repeatable 30 cm quarry pattern with bevel normals. Prep and utility tiles use subtle variations within the same finish. Refined linen and Premium sage ceramic faces attach to the cabinet backsplash without covering the taps or stock trays. A signed opaque wall supports the utensil rail, ceramic rack, or herb ledge. The cutaway retains the adjoining solid wall span through the mount, ending at doors, glazing, and corners. [Cabinet and floor recipe](../../tools/art_pipeline/build_kitchen129_finishes.py) · [Glazed tile and fittings recipe](../../tools/art_pipeline/build_kitchen129_accents.py)

## Installed rooms measured for scale

Across 4,065 Muldraugh headers with a matching map pack, the exact `kitchen` label identified 6,508 grade rooms with a 21 m² median and 1,211 upper rooms with a 20 m² median. The median short room dimension was 4 m in both groups. The middle three fifths spanned 3–5 m. Short room bounds describe the space available before placing furniture and assigning a working aisle. [Local dimensional census](../../local/verification/domestic-kitchens-v129/installed-kitchen-areas.json)

## Matched in-game visits

Each pair starts outside the same generated property and uses matching camera and crop settings. The upper galley route uses the ordinary stair and apartment latch. All routes move one existing item into inventory and return it at the same signed working side.

| Generated kitchen | v128 | v129 |
| --- | --- | --- |
| Refined house with peninsula, seed 42 | ![Original house prep area beside the stair](../media/kitchen-peninsula-v128.jpg) | ![Joined preparation counter, quarry tile, linen backsplash, and ceramic display supported by the room wall](../media/kitchen-peninsula-v129.jpg) |
| Serviceable upstairs galley, seed 42 | ![Original bank of cabinets and open floor opposite](../media/kitchen-upper-galley-v128.jpg) | ![Two fitted opposite cabinets and a utensil rail beyond the clear galley aisle](../media/kitchen-upper-galley-v129.jpg) |
| Premium house galley, seed 731 | ![Original pantry and windows beyond the prep route](../media/kitchen-galley-v128.jpg) | ![New pantry module, sage backsplash, and herb ledge fitted between windows](../media/kitchen-galley-v129.jpg) |

The final matched routes agree on 76 signed positions, all recorded route events, the original stock transfers, and normalized terminal saves. Each version decoded the same 1,694,400 mono audio samples. The three cases add four solid cabinet squares. Separate stock tests at one new fixture per property take and return one cloth and cold-load the held item. [Matched native comparison](../../local/verification/domestic-kitchens-v129/capture/comparison-warm-repeat.json) · [New cabinet and stock checks](../../local/verification/domestic-kitchens-v129/capture/cpu-comparison.json)

In a separate in-game visit, the player reloaded at the peninsula's working side `(34586, 60316)` and took one cloth from the new countertop at `(34586, 60315)`. The shelf count went from 1 to 0 and back to 1 as the player returned it. Ten serial native runs, including the first camera checks, used DX12 on the docked RTX 4090 and peaked at 37.39 °C. The guards logged no new hardware or display alerts. [Native new countertop interaction](../../local/verification/domestic-kitchens-v129/capture/new-counter-42/v129/native-contact-proof.json)

The first captures showed isolated backing panels on walls lowered by the cutaway. The repeat captures verify continuous opaque supports across the admitted wall runs and clear gaps at windows. Strict workspace Clippy and three focused kitchen tests passed. Seven original models and both floor maps rebuilt byte for byte.

## Reproduce the plans

Export the peninsula and upper galley from their generated properties at seed 42.

```powershell
cargo run --release -p worldgen --example kitchen_plan -- 42 34582 60311 -110693 -26242 > local/kitchens.tsv
py -3 tools/draw_kitchen_plans.py local/kitchens.tsv --room '42:34582:60311:0:34585:60312' --room '42:-110693:-26242:1:-110700:-26238' --out local/kitchens.png
```
