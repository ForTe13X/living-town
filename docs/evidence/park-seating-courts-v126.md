# Fitted seating courts in v126

Neighborhood parks can turn a clear piece of lawn beside a signed walk into a small paved court. The fitter first tries a 3 × 2 m pad with two benches, then a 2 × 2 m pad with one. Compact pockets can reuse an existing legally sited bench cell and turn the bench toward its new paved standing side. Each court has a recorded join and a clear approach to each bench. The rest of the walk keeps its route and length. [Fitter and reservations](../../crates/worldgen/src/regional/neighborhood_park/pause_court.rs)

![Actual district plans and bench approaches for a neighborhood square and two pocket greens](../media/park-court-plans-v126.png)

Across seeds 42 and 13781, the survey found 15 new courts in occupied urban districts, including 13 on primary commons and two in pockets. Seven have paired benches. The focused regression compares the earlier paths, gates, parcels, crossings, road approaches, pavilions and planting. The fitter checks the managed plant envelopes before paving a court and reserves both the solid bench and its clear standing side. [Worldgen regression](..\..\crates\worldgen\tests\ecology\park_pause_courts.rs) · [Plan exporter](../../crates/worldgen/examples/park_court_plan.rs)

The park projection uses original green timber and cast-frame oak benches, a fine-grained stone texture, and selected brick or stone edging. Pavers connect to the signed sidewalk mouths. Both benches fit within one tile. The timber model measures 0.852 × 0.393 × 0.758 m and the civic model 0.928 × 0.471 × 0.825 m. Both seats sit 0.470 m above their feet. The two GLBs and the stone texture rebuilt byte for byte. [Bench recipe](../../tools/art_pipeline/build_park126_benches.py) · [Stone recipe](../../tools/art_pipeline/build_park_setts.py) · [Bevy projection](../../crates/bevy_client/src/assembly_view/tract/park_court.rs)

The earlier pocket-green work reserves driveway and crossing approaches and fits entire root and crown envelopes. The court pass uses the finished plants and their clearance. This follows the source-study order of placing structural geometry before applying planting masks. [Earlier pocket-green fit](pocket-greens-v110.md) · [Local landscape source study](../blender-pcg-study.md)

## Matched in-game walks

Each route starts from the public sidewalk, uses the park's existing gates, and takes the signed branch to a clear bench approach. The two pocket courts face opposite directions around their fitted birches. Camera and crop bounds match within each pair.

| Site | v125 | v126 |
| --- | --- | --- |
| Seed 42 neighborhood square, 3 × 2 m | ![The original lawn beside the square walk](../media/park-court-primary-42-v125.jpg) | ![Two cast-frame benches on the new side pad](../media/park-court-primary-42-v126.jpg) |
| Seed 42 pocket green, 2 × 2 m | ![Original bench beside the pocket path](../media/park-court-pocket-42-v125.jpg) | ![Green timber bench facing its paved standing area](../media/park-court-pocket-42-v126.jpg) |
| Seed 13781 pocket green, 2 × 2 m | ![Original pocket bench near the birch](../media/park-court-pocket-13781-v125.jpg) | ![The rotated bench and its new paving beside the same birch](../media/park-court-pocket-13781-v126.jpg) |

The three pairs match all 65 steps, route events and terminal save bytes after replacing the generator version. Eleven steps move from grass to paving. Every changed PCM sample falls within one of those eleven footstep buffers. The six completed runs report the docked RTX 4090 on DX12, peak temperature 38.48 °C, and zero new hardware or display alerts. Formatting, the focused Worldgen test, and strict workspace Clippy passed.
