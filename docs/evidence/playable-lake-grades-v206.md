# Playable lake grades, v206

The natural lake apron now has a shared continuous surface. The generator fits a fractional grade from the atlas's full elevation, using the pool as zero. A gentle beach joins the pool plane. Relief reaches up to 6 m in this release and tapers back into the existing inland datum within 256 m of the generated bank. Atlas elevation, biome classification, and the saved signed map position still supply their existing world rules. [Lake outline and height fit](../../crates/worldgen/src/region/lakes.rs) · [Regional terrain surface](../../crates/worldgen/src/regional/surface_height.rs)

Final road, bridge, paved, field and floor tiles reserve their existing grade. The slope fitter pins an extra three metres around these controls and bounds the rise into neighboring natural land. All wet/land boundary vertices meet the same pool plane. Prepared grade controls are reused as adjacent chunks arrive. Ancillary state stays in a bounded generation cache. The height field uses a half-metre mesh and shared diagonals. Placement and pointer picking use the same triangles, including when the camera's signed render origin moves. [Mesh and normals](..\..\crates\bevy_client\src\assembly_view\mod.rs) · [Actor and click projection](../../crates/bevy_client/src/bin/sandbox.rs)

Dry grass and natural-ground patches shade against the new slope normals. Native tree trunks, low plant roots and land animals keep contact at their rendered positions. Mallards and wakes stay at lake level. [Ground materials](../../crates/bevy_client/src/assembly_view/substrate.rs) · [Habitat placement](../../crates/bevy_client/src/assembly_view/outdoors.rs) · [Canopy anchoring](../../crates/bevy_client/src/assembly_view/canopy.rs)

This is the first grade-aware landscape surface. The 6 m limit keeps the transition to the current flat foundation and road datum walkable. Larger profiles need graded roads and parcel platforms to share a continuous surface. Illinois's coast ranges from low lake plains to moraine bluffs and wooded ravines. That gives the next terrain and vegetation work several distinct landforms with their own substrate, drainage, and planting conditions. [Illinois Natural History Survey bluff coast](https://beaches.inhs.illinois.edu/561-2/) · [Illinois Coastal Management Program](https://dnr.illinois.gov/content/dam/soi/en/web/dnr/cmp/documents/program/icmppd.pdf#page=17)

## Terrain cost and reproducibility

Two adjacent-chunk sweeps compared the first v206 fitter, which sampled the whole local halo for each chunk, with the final fitter that reuses prepared source chunks. The optimized profiles produced byte-identical heights at all 340,942 sampled half-metre vertices. The existing chunk cache returned completed surfaces at a median of 0.2–0.3 μs in the two sweeps.

| Seed | Chunks with relief | Median fit before | Median fit after | p95 after |
| --- | ---: | ---: | ---: | ---: |
| 731 | 50 | 7.75 ms | 0.27 ms | 0.89 ms |
| 20261117 | 92 | 9.88 ms | 0.81 ms | 6.16 ms |

These are CPU timings from matched world-generator sweeps. The first fit in a newly entered neighborhood still has to prepare its source terrain. Native frame pacing and GPU cost remain unmeasured. [Timing and SHA-256 receipts](../../local/verification/coastal-height-v206/cache-benchmark.txt)

At two signed shoreline sites, the fit returned identical half-metre heights along both directions of chunk boundary. A separate seed 731 check found 77 generated road centerline tiles in the coastal apron and verified the plane at their 693 half-metre vertices. At one of those roads, the natural bank 12 m away rises 0.90 m. The 48 sampled pool points met the same datum. [Grade control checks](../../local/verification/coastal-height-v206/grade-controls.txt)

## In-game walks

On two ordinary seeds, the explorer walked 95 signed steps from the upper bank to within two metres of the first lake tile. Each walk descended 6 m. The largest change between adjacent tile centres was 0.26 m on seed 731 and 0.27 m on seed 20261117. Both v205–v206 pairs matched all positions and arrivals, terminal saves apart from the generator version, and decoded PCM audio. Each native save completed a round trip. The RTX 4090 ran the four matched DirectX 12 recordings without new hardware or display events. The two full v206 walks total 638 frames and 42.53 seconds at 15 fps. [Walk profiles](../../local/verification/coastal-height-v206/playable-lake-grades.png) · [Matched native frames](../../local/verification/coastal-height-v206/matched-shorelines.png) · [Native receipts](../../local/verification/coastal-height-v206/native-checks.json) · Gameplay (external artifact: `verification/coastal-height-v206/lake-grade-gameplay.mp4`)

The signed shoreline seam test, four regional lake tests, terrain picking and three habitat model tests passed. Workspace formatting and warning-denying Clippy also passed.
