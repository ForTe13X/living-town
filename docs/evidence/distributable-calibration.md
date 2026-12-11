# Reproducing the installed town at player scale

The research reference is the local Windows distribution of Project Zomboid 42.22.2. The original game supplies observations. The Rust project supplies generated places, new meshes, materials, saves and gameplay. A comparison names the game build, scenario, seed or address, player position, observation method and unit. Use the measurements below to decide what to change next.

[Installed game and Bevy, paired native views](../../local/evidence/streetscape45/distributable-vs-bevy.jpg) · [Four generated streets at player scale](street-parking.jpg) · [48-second Bevy walkthrough with game audio](../../local/evidence/streetscape45/generated-streets-v46.mp4)

## Where the buildings come from

The shipped map contains compiled cell headers with room boundaries and associations between rooms and buildings. Multiple rooms, including rooms on different levels, can belong to one building. Room labels can describe more than one use at an address. A shop with bedrooms counts in both the retail and sleeping-property groups. Grade-only surveys use rooms at ground level. The native parcel geometry is a measurement of the finished map. It does not establish that the installed game generated those footprints at runtime. [Room and building inventory](../../tools/building_inventory.py) · [Frontage neighborhood methodology](../FRONTAGE_ZONING_V45.md)

The Bevy generator starts with a settlement and roads, selects contiguous stretches for housing, retail and employment, then admits buildings and shared open courts against the actual street. A shop can have one storey with sales and stock rooms, or a separate dwelling upstairs. Buildings retain a door, floor cells, fixtures and movement rules. The renderer consumes those same room and street decisions. Changing the assets can preserve the footprint, door position, aisle and usable area. [District generation](../../crates/worldgen/src/regional/zoning.rs) · [Single-storey shop planning](../../crates/worldgen/src/district/street_shop.rs)

### Housing and retail on perpendicular streets

Generator 46 adds compact houses on selected side streets and fits some existing shops with a dedicated ground floor. On three new held-out towns, the median sleeping property had 21, 19 and 18 other sleeping properties within 100 squares, up from 14, 15 and 13 in v45. The reference median is 19. The median shop had two neighboring shops in all nine tested towns, matching the installed-map median. Sleeping properties near retail remain overrepresented at 9, 12 and 11 on those held-out towns, against five in the original. All 41,064 earlier addresses sampled across the nine town windows and their halos kept their door and primary use. [Distribution, segmentation, admission and full results](../FRONTAGE_DEPTH_V46.md)

Two fixed-clock walks on the same side street checked both door orientations. The west-facing cottage had briefly lost its roof and walls for 35 outdoor frames. The corrected renderer keeps the one-storey shell visible until the player enters the furnished living room at frame 87. The east-facing walk keeps the neighboring shell on the return route. Replaying the same inputs preserved both movement trails and world observations. [Matched exterior and interior frames](cottage-approach-cutaway.jpg) · [West-facing native replay](../../local/evidence/side-street-cottages-v46/shell-fix/west-facing/walk.mp4) · [East-facing native replay](../../local/evidence/side-street-cottages-v46/shell-fix/east-facing/walk.mp4)

## Street and vehicle evidence

The original map contains 9,686 ground-level rectangles labeled as parking stalls. Of the 7,659 with an empty zone name, 5,707 measure three by five squares in either orientation, or 74.5%. Longer rectangles can represent a row. The proximity survey excludes traffic-jam names and compares property centres with zone-rectangle centres in a 48-square radius. One rectangle can serve more than one building. [Reproducible survey and native visit driver](../../tools/capture/reference_parking.py)

| Named ground-floor use | Properties | Properties with a nearby zone | Median rectangles within 48 squares |
|---|---:|---:|---:|
| Sleeping | 2,858 | 2,500 | 6 |
| Grocery and convenience | 103 | 95 | 7 |
| Retail | 391 | 345 | 5 |
| Industry | 95 | 88 | 5 |
| Hospital | 20 | 15 | 3 |
| Bank | 14 | 13 | 9.5 |
| Cinema | 7 | 7 | 4 |
| Lodging | 19 | 18 | 3 |

Three installed-game walks used ordinary player movement, in-game screenshots and native mixer capture. Scanning the square around two successive player positions found three distinct vehicles at the grocery, five by the industrial property, and one by the lodging site. The grocery sample included a compact, a taxi and a station wagon. The industrial sample included a company pickup van. The sample establishes that empty bays and different body types coexist. Occupancy weights in the generator are adjustable until a larger matched sample is available. [Grocery walk](../../local/reference/runs/parking45-grocery-944c4161/walk.mp4) · [Industrial walk](../../local/reference/runs/parking45-industry-02d9e964/walk.mp4) · [Lodging walk](../../local/reference/runs/parking45-lodging-aba72fa2/walk.mp4)

