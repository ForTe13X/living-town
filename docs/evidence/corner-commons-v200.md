# Corner commons and their two sidewalks

Generator v200 fits a small public space where two sides of an ordinary street block have unused yard ground. Both entrances have to meet two existing rows of accessible public sidewalk. The fitter checks the full parcel, the sidewalk approaches, and each fixture. Existing buildings, door approaches, drives, receiving and parking surfaces, protected gardens and verges, and prior collision fixtures keep their ground. The selected footprint admits at most one metre of grade variation across the parcel and its sidewalk contacts. [Corner fitter](../../crates/worldgen/src/regional/corner_commons.rs)

The plan provides a two-metre-wide connection with a paved seating recess, a standing space in front of the bench, a lawn, a planted band and one tree. Four mirrors and eight tested width and depth combinations resolve to the block's actual geometry. The tree's 1.5 m crown radius must fit within the parcel. The trunk and bench take their collision footprints from the same cells the renderer uses. [Signed plans](../../local/verification/corner-commons/signed-corner-plans.png) · [Chunk and direct-query regression](..\..\crates\worldgen\tests\regional\corner_commons.rs)

Original running-bond fired clay uses a 1.60 m PBR repeat, 100 × 200 mm setts and 6.5 mm joints. The sides have flush trim along the lawn and planting. The path meets both sidewalks at their surface height. The metro case uses a birch and a cast-leg civic bench. The town case uses an oak, rounded shrub forms, and a compact timber bench. Lawn and bark mulch follow separate signed surfaces. Layered beds use the existing authored plant groups. Natural ground cover and stems yield to the fitted landscape. [Clay surface recipe](../../tools/art_pipeline/build_corner_clay_setts.py) · [Landscape projection](../../crates/bevy_client/src/assembly_view/corner_commons.rs)

Chicago's PopCourts uses a vacant corner as an outdoor gathering place, and Prairie District Park puts a paved seating space between separate parts of a former vacant lot. The local procedural-planting study applies the same idea of choosing signed parent plants before filling the lower layer. [PopCourts](https://www.asla.org/awards-events-main-landing/honors-awards/pro-student-awards/2023-professional-awards/8060) · [Prairie District Park](https://commercial.unilock.com/projects/parks/prairie-district-park/) · [Local planting study](../blender-pcg-study.md)

## Native walks

| Ordinary site | Bench cell | Matched sidewalk steps | Steps through the new space |
| --- | --- | ---: | ---: |
| Bauhaus metro, seed 42 | `(63070, −212454)` | 18 | 11 |
| Arts and Crafts town, seed 731 | `(16710, 9653)` | 19 | 11 |

Both native sidewalk walks reproduce the v199 signed route and decoded game audio exactly. Their input and terminal save files match byte for byte after replacing the generator number. Each new route starts on one public sidewalk, reaches the bench approach, and returns to the street at the second sidewalk. Both crossings replay 11 paved steps. The final captures use the docked RTX 4090 through DirectX 12. [Native comparison](../../local/verification/corner-commons/corner-commons-before-and-after.png) · [Gameplay](../../local/verification/corner-commons/corner-commons-gameplay-playback.mp4) · [Replay receipts](../../local/verification/corner-commons/native-checks.json)

Two focused fit tests exercise all four mirrors and reject occupied or steep approaches. A separate regional integration test checks both versions and both ordinary sites. It compares concurrent chunk queries and direct tile reads across the signed parcel, checks the tree and bench blockers, and matches the original entrance tiles. Workspace formatting and strict all-target Clippy passed. [Regional integration test](..\..\crates\worldgen\tests\regional\corner_commons.rs)
