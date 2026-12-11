# A day in the generated region

A regional seed supplies the street, the building on it, the route to its rooms and the people working there. The usual Sandbox command starts outdoors. Regional site visits search that same world and start the player at a usable address. The outpost visit opens the roadside expedition. You can walk out of any visit and keep exploring.

```powershell
.\tools\dev.ps1 -Action Sandbox -Seed 97 -Visit park
.\tools\dev.ps1 -Action Sandbox -Seed 97 -Visit hospital
.\tools\dev.ps1 -Action Sandbox -Seed 191 -Visit textile-mill
.\tools\dev.ps1 -Action Sandbox -Seed 731 -Visit wetland -Kit survey
```

Walk with **WASD**, operate a door with **E**, and use **PgUp** or **PgDn** at a landing. **I** inspects stock, **T** takes an item, **R** returns it and **G** offers food to a neighbor. **F5** saves. Run the same seed with **-Resume** to return. Add **-Observe** to a fresh visit to capture arrival, twelve further simulation ticks and the result of restoring the serialized world.

The film follows real shifts at a loom, a wood-products plant and a food processor, then visits the hospital, park and wildlife. Its eight shots use the ordinary native renderer at 1,440 × 900 and 30 fps. [Watch *Working Ground* on this workstation](../../local/evidence/universal-pcg/film-v42/working-ground.mp4) · [Decoded stream information](../../local/evidence/universal-pcg/film-v42/ffprobe.json)

![A wooded edge, a textile mill, an Art Deco shop and an occupied hospital ward.](inhabited-region.jpg)

## From the park to a kitchen

The neighborhood generator selects common land inside occupied blocks and fits a village green, formal garden or neighborhood square to its existing street approaches. Five seeds, including both unsigned 64-bit endpoints, produced 75 parks with 208 links to doors in the surrounding blocks. Sites ranged from 120 to 1,035 m². The builder fitted 367 benches and 54 open shelters with room for four piers. [Park census](../../local/evidence/universal-pcg/park-sample.csv)

In seed 97 the player walked 34 grid steps from a park, through two doors, to a household kitchen. They took an apple, saved and restarted. Eight more steps brought them within reach of Yuri Ross, who accepted the apple while hungry. The v42 release reopened this v41 save in the same living room with an empty pocket and one meal recorded for Yuri. [Restored player view](../../local/evidence/universal-pcg/v42/after-park-meal/01-arrival.png) The linked receipts include the keyboard inputs, saved positions and inventory before and after. [Walk to the kitchen](../../local/evidence/world-ecology/park-walk/live97/receipt.json) · [Sharing the apple](../../local/evidence/world-ecology/park-walk/meal97/receipt.json) · [Native field film from the park and habitat survey](../../local/evidence/universal-pcg/film/survival-lab-field-notes.mp4)

## From a service plot to a patient room

Town and city tiers reserve a seeded share of their service plots for hospitals. Width, depth, front, handedness and the location of the cross partition come from the plot. The original frontage connects a public stair and central passage to check-in, examination, nursing and storage. Upstairs are a nursing station and two private inpatient rooms. The region's housing budget counts permanent dwellings separately. Seed 42 and seed 97 each fitted five hospitals. Seed 731 fitted six.

The examination table, wheeled ward bed, reception desk and medical stock have distinct forms and uses. An aide carries a finite supply of bandages or antiseptic to a depleted counter. The ward nurse and a patient occupy different parts of the floor. From the corridor you can see the nursing station. Opening a bay and entering it reveals its patient and equipment. At one seed-97 address, the hall exposed three public containers. Entering the occupied bay exposed a fourth, its private shelf. Both kits reproduced the same observations. [Public and private fixture checks](../../local/evidence/universal-pcg/clinical/release-privacy.json) · [Hospital fitter](../../crates/worldgen/src/regional/hospital.rs) · [Street, stair, stock and save tests](..\..\crates\sandbox_world\tests\inhabitants\hospital.rs)

![In-game hospital reception, nursing corridor and occupied ward in the two visual kits.](regional-hospital.jpg)

## Industry, housing and hotel work

The region fits industrial yards, multi-building estates, loading aprons and raised work platforms alongside its residential and service programs. Sector plans place machine footprints and operator positions in the grade hall. Textile mills fit looms and winders, wood-products plants fit head saws and planers, and food processors fit kettles and a filling line. A worker needs an accessible working side. Crates, machinery and walls occupy actual floor cells. Site visits can find a sector by name or the nearest factory of any sector.

Five region pairs preserved all 607 industrial site addresses, footprints and loading doors from v41. Of these works, 44 fitted a textile layout, 25 a wood-products layout and 177 a food-processing layout. All 738 machine operating positions had a walkable route. [Factory census](../../local/evidence/universal-pcg/factories-census.json) · [Five-world access and collision test](..\..\crates\worldgen\tests\regional\factories.rs) · [Operator, stock transfer and restore test](..\..\crates\sandbox_world\tests\stock\factories.rs)

Shops, homes, industrial premises, civic buildings and lodgings share fixture stock and resident routines. Shelf and counter uses depend on the room and its access. A public hotel restaurant can have a cook and supplies while an upper guest floor retains its own privacy. Detached homes and apartments use the same rules for pantries. The detailed simulation advances the occupied site in 650 ms ticks. The save retains fractional time, stock changes and resident progress. Cross-town production chains and treatment outcomes are outside the measured behaviors.

