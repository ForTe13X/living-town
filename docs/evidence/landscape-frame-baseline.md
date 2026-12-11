# Live landscape frame intervals, v208

The route profiler runs an ordinary saved itinerary in the live game window with variable time and the standard HUD. It waits for the initial streamed view and warms it for two wall-clock seconds. It records update intervals through the final signed stop, the positions of the five longest intervals, and the CPU time spent in updates that loaded or rebuilt stream meshes. The observation writes no images or audio. [Profiler](../../crates/bevy_client/src/site_observation.rs) · [Terrain and vegetation plan](../terrain-climate-plan.md)

Run the same itinerary and camera stops for every candidate, using fresh copies of the starting save. The observer writes `route-profile.json`, `observed-route.json`, and the terminal `route-save.json` to the output folder. It checks the terminal save by writing, restoring and serializing it again.

```powershell
sandbox.exe --region --resume --save start.json --kit survey --observe-route route.json --profile-route --capture local/verification/profile
```

## Recording-disabled baseline

The window was 1440 × 900 with a FIFO present mode request on the docked RTX 4090 using DirectX 12. These are wall intervals between game updates in the optimized development build. The stream CPU sample covers `stream_view`, which ends before outdoor vegetation assembly. GPU pass times and outdoor assembly need separate measurements. Each run finished all signed stops and restored its terminal save. All sampled updates were focused. Native run receipts (external artifact: `verification/landscape-frame-baseline/profile-summary.json`)

| Ordinary route | Signed steps | Update samples | p50 | p95 | p99 | Stream CPU p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Residential street, seed 42 | 37 | 619 | 16.61 ms | 18.71 ms | 20.88 ms | 4.62 ms |
| Mesic woodland, seed 42 | 58 | 853 | 16.65 ms | 17.49 ms | 18.00 ms | 3.49 ms |
| Lake descent, seed 731 | 95 | 1,075 | 16.68 ms | 17.40 ms | 17.71 ms | 5.46 ms |
| Pasture, seed 20261117 | 36 | 615 | 16.65 ms | 17.41 ms | 17.99 ms | 4.24 ms |

All four p95 results exceeded the existing 16.67 ms target by 0.73 to 2.04 ms. Preserve these route inputs as an initial comparison set for denser planting. Measure outdoor assembly separately and compare the same scenes at several camera scales before increasing render budgets.

The interval from stdout log creation to the renderer's adapter message ranged from 55.06 to 74.21 seconds. This is an approximate startup observation from host timestamps. In the earlier v207 CPU-only checks, regional construction took 63.13 seconds on seed 42 and 71.34 seconds on seed 731. The resume path still constructs the region before initializing the renderer. Time the v208 save read, region construction, and stream readiness individually to identify how much each stage contributes. [Startup path](../../crates/bevy_client/src/bin/sandbox.rs) · Seed 42 CPU receipt (external artifact: `verification/district-canopy-v207/verified-native/shaded-street-42/v207/cpu-proof.json`) · Seed 731 CPU receipt (external artifact: `verification/district-canopy-v207/verified-native/shaded-park-731/v207/cpu-proof.json`)

## Vegetation at the starting views

The census samples a 3 × 3 group of 24 m chunks around each signed start. Natural tiles count unoccupied forest, grass and sand. The low-cover counts come from the generator's owned ground-layer records. Measure projected canopy and ground coverage separately when comparing new asset sizes and levels of detail. Root and species census (external artifact: `verification/landscape-frame-baseline/landscape-counts.json`) · Census program (external artifact: `verification/landscape-frame-baseline/landscape-counts.rs`)

| Starting view | Natural tiles | v208 natural canopy roots | v208 additional district canopy roots | v208 low-cover roots |
| --- | ---: | ---: | ---: | ---: |
| Residential street | 2,708 | 0 | 15 | 1,761 |
| Mesic woodland | 5,184 | 178 | 0 | 3,152 |
| Upper lake bank | 5,184 | 0 | 0 | 3,675 |
| Pasture | 5,184 | 0 | 0 | 4,158 |

The three natural sites matched v206's canopy and low-cover counts in these windows. The residential window added 15 district tree roots and had 168 fewer low-cover roots. The counts establish a repeatable baseline for natural canopy expansion and denser understory.

Whitespace checks, warning-denying workspace Clippy, and the focused CLI and percentile tests passed.
