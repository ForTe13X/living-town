# Fitted private bedrooms in v132

The fitter divides the actual `Rest` region into entry, circulation, sleeping, storage, and dressing uses. It measures clear space from each room entrance and reserves the signed sides of existing furniture. A new wardrobe takes a solid backing wall and a reachable working square. A pair of joined modules needs four clear dressing squares beyond the doors and original working positions. Rooms that lack those clearances can take one shelf bay or keep the bedside arrangement. The size classification reads the usable room geometry. A separate seeded choice controls the finish and decor. [Room fitter](../../crates/worldgen/src/furnishing/domestic/bedroom_program.rs) · [Storage clearance](../../crates/worldgen/src/furnishing/domestic/bedroom_program/storage.rs)

![Six measured bedroom blueprints with sleep, wardrobe and dressing zones, signed walking sides, decor supports, and the same compact plan across three finish tiers](../media/private-bedroom-atlas-v132.png)

| Generated room | Floor / clear | Fitted use |
| --- | --- | --- |
| Seed 42 house `(-112600, 294557)`, grade | 9 / 5 m² | Compact bedside fallback at the original cot. |
| Seed 20261117 HighStreet flat `(118811, 87787)`, level 1 | 16 / 10 m² | One wardrobe with a north-facing working side. |
| Seed 42 apartment `(63027, -212303)`, grade | 16 / 12 m² | Two east-facing stock bays on a 2 × 2 m dressing area. |
| Seed 42 apartment `(63027, -212289)`, levels 1–3 | 12 / 9 m² per floor | Same dressing geometry with premium, serviceable and refined finishes. The rooms take a botanical print with reading set, textile art, and textile art with ceramic catchall respectively. |

The two cabinet modules share contact dimensions across ash, oak, and walnut finishes. The wider wardrobe and the separate louvred hanging bay place live personal goods on their signed shelves. New bays have six places and use the ordinary inventory and saves. The shelf stock model and the explorer's hand target use the same support geometry. The woven dressing mat follows the four clear squares. Three quilt patterns fit the same mattress. Prints use solid wall bays, and a book group or ceramic catchall can occupy the crown above the stock shelves. [Original model and texture recipe](../../tools/art_pipeline/build_bedroom132_storage.py) · [Bevy projection](../../crates/bevy_client/src/assembly_view/dressing/domestic/bedroom.rs) · [Stock integration](../../crates/sandbox_world/src/stock.rs)

## Installed bedroom measurements

The local scan counted 11,373 literal bedroom labels across 4,065 paired headers. Their median area was 15 map squares. The central 80 percent covered 9–24 squares. The medians were 14 at grade and 15 upstairs. The labeled bounds provide a scale comparison for the generated rooms. The fixture fit uses actual clear paths and supports. [Local aggregate measurements](../../local/verification/private-bedrooms-v132/installed-bedroom-benchmark.json)

The three-seed survey covered 2,521 fitted rooms in sampled districts and verified sites. It found 133 bedside layouts, 684 wardrobes, and 1,704 dressing layouts. New bays appeared in all four orientations. The fitted area had a median of 22 m² and a 90th percentile of 70 m². One existing upper `Rest` region in seed 20261117 at `(-41510, -66975)` spans 222 m² with a single fitted bedroom group. Its original cot approaches take 19–21 steps from the threshold. Internal partitions and separate uses are still needed at that scale. [Generated room census](../../local/verification/private-bedrooms-v132/layout-census.json) · [Measured large-room plans](../../local/verification/private-bedrooms-v132/plans/oversized-rest-existing-plans.png)

## Matched in-game visits

The same approaches start outside two existing properties, open the ordinary doors, and reach the same bedside contacts. The detached route climbs the existing stair. Both scenes are photographed at the ordinary room camera at the same moment in their route.

| Generated room | v131 | v132 |
| --- | --- | --- |
| Refined 16 m² apartment dressing room at grade | ![Original bedroom and bedside position](../media/private-bedroom-dressing-v131.jpg) | ![Joined wardrobes, woven dressing mat, ceramics and green quilt](../media/private-bedroom-dressing-v132.jpg) |
| Serviceable 18 m² detached bedroom upstairs | ![Original detached cot and furniture](../media/private-bedroom-detached-v131.jpg) | ![Ash wardrobe, striped quilt and textile picture](../media/private-bedroom-detached-v132.jpg) |

The pairs match all 59 signed player positions and all 23 timed events, including seated and standing contacts. The grade seated save matches byte for byte after normalizing the generator version. Its 536,000 decoded audio samples also match. The detached save changes in one resident's state. At the end of the visit, that resident works at the new signed wardrobe front. Two wood footstep cues were removed and five added in the detached audio comparison. Exterior, door, stair and carpet cues matched. One grade resident also changes position after the player leaves the bedroom. [Matched native comparison](../../local/verification/private-bedrooms-v132/capture/native-matched-verification.json)

The level 2 premium room in the seed 42 apartment combines basketweave parquet, a burgundy quilt, walnut cabinet faces, a woven wall print, and a ceramic crown group. The second viewing angle shows the working fronts and the actual clearance on the dressing mat.

![Premium upstairs bedroom with walnut cabinets, red mat, quilt, and framed textile](../media/private-bedroom-premium-v132.jpg)

## Wardrobe custody

At the grade dressing bay, the inventory action moves one folded linen from the shelf into the pocket and returns it. The shelf count goes **2 → 1 → 2**, and the total goes **6 → 5 → 6**. The fitted shelf is solid to walking. The same item is unavailable from the adjacent side of the cabinet. [Signed stock regression](..\..\crates\sandbox_world\tests\stock\private_bedrooms.rs)

![Native cabinet detail before taking one folded linen, after taking it, and after returning it](../media/private-bedroom-stock-v132.jpg)

The detached wardrobe transferred a pencil **2 → 1 → 2**, with the total **4 → 3 → 4**. Separate fresh processes loaded the exact held saves for both rooms, kept the item in the player's pocket, and returned it to the same cabinet. A third fresh process used the grade seated save and stood back at the original bedside contact `(63028, -212320)`. In the native visits, time advanced before the first new recorded checkpoint. Only `life` and `tick_phase` changed at those checkpoints. The CPU regression also compares immediate save round trips byte for byte. [Native stock resumes](../../local/verification/private-bedrooms-v132/capture/native-cold-stock-verification.json) · [Native bedside resume](../../local/verification/private-bedrooms-v132/capture/native-cold-rest-verification.json)

Ten serial verification runs, including the archived controls, used DX12 on the docked RTX 4090. They stayed on the same boot, peaked at 36.71 °C, and logged no new hardware or display alerts. The focused worldgen and stock tests and strict workspace Clippy passed. All seven new GLBs rebuilt byte for byte. [Worldgen regression](..\..\crates\worldgen\tests\buildings\domestic_bedroom_program.rs)

## Reproduce the plans

The exporter includes actual room cells, access sides and support addresses. Use the `--room` option on the plotter to choose rooms by seed, building coordinates, level, and room anchor. [Plan exporter](../../crates/worldgen/examples/bedroom_plan.rs) · [Atlas plotter](../../tools/draw_bedroom_plans.py)

```powershell
cargo run --release -p worldgen --example bedroom_plan -- 42 63027 -212289 > local/bedroom-stack.tsv
py -3 tools/draw_bedroom_plans.py local/bedroom-stack.tsv --out local/bedroom-stack.png --table local/bedroom-stack-summary.tsv
```
