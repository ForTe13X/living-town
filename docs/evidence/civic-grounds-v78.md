# Fitted branch-library grounds

Survival Lab generates a branch library from a signed road and lot. The grounds include the walk from the curb, a public door, a separate staff door, and at some sites an independently accessible meeting room. Generator v78 fits landscaping to those grounds after the building and access routes are in place.

## What the generator fits

- Each library has two candidate flanks in the road-facing frame. An oak crown needs a clear circular envelope with a 2.0 m radius. A flank that cannot fit an oak can take a compact birch at 1.3 m or keep its lawn. The test includes every cell touched by the projected circle. The access walks, doors, walls, and off-site ground cannot contribute area to that circle.
- Existing planting cells carry flowering plants and shrubs. A separate seeded pass adds lower planting near the beds and tree stems. Each root belongs to its own signed chunk. A tree changes collision on its trunk square. The earlier planting beds retain their boundary and collision.
- The view reuses the native oak, birch and floral meshes. Three original shrub forms use folded leaf faces and retain their physical bounds at each level of detail. Stone edging follows the perimeter of connected beds. Existing wildgrass projection gives way to the managed planting palette on the library lawn.

The spacing rules and radius checks draw on the Geo-Scatter edge-mask study. The asset review uses botaniq to measure the full geometry, ground pivot and cost before treating another model as a possible fit. [Source study and use in city generation](../blender-pcg-study.md) · [Planting fitter](../../crates/worldgen/src/regional/civic/planting.rs) · [Library grounds and façade projection](../../crates/bevy_client/src/assembly_view/civic.rs)

## Geometry and archived generation

The survey tests seeds 42, 731 and 20261117 across all four street orientations and both library layouts. It compares every covered civic square to v76, including signed crown envelopes across chunk seams. Library addresses, authored paths, approaches and building tiles compare exactly. The expected terrain change is a blocking feature on each newly reserved trunk cell. Earlier libraries continue to load under their saved generator versions.

## Native visits

| Seed and site | Fitted grounds | Visit |
| --- | --- | --- |
| 42, entrance `(115703, 289030)`, inward west | 30 placements including an oak and a birch | 18 signed positions from the road to the reading room. [v76 visit](../../local/evidence/civic-planting78/held-out/v76/visit.mp4) · [v78 visit](../../local/evidence/civic-planting78/held-out/v78/visit.mp4) · [Matched native frame](../../local/evidence/civic-planting78/held-out-front-comparison.png) |
| 731, entrance `(58950, 174660)`, inward north | 27 placements including two birches | 43 signed positions from the curb through the public rooms and the side meeting entrance. [v76 visit](../../local/evidence/civic-planting78/wing/v76/visit.mp4) · [v78 visit](../../local/evidence/civic-planting78/wing/v78/visit.mp4) · [After-hours visit](../../local/evidence/civic-planting78/wing/v78-after-hours/visit.mp4) |

The paired walks use the same actual building addresses, camera stops and door actions. Both native versions take the same 18 positions in seed 42. Two of those positions differ from the shortest route used by the headless planner, which reaches the same destination in the same number of steps. The after-hours walk enters through the side door and reaches the meeting room with the main door and inner divider closed. At the independent cold starts, each archived and current pair restores the same place and doors, then produces the same notebook stock changes during the recorded hold. [Observer inputs and signed door proof](../../local/reports/civic-planting78/library-routes/evidence.md)

The recordings use the native Bevy renderer at 1440 × 900 and 15 fixed frames per second. Each capture receipt records the GeForce RTX 4090 and DirectX 12. The v76 and v78 pairs have identical movie clocks and decoded PCM audio. Normalizing the generator number gives byte-for-byte identical terminal saves. [Native receipts and movies](../../local/evidence/civic-planting78/) · [Native comparison results](../../local/reports/civic-planting78/native-comparison.json) · [Measured asset dimensions and source traces](../blender-pcg-study.md#from-authored-scenes-to-generated-districts)

The three integration targets `civic_planting`, `regional_civic` and `neighborhood_parks` passed with five tests. The workspace library run passed 159 tests with one existing timing probe ignored. Workspace formatting and strict all-target Clippy passed.

The v78 research branch starts at the verified v76 domestic build. The v77 warehouse research remains on its own branch.
