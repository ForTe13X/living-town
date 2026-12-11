# Partitioned residential suites in v133

The fitter tests continuous interior boundaries in private sleeping regions of at least 40 m² with fitted storage. It preserves the exact shortest routes to the original cot, wardrobe, and signed shelf sides. Other signed fixture approaches can take a short detour. Each accepted boundary includes a real door edge with clear standing space and a clear swing toward the receiving room. The sleep and dressing components are separate in the floor graph. Where another seam fits a window, table and usable seat with viable routes, the same program can admit a separate flexible room. [Subdivision fitter](../../crates/worldgen/src/furnishing/domestic/bedroom_program/subdivision.rs)

![Before and after plan pairs for three generated suites at the same scale, showing partition edges, door swings, bed and stock routes, and separate room uses](../media/residential-subdivision-plans-v133.png)

| Generated residence | Old connected region | Signed room split and door |
| --- | --- | --- |
| Seed 731 house `(87318, 116363)`, grade | 179 m² | 65 m² sleeping and 114 m² dressing and storage. Door `(87313, 116375)` → `(87312, 116375)`. |
| Seed 20261117 house `(-41510, -66975)`, level 1 | 222 m² | 36 m² sleeping and 186 m² dressing and storage. Door `(-41516, -66991)` → `(-41516, -66992)`. |
| Seed 42 house `(62354, -269399)`, grade | 91 m² | 35 m² sleeping, 24 m² dressing and storage, and 32 m² flexible use. The windowed flexible room has an existing table and seat. Two separate doors connect the three rooms. |

The new doors are part of normal walking and home activities. Player and resident paths use the same boundary. The cutaway uses original lime plaster, oak skirting, and a hinged oak leaf with a bronze latch. Sleeping and dressing floors use different timber finishes at the actual room edges. The modeled doorway has at least 0.748 m of clear passage with the leaf open. The art check sampled the swing at 91 angles. [Original partition kit](../../tools/art_pipeline/build_partition133.py) · [Bevy projection](../../crates/bevy_client/src/assembly_view/residential_suite.rs) · [Door and save regression](..\..\crates\sandbox_world\tests\save\residential_subdivision.rs)

The three-seed survey found 163 admitted suites in bounded settlement windows. Four admitted a third room with daylight and usable table and chair contacts. Each new leaf can close while the original through-routes remain available. The grade sample's second seam would place all three sleeping-room windows in the new room. Upstairs, the furnished secondary seams intersect the existing shelf bank or a protected entrance. The first split therefore leaves a 186 m² storage and dressing hall upstairs. [Local subdivision census](../../local/verification/residential-subdivision-v133/layout-census.txt)

## Installed layout measurements

The local scan compared 11,373 exact bedroom labels across 4,065 paired map headers. It counted 2,653 bedrooms with same-floor cardinal contact to a hall, 2,498 with contact to labeled closet, storage, or dressing space, and 824 with both. These counts come from labeled footprint boundaries. The new partitions and hinged doors are fitted to this generator's own rooms and working routes. [Local adjacency measurements](../../local/verification/residential-subdivision-v133/installed-bedroom-adjacency.json)

## Matched in-game routes

The grade visits start outside the same house, reach the original cot, then cross to the original shelf. The v132 and v133 routes have 37 signed positions each, with an exact 14-position prefix into the room. The seated saves match after normalizing the generator version. The final v133 save adds the open door at `(87312, 116375)`. The route restores four notebooks and seven total items to the original shelf. The first decoded audio difference occurs after 491,201 matched samples of 571,200 at 24 kHz. [Matched route receipts](../../local/verification/residential-subdivision-v133/capture/native-matched-verification.json)

![Matched grade stock approach, with the original space on the left and the new partition and open door on the right](../media/residential-subdivision-grade-v133.jpg)

The upstairs visits take the same outside entrance, stair and private threshold, then rest on the original cot. A resident occupied the initial bedside contact in a trial. The matched visits use the existing east contact `(-41519, -66993)`. Both have 59 signed positions and restore two units of cloth and six total items to the original shelf. The new sleeping-room door adds an interaction. The new door state, clock and one resident's scheduled state account for the save differences. The decoded audio shares a prefix of 358,401 samples.

![Matched upstairs bedside captures, showing the new physical partition and its open door beside the original cot](../media/residential-subdivision-upper-v133.jpg)

## Door operation and the three-room suite

At both grade and level 1, the in-game door check records a blocked passage, an ordinary open action, a step through the signed edge, and a close action from the other side. The closed leaf keeps the adjoining room in shadow. Opening it reveals the floor and existing furniture beyond. [Native door operations](../../local/verification/residential-subdivision-v133/capture/native-door-verification.json)

![Closed and open states of the same signed door on grade and level 1](../media/residential-subdivision-doors-v133.jpg)

In the 91 m² suite, the player opens and crosses both new doors, then reaches the existing table and chair under the windows in the separate flexible room. [Native three-room visit](../../local/verification/residential-subdivision-v133/capture/native-flex-verification.json)

![Native cutaway showing the new sleeping, dressing and flexible rooms with two open oak doors](../media/residential-subdivision-flex-v133.jpg)

Both fresh processes loaded the exact closed-door save bytes. Each edge blocked passage on launch, then opened and allowed the player to recross. The first newly sampled checkpoints were 0.4 seconds later and changed only the simulation clock and resident state. The CPU test also verifies byte-identical immediate save round trips with an open leaf on both storeys. [Native cold checks](../../local/verification/residential-subdivision-v133/capture/native-cold-verification.json)

Nine serial verification runs, including the v132 controls, used DX12 on the docked RTX 4090. They peaked at 36.16 °C across one boot and reported no new hardware or display alerts. The three focused Rust checks and strict workspace Clippy passed, and all three GLBs rebuilt byte for byte. [Worldgen regression](..\..\crates\worldgen\tests\buildings\residential_suite_subdivision.rs)

## Reproduce the plans

The exporter records a matched v132 and v133 suite at each address. It verifies retained furniture, windows, stock contacts, and routes before writing the plan. [Signed plan export](../../crates/worldgen/examples/residential_subdivision_plan.rs) · [Atlas plotter](../../tools/draw_residential_subdivision_plan.py)

```powershell
cargo run --release -p worldgen --example residential_subdivision_plan -- 20261117 -41510 -66975 1 -41523 -66994 > local/suite-upper.tsv
cargo run --release -p worldgen --example residential_subdivision_plan -- 731 87318 116363 0 87304 116374 > local/suite-grade.tsv
cargo run --release -p worldgen --example residential_subdivision_plan -- 42 62354 -269399 0 62341 -269414 > local/suite-flex.tsv
py -3 tools/draw_residential_subdivision_plan.py local/suite-upper.tsv local/suite-grade.tsv local/suite-flex.tsv --out local/partition-plans.png --table local/partition-plans.tsv
```
