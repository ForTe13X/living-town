# County roads fitted to lake grades, v209

Ordinary dry sections of the retained county network can now climb through the lake apron. The generator first samples the complete signed road axis and protects crossings, drainage, junctions, and developed approaches. It limits the longitudinal profile in both directions from those controls, then caches the result by the retained endpoints. The game uses the existing half-metre terrain surface for the graded pavement, adjoining soil, actor contact, and pointer picking. [County fit](../../crates/worldgen/src/regional/surface_height/county.rs) · [Shared surface](../../crates/worldgen/src/regional/surface_height.rs)

The first fitter uses a 5% longitudinal cap suitable for the playable scale. Terrain height follows the existing lake datum. IDOT distinguishes level, rolling, and rugged terrain and bases vertical alignment on the road type and surrounding terrain. The game's finer survey uses those relationships as the basis for the fitted county runs. [IDOT vertical alignment](https://idot.illinois.gov/content/dam/soi/en/web/idot/documents/doing-business/manuals-split/local-roads-and-streets/chapter-30.pdf#page=4)

Asphalt, shoulder gravel, and center paint follow the same triangle grid on sloped tiles. The center stripe keeps its original 6 mm separation from the pavement. The projection retains the ordinary flat road mesh where its sampled heights are zero. [Road projection](../../crates/bevy_client/src/assembly_view/county_edges.rs) · Signed stripe geometry test (external artifact: `verification/coastal-county-v209-paint-proof/paint-proof.txt`)

## Grade and access checks

Each route follows a dry county road found by sampling the ordinary generator. Both routes climbed 3.60 m over about 72 m at a maximum sampled longitudinal grade of 5%. The v208 controls had the same signed roads at the flat datum. The CPU movement and drive checks used 73 signed steps on seed 731 and 72 on seed 20261117. The checks matched 784 shared half-metre seam vertices and verified 96 sampled pool points at lake level. [Measured road profiles](../../local/verification/coastal-road-grade-v209/measured-county-road-grades.png)

## Chunk fit workload

The fitter reuses the tile resolved by the county ownership check when evaluating its cross-section and applying the fit. This replaces a second tile composition at those locations. In the two sampled neighborhoods, 189,873 half-metre heights and their chunk grade flags matched byte for byte before and after this change. Terrain comparison program (external artifact: `verification/coastal-road-grade-v209/compare-county-terrain.rs`) · [Hash receipt](../../local/verification/coastal-road-grade-v209/height-comparison.json)

| Seed | Chunks | Cold-query p95 before | Cold-query p95 after | Largest cold query before | Largest cold query after |
| --- | ---: | ---: | ---: | ---: | ---: |
| 731 | 44 | 3.57 ms | 3.38 ms | 19.33 ms | 15.31 ms |
| 20261117 | 35 | 2.62 ms | 3.38 ms | 10.54 ms | 9.51 ms |

These matched development-build sweeps time the first CPU query for each chunk, with the adjacent-chunk cache filling during the sweep. The results show shorter worst queries in both windows and mixed changes at p95. The separately sampled v208 road windows had smaller cold peaks of 3.27 ms and 2.67 ms. Initial county profile preparation adds work on first contact, before the axis is cached. The existing chunk cache returned warm queried surfaces around 0.10 µs median in the v208–v209 road-window sweeps. Seed 731 paired fit (external artifact: `verification/coastal-road-grade-v209-native/county-fit-cpu-731.json`) · Seed 20261117 paired fit (external artifact: `verification/coastal-road-grade-v209-native/county-fit-cpu-20261117.json`)

## Native walks

Both matching v208–v209 walks used the docked RTX 4090 on DirectX 12. Signed routes, stop arrivals, terminal saves apart from the generator version, and decoded PCM audio matched in both pairs. The seed 731 walk used the optimized build. Seed 20261117 was recorded before the lookup optimization. The half-metre output comparison covers its recorded road neighborhood. The two v209 walks make a 550-frame, 36.67-second reel. [Matched in-game views](../../local/verification/coastal-road-grade-v209/matched-county-road-grades.png) · Gameplay recording (external artifact: `verification/coastal-road-grade-v209/graded-county-road-gameplay.mp4`) · [Native checks](../../local/verification/coastal-road-grade-v209/native-checks.json)

All five Bevy county mesh tests and three worldgen surface-height tests passed. Workspace formatting and warning-denying Clippy passed on the optimized build.