The inspected `projectzomboid.jar` has SHA-256 `3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287`. Private disassembly of `zombie.iso.IsoChunk` identifies rectangular vehicle-zone placement, direction, type-dependent spawn rate and a position check. The installed `VehicleScript.Loaded` multiplies the script extents by model scale. At the scale of 1.82, the sedan's horizontal extents are about 1.62 by 4.74 and the van's are 1.70 by 4.24. The Rust collision mask uses the half-extents rounded to centimetres, a small pedestrian clearance and a repeatable sub-tile offset. The physical replicas cover static parked vehicles on a tile movement graph. Native rigid-body driving, damage, towing and arbitrary-angle collisions are open work. [Parking rules](../../crates/worldgen/src/regional/parking.rs) · [Footprint and compatibility tests](..\..\crates\worldgen\tests\transport\regional_parking.rs)

A second native industrial run followed the aisle farther and turned toward the nearest vehicle. It observed six distinct vehicles and shows the frontage, glazing, marked bays and wheel stops in a single player view. [Second industrial walk](../../local/reference/runs/parking45-industry-781d5e7c/walk.mp4)

The Bevy streets use measured three-by-five bays, open vehicle aisles, connected curb entries and occasional concrete wheel stops. Real site dimensions decide whether two banks, an end row, parallel spaces, a private driveway or no parking fits at all. The bodies have independently constructed panels, glazing, wheel arches, mirrors, wheel rims, trim, lamps and enamel weathering. The four silhouettes are a sedan, cargo van, station wagon and compact. Selected taxis add a roof sign and livery. [Yard fitting](../../crates/worldgen/src/regional/parking/yard.rs) · [Original vehicle mesh and texture generator](../../tools/art/build_street_vehicles.py)

### Driveway coverage in generated towns

The first pass fitted service sites and dedicated yards. That left ordinary homes with few nearby bays. The second pass tries a three-metre drive alongside each eligible house, rejects occupied or steep ground, and protects doors, other footpaths and the public street. Signed block caches preserve the layout as the player moves through the world. [Ordinary driveway fitting](../../crates/worldgen/src/regional/parking/driveways.rs)

The same four v45 500-by-500-metre town-centre windows and a 48-metre halo were measured before and after this change. The building set stayed fixed. The test counts a property once if any bay centre falls within the radius, regardless of occupancy. The installed-map study counts nearby zone-rectangle centres and uses named ground-floor rooms. The generated sleeping group includes mixed-use dwellings above grade. These differences limit direct interpretation of the percentage gap.

| Group | Four towns before driveways | Same four towns after driveways | Installed map |
|---|---:|---:|---:|
| Sleeping properties with nearby parking | 69 / 526 (13.1%) | 466 / 526 (88.6%) | 2,500 / 2,858 (87.5%) |
| Retail properties with nearby parking | 65 / 104 (62.5%) | 93 / 104 (89.4%) | 345 / 391 (88.2%) |

The v46 integration check found 127/144 sleeping properties and 18/20 retail properties near bays in the seed 83557 window. A fresh window at seed 58687 gave 93/108 and 26/27. Normal player steps reached parked bodies from the aisle and stopped at the collision footprint. The selected workplace checkpoints resisted the same movement after a cold restore.

The individual sleeping-property counts after fitting were 112/134, 116/129, 114/129 and 124/134 for seeds 83557, 21911, 28307 and 55. A different settlement tier, a rural road and a larger held-out sample remain useful controls. To reproduce the census and native player starts, run `cargo run --locked -p sandbox_world --example parking_courts -- local/parking-starts 83557 21911 28307 55`. [Census and normal movement probe](../../crates/sandbox_world/examples/parking_courts.rs)

## What an exact match means

| Output | Test | Present boundary |
|---|---|---|
| Simulation | Replay the same initial state, clock, RNG and ordered inputs. Record the first different event, field or float bit. | Historical Java-oracle tests cover named functions and short traces. New town generation and resident lives use independent rules. |
| Saves | Preserve a fixture, load it, perform one named operation, save, reload and compare bytes and decoded fields separately. | The sandbox can reopen its own versioned saves. Only explicitly verified original fields and records support a byte-compatibility claim. |
| Visuals | Record camera, zoom, pose, facing, clock and occlusion state. Compare matched surface, silhouette and circulation measurements. Compare pixels only when inputs and assets align. | Bank and cinema floor patches have numeric comparisons. Their geometry and replacement assets can produce different full frames. |
| Audio | Capture the native mixer and Bevy mixer with sample rates, start markers and fixed actions. Align event onsets and compare raw PCM when sources and mixing agree. | Captured mixer samples and the native Bevy walkthrough are available. The complete original game mix has no established sample-for-sample match. |

At the two lighting calibration sites, median encoded floor luminance on a 0–255 scale moved from 154.31 to 76.41 at the bank, against 77.74 in the installed game. At the cinema it moved from 91.27 to 52.73, against 53.51. A second bank patch is 71.63 against 93.10. The held-out patch matters when changing the lighting model again. [Lighting measurements and cold-save door walk](room-lighting.md) · [Six native Bevy exterior pairs](exterior-elevations.jpg)

