# Fields and forests

A useful walk starts on grass and looks across a field toward a stand of trees. Move uphill, turn along the edge, then enter the shade. Watch where blades become a continuous ground surface and where a clump of branches becomes a distant silhouette.

## Find a site

From the repository root, run the ordinary client with a separate save.

```sh
cargo run --locked --release -p bevy_client --bin sandbox -- --region --world-version 300 --geology-v3 --visit woodland-edge --seed 573114 --kit survey --day-of-year 167 --hour 9 --weather clear --camera-mode archviz --camera-distance 0 --eye-height 1.8 --fov 64 --camera-pitch -6 --save local/edge-573114.json
```

The outdoor walking camera accepts a distance of 0 to 8 metres. Zero puts the lens at the player. Omit the option to follow from 2.8 m. Vehicle cameras keep their own clearance. A larger field of view shows more of the neighboring stand.

| Site | Useful observation |
| --- | --- |
| `woodland-edge` | Walk from the field toward the woodland and compare the same slope from above. |
| `meadow` | Inspect flowering patches, cut grass near paths, wind and seasonal color. |
| `woodland` | Walk among trunks. Check the silhouette and shade when the camera passes a low branch. |
| `conifer-forest` | Compare pine, spruce and fir boughs where the geology supports them. |

For another terrain family use `--world-version 400` or `--classic-atlas` in place of `--world-version 300 --geology-v3`. Site discovery can fail when the required habitat is absent. At a woodland edge the visitor samples rays from pasture toward woodland, rejects steep approaches and checks the actual ground around the start. The search does not plant trees, flatten a slope or move a road.

After a recorded walk, `world-observation.json` includes the local weather and settled snow depth in metres under `arrival.outdoors` and `later.outdoors` for outdoor samples. A cold front can produce snow in the air that melts on warm ground.

## Check a change

Give the verifier a crate and a test name or module. It runs overlapping filters once per crate and reports a missing match even if another filter selected real tests. Each package writes a fresh `focus.<package>.lib.log` in the output directory. Use `--out-dir` to retain separate runs.

Standalone world tests enable `legacy-worldgen` to match the game. The verifier and workspace QA compile the generator at optimization level 2 with debug assertions and overflow checks. All selections share that test profile and omit debug symbols for the world and simulation libraries. Focused client tests also skip renderer optimization. Use the release client for frame timings.

```sh
python -B tools/sl_pipeline.py verify --focus bevy_client::assembly_view::canopy:: bevy_client::assembly_view::outdoors::swath bevy_client::assembly_view::distant_lod:: bevy_client::assembly_view::substrate::tests
```

If a GPU is available, exercise the shared ground, rock and canopy functions with the same floating origins as the CPU checks. The test needs a compute adapter and runs without a window.

```sh
python -B tools/sl_pipeline.py verify --focus bevy_client::meadow_gpu_tracks_habitat_and_rebasing --include-ignored
```

To rebuild just the green and snowy conifer materials, choose a scratch destination. The two variants share the cutout threshold, mip generation and batch encoder. Compare the silhouettes in the game at all three detail levels. The preview shows the source before compression.

```sh
python -B tools/art_pipeline/build_alpine_conifer_spray_v37.py --output local/needles --qa-png local/needles/preview.png
```

Rebuild only the birch spray from the same recipe used by the full compiler. The colour, normal and surface maps go to `kits/vegetation` below the chosen asset root. Check the central stem against the twig in side views and against the sky. Sprays that look dense in isolation can still leave a gap at the branch.

```sh
python -B tools/art_pipeline/compile_assets.py --birch-only --assets local/birch/assets
```

## Measure the walk

A timed walk needs no itinerary. Use a fresh capture directory for each trial and leave the window focused. The wall clock includes CPU scheduling and presentation. Record other workloads on the workstation. For a controlled comparison, use the same client build, seed, date, visit, weather, presentation mode, camera and window size.

```sh
cargo run --locked --release -p bevy_client --bin sandbox -- --region --world-version 300 --geology-v3 --visit woodland-edge --seed 573114 --kit survey --day-of-year 167 --hour 9 --weather clear --camera-mode archviz --camera-distance 0 --eye-height 1.8 --fov 64 --camera-pitch -6 --walkthrough 15 --profile-route --capture local/edge-timing --save local/edge-timing-start.json
python tools/vegetation_model.py local/edge-timing --fps 60
python tools/vegetation_model.py local/edge-timing --grass 1.5 --trees 2 --population 10000000 --area-km2 15 --json
```

In the JSON stand estimate, `unbroken_woodland` uses the root density
recorded by that client. It assumes suitable forest on every tile. Roads,
buildings, water and habitat checks can reduce the count. At one potential
stem per 25 m² and 222 eligible draws out of 256, a continuous 15 km² forest
averages about 520,300 roots before exclusions. Ten million trees would
need about 288 km² at that density. The `target_stems_per_outer_cell`
figure distributes the requested population uniformly. The distant mesh
uses coverage weights including regeneration. These weights do not count
spawned trunks. Older captures omit the woodland comparison.