The regional survey used seven seeds, including zero and the largest unsigned 64-bit seed. It ran fourteen building selectors per seed. The 91 regional sessions and seven roadside outpost sessions covered 88 distinct seeded addresses, 14 item kinds and 4,257 fitted containers counted across all visits. The sampled plans included a cellar and levels up to +15. Each session checked stock accounting and compared saved and restored simulation progress. [Machine-readable domain survey](../../local/evidence/universal-pcg/v42/final-domains.json) · [Runnable audit](../../crates/sandbox_world/examples/inhabited_worlds.rs)

A separate release run opened 23 native sessions and decoded 46 frames at 1,440 × 900. Returning to the same home, hospital and wetland with the other kit produced identical arrival and later simulation state. Launching the textile mill through the PowerShell entry point reproduced the release observation. [Native matrix and executable digest](../../local/evidence/universal-pcg/release/native.json) · [PowerShell launch result](../../local/evidence/observe-textile-mill-191-survey/world-observation.json)

The complete workspace run passed 339 tests across 60 suites, with eight tests marked ignored. After refining distant foliage, the client suite ran again and passed all 107 active tests. SHA-256 comparison verified the other 59 test executables were byte-identical to the passing run. Formatting, strict all-target Clippy, documentation tests and the ten district-inventory example tests passed. [Workspace run](../../local/reports/verified-workspace-facilities-release/results.json) · [Final binary comparison and checks](../../local/reports/verified-workspace-facilities-delivery/results.json)

## Three design schools at street and furnishing scale

Districts and tracts establish a local design school. Each address resolves it without depending on the camera or kit. Arts and Crafts uses framed wood, joinery and open display shelves. Art Deco repeats stepped profiles and metallic bands across the entrance and furniture. Bauhaus uses flat planes, tubular steel and cantilevered supports. The two visual kits change the materials while preserving the seeded school and simulation. Twelve in-game visits supplied 24 full-resolution frames. The illustration pairs street and interior views in the Survey kit. [Coastal comparison](../../local/evidence/design-schools/design-schools-coastal.png) · [Addresses, crops and source frames](../../local/evidence/design-schools/capture-index.json)

![Three seeded addresses, their street entrances and the chairs, tables and merchandise displays inside.](regional-design-schools.jpg)

The design references include Arts and Crafts domestic interiors, Paul Frankl's *Skyscraper* bookcase and tubular furniture in the Bauhaus collection. The geometry in the sandbox is original. [Victoria and Albert Museum](https://www.vam.ac.uk/articles/arts-and-crafts-design-for-the-home) · [High Museum of Art](https://high.org/collection/skyscraper-bookcase/) · [Bauhaus Dessau Foundation](https://bauhaus-dessau.de/en/events/out-of-the-display-case-september/)

## Habitat and motion

Ground cover reads the finished tile and its surroundings. Fescue, flowers, fern and reeds favor different meadow, wooded and wet conditions. Oak and birch cluster in seeded stands, with open verges around roads and structures. Trunk positions stay fixed when the renderer changes levels of detail. Near the camera, branched crowns carry the generated leaf texture and move in the wind. Paths, planted fields and occupied tiles keep their uses. Hares hop, grouse move through cover and mallards paddle along bounded water routes. Body poses, footsteps and wakes follow movement. Seed, world tick and absolute tile ownership keep an animal continuous across chunk boundaries. [Habitat generator](../../crates/worldgen/src/ecology.rs) · [Chunk continuity tests](../../crates/worldgen/tests/ecology.rs)

On foot in seed 42, a walk across two chunk boundaries kept the same oak at (51671, −229689). The near oak uses 772 triangles, the middle-distance model 256 and the far model 114. All three use the same leaf texture. At the first position the lower body is partly behind foliage, while the head and jacket remain visible. [Matched captures and tree address](../../local/evidence/world-ecology/canopy/zoom-final/receipt.json) · [Earlier and final distant crown](../../local/evidence/world-ecology/canopy/zoom-final/far-comparison.png)

![The same oak at three distances, with the player's view beneath each tree detail.](woodland-oak.jpg)

## What the purchased games taught us

| Observation from the installed binaries | Independent implementation and check |
| --- | --- |
| Project Zomboid's compiled `NaturePlants.validateSpawn` checks local eligibility, existing objects and a coordinate-dependent chance before placing vegetation. | Evaluate the completed terrain before seeding habitat. Reject paved, occupied and cultivated cells. Rebuild chunks in different orders and compare plants and animal tracks. |
| Project Zomboid's compiled item picker uses context to select container contents. RimWorld's compiled priority thinker checks higher-priority work first. | Generate finite supplies from room and fixture roles. Residents choose between eating, carrying stock and ordinary work. Check transfers and saved state after taking, returning or sharing goods. [Market study](neighborhood-market.md) |
| RimWorld's compiled cell-index helper maps planar positions to row-major storage. | A resident floor plan uses dense indexed neighbors when economical and keeps sparse storage for loose plans. Identical clock steps produced 12,800 identical serialized states. Across twelve paired release measurements the median speedup was 1.95×. The workshop cost fell from 165.46 to 25.18 µs per tick. [Measurements](../../local/evidence/resident-grid/comparison.json) · [Mixed-floor replay](../../local/evidence/resident-grid/mixed-check.json) |

The original linen underwent one 2× Real-ESRGAN trial on the configured RTX 4090. At a 192 px footprint its RGB mean absolute error against direct reduction was 32.246, compared with 0.189 for the existing reduction. The final 512 px linen uses reduced contrast and anisotropic filtering. Across eight small commodity faces, adjacent-pixel luminance RMS went from 25.01 to 23.21. The committed materials and geometry run locally with either kit. [GPU trial](../../local/evidence/universal-pcg/comfy-linen/footprints.json) · [Native material comparison](../../local/evidence/design-schools/linen-comparison.png) · [Reproducible ComfyUI experiments](comfy-asset-pipeline.md)