Four fixed-clock v46 captures follow the player for 31 ordinary steps each through housing, retail, industry and lodging. The combined video contains all 724 decoded source frames at 1440 × 900 and 15 fps, and the same 1,158,400 mono PCM samples as its four Bevy takes. This comparison verifies assembly of the Bevy film. [Frame and PCM verification](../../local/evidence/streetscape45/generated-streets-v46-verification.json)

The operating-curtain study covers the same open, drawn and reopened states in both games. A generated household's curtain state survived cold reload and returning it to its starting state restored the original sandbox save bytes in three houses. The working mill adds scale-checked head saws, planers and moving stock. The installed map establishes industrial stock and fixture vocabulary. The machine designs also draw on archival factory observations. [Curtain interaction and luminance](curtain-interaction.md) · [Industrial equipment sources and operation](woodworking-machines.md)

The current historical verifier passes all 48,241 Java-derived comparison vectors with zero mismatches and detects the deliberate corruption control. That count belongs to the named cases in the report. The component results and the full-game fidelity targets are tracked separately. [Local verification report](../../local/reports/streetscape45-java-compat.json)

## Reproduce a comparison locally

From the repository root, inventory the installation, regenerate the independent models if desired, then generate ordinary player saves. The optional native capture requires the already-configured private reference runner and game settings. It writes only to the private evidence area.

```powershell
uv run tools/capture/reference_parking.py ../Project.Zomboid.v42.22.2 local/reports/parking.json
py -3 tools/art/build_street_vehicles.py
cargo run --locked -p sandbox_world --example parking_courts -- local/parking-starts 83557
cargo run --locked -p bevy_client --bin sandbox -- --resume --save local/parking-starts/83557-retail.json --kit survey --hide-hud --walkthrough 12 --record local/retail.mp4 --record-fps 15 --capture-fixed --capture local/retail-frames
```

The current client can reopen a v45 save by its stored generator version. Rebuilding player starts with the latest client selects the current generator. A replacement vehicle scene uses metres, +Z toward the grille, a ground-level origin and a stable paint-scene index. The simulation owns footprint and parking direction independently from the mesh.

## Implementation sequence

| Work package | First playable result | Acceptance evidence |
|---|---|---|
| Parcel and street generation | A player can walk a residential block, retail high street and industrial edge to neighboring operating premises. Land use controls the floor program, yards, parking, curb and frontage depth. | Hold out complete settlements. Count sleeping, civic, industrial and retail properties at 35, 70 and 100 squares. Check admission against grade, doors, pavement and adjoining parcels. Report medians and sample size per group. |
| Multi-storey facilities | Fit a bank with a public/private boundary, a cinema with seating and projection, a hotel with repeated rooms, and a hospital with distinct intake, treatment and inpatient routes. Rotate and vary the shell while keeping departments usable. | Trace an ordinary player and one staff member from public street to each reachable department. Check stairs, support, service access, separate entrances, sightlines and save/reload on every supported level. Compare against named reference properties. |
| Industrial supply chains | Connect a raw-material source, receiving bay, inventory buffer, machine, worker, output stock and actual retail or institutional consumer. Drive machinery, sound, stock motion and effects from process state. | Follow one batch from source to destination. Interrupt it with missing input, missing worker or full output, then restore the save and compare quantities, process stage, visuals and sound. |
| Commodities and residents | Distinguish stock items from scene props. Generate households and jobs with inventories, needs, schedules, travel and remembered interactions. Reuse the same item identity in storage, production, sale and consumption. | Observe one resident through home, commute, work, shopping and return. Record path failures, changes in ownership, next activity, catch-up after streaming and uninterrupted versus restored event order. |
| Asset and sensory quality | Replace generic surfaces by construction family. Author modular windows, sashes, curtains, roof drainage, equipment and commodities with physical scale, material maps, pivots and provenance. Bind animations, lighting, audio and VFX to observable state transitions. | Keep near/far and interior/exterior native frames, held-out sites and negative controls. Verify there are no floating frames, missing backs, visible seams at signed chunk boundaries or movement through the asset. |
| Exact-output fixtures | Add one source action at a time to the Java, map, save, frame and audio comparison suites. Keep independent game content replaceable. | Report exact counts, bytes, first divergence, environment and exclusions. Label perceptual matches separately. |

Use the Bevy client as the playable projection and the Rust world and simulation as the authority. The workspace pins its engine version in the client manifest. All shipped game evidence remains in the ignored local research area. [Bevy](https://bevy.org/) · [Client manifest](../../crates/bevy_client/Cargo.toml) · [Earlier simulation, save, audio and walkthrough evidence](working-neighborhoods.md)