The profile uses a live window, defaults to `AutoNoVsync`, warms the streamed view and checks that the final save round-trips exactly. It writes `route-profile.json`, `route-save.json` and `walkthrough.json`. Check `cardinalSteps` and `signedTrail` before using the time as walking evidence. A time limit alone cannot prove movement.

For repeated timings, first turn a completed walk into a short itinerary. Keep both runs on the same itinerary. A slow frame can cost the timed walk its final step. The itinerary pauses at its stops, which changes how much of the run is spent standing still.

```sh
python tools/vegetation_model.py local/edge-timing --write-route local/edge-route.json
```

Repeat the game command with `--observe-route local/edge-route.json` in place of `--walkthrough 15`. Give each run a fresh capture folder and save path. The game writes `observed-route.json`. Reject an inconsistent pair before reading the timings.

```sh
python tools/vegetation_model.py local/edge-a local/edge-b --same-walk
```

The export keeps turns, reversals and both sides of floor changes. The first stop must match the player. The walker still has to find a legal path and can encounter a blocked door or another resident. The check compares generator, seed and **every** recorded square and floor, including those between stops. Match the camera, weather, clock, worker count and presentation settings separately. Change only the variable under test. For photographs and video use a separate run without `--profile-route` because readback, fixed capture timing and encoding would change the measurement.

## Read the result

- `main_first` measures wall time between consecutive starts of the main schedule. The median and 95th percentile use all intervals. Headroom is the budget minus the 95th percentile. The focused line counts intervals above the budget when the window was focused at both boundaries. An interval exactly at the budget is on time.
- Compare runs with the same clock. Older `bevy_time_real` reports used Bevy's real-time delta, which can arrive from the render thread. New reports retain that distribution separately in `time_real_delta_us`. The worker counts come from the running pools.
- The terrain breakdown groups focused intervals by the queue remaining after the measured update. A busy queue includes work awaiting submission, jobs in flight and completed tiles awaiting upload. An incomplete survey is unknown. Check the number of observations in each group. A long interval with outstanding tiles does not establish which work caused the delay.
- The client samples vegetation every 250 ms. Each peak comes from one simultaneous sample. The largest geometry and storage samples can occur on different frames. Trees share meshes. An extra tree costs geometry work but may reuse all of its bark and foliage storage.
- The last terrain sample separates tiles waiting for a worker (`queued_tiles`) from jobs running or waiting for upload (`pending_tiles`). Both counts include the horizon. Each raw sample also reports how many horizon sectors are resident (`horizon_sectors`). `first_idle_frame` is the first sampled frame with both counts at zero. Movement can start another batch. Older captures only count submitted work, so a small pending count can hide a large backlog.
- New recordings also check the terrain queue every frame. The clock starts on the first frame after the view becomes ready. `first_idle_s` records the first empty queue. `final_idle_s` marks the start of the uninterrupted idle period at the end and stays null if the last frame has work or lacks a queue reading. An interval belongs to the state observed at its start. Compare `busy_s` and `unknown_s` against `elapsed_s` in `terrain_timing`. These times exclude launch. The mesh counts still come from the slower census.
- `ViewVisibility` is visibility to any Bevy view before GPU culling. Triangles count mesh instances. Shading depends on screen coverage, cutouts, overlap, shadow passes and other geometry. GPU pass timings are in microseconds when the adapter provides them. Some passes overlap.
- At the end of a profiled walk the client projects the last 3D view once, after timing stops. The JSON field `end_view` includes the physical viewport, analysis time and per-layer counters. `projected_end_view` applies your density factors to those same triangles. Older captures omit this measurement. If any mesh lacks readable positions or indices, the model reports the missing count and withholds the total.
- A triangle contributes its area clipped to the viewport before wind, face culling, depth tests or alpha cutout. Overlaps count repeatedly. Front and back totals use projected winding and include any explicit reversed faces. A subpixel triangle covers less than one square pixel and can still hit a sample. Compare these figures with measured GPU passes at the same view and resolution. They do not count fragment invocations.
- In JSON, `stage_us` records wall time between schedule boundaries. `slowest_frames` pairs the five longest intervals with their stages, storeys and terrain backlog. Each zero-based `interval_index` counts all intervals, including unfocused ones. The focused time and backlog arrays stay in capture order. The `after_hud_us` checkpoints overlap one another and the post-update total. Never add them to estimate a frame.
- The grass multiplier scales blade geometry. The tree multiplier scales the number of individual trees at the observed mix of detail levels. Existing distant tiles and other plant cards stay fixed. The stand model asks a separate question about representing a specified population over an area. Neither calculation extrapolates FPS.

See the [measurements and limits](evidence/vegetation.md) and [model source](../tools/vegetation_model.py).
