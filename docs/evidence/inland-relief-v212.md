# Playable inland ridges and denser vegetation, v212

The atlas already reported regional elevation, while playable ground away from the eastern lake used a flat datum. The v212 fitter adds seed-addressed ridges with a curved crest, a shorter flank, a long flank, and a crest height of 4.60–6.00 m before local fitting. Long ends return to the datum within the same signed profile cell. The contrasting slopes draw on the sandstone ridges and broad valleys of Illinois's Shawnee Hills. [Inland profile source](../../crates/worldgen/src/regional/surface_height/inland.rs) · [Illinois State Geological Survey guide](https://library.isgs.illinois.edu/Pubs/pdfs/ftgb/ftgb2009B-gardenofthegods.pdf#page=17)

Only dry, unsettled grass and woodland can rise. The fitter checks finished tile ownership and measures distance to protected ground in the existing terrain halo. Pavement, fields, water, and building approaches provide signed fixed controls. Ridges clear the existing lake apron and the connected drainage uses its existing stages. Paths, vegetation contacts, ground normals and mouse picking read the same half-metre terrain surface. Older saves select their saved generator versions. [Terrain projection](../../crates/worldgen/src/regional/surface_height.rs) · [Camera and rendered contact](..\..\crates\bevy_client\src\assembly_view\mod.rs) · [Terrain and lake sequence](../terrain-climate-plan.md)

Open ground beside the established woodland on a ridge can admit younger oak and birch. Each candidate uses the existing five-metre canopy lattice, keeps the clearance around roads and other surfaces, and checks for forest within six metres. Low vegetation fills more gaps in productive woodland, grass, and banks. Existing roots retain their exact signatures where canopy and habitat inputs agree. At the new young-tree contacts, shade and trunk clearance can change the low layer. Managed beds, agricultural fields and paved approaches keep their existing exclusions. [Canopy lattice](../../crates/worldgen/src/ecology.rs) · [Habitat infill](../../crates/worldgen/src/ecology/habitat_cover.rs)

## Terrain survey

The independent survey discovered two 48-step ascents in ordinary worlds. Both rose from the earlier ground datum. Along the woodland route, the survey also checked 439 road centres and 303 other protected centres in a square around the crest. Every protected centre was level. All quarter-metre samples along two signed edges of every route chunk agreed with their neighbors. Measured transects (external artifact: `verification/inland-relief-v212/inland-elevation-transects.png`) · Discovery and test code (external artifact: `verification/inland-relief-v212/stage-upland.rs`)

| Ordinary route | Start | Crest | Rise | Shared seam samples |
| --- | --- | --- | ---: | ---: |
| Seed 42 wooded ridge | (52020, −229788) | (52020, −229836) | 5.50 m | 582 |
| Seed 20261117 open ridge | (95052, 132732) | (95052, 132684) | 5.73 m | 582 |

## Vegetation census

The census took the union of the 3 × 3 chunk windows around the signed route stops. All earlier low-cover records agreed in these five windows. The established woodland gained 796 ferns and 220 moss patches. The lake window gained 1,204 roots, including 46 rushes and sedges near the wet contact. Its 1,560 sampled water centres stayed at the pool datum. Census and reproducible build inputs (external artifact: `verification/inland-relief-v212/census/run-manifest.json`) · Per-route receipts (external artifact: `verification/inland-relief-v212/census/receipts`)

| Ordinary window | Distinct chunks | v211 low-cover roots | v212 low-cover roots | Gain |
| --- | ---: | ---: | ---: | ---: |
| Woodland, seed 42 | 14 | 5,969 | 6,985 | 17.0% |
| Lake bank, seed 731 | 21 | 6,753 | 7,957 | 17.8% |
| Meadow, seed 20261117 | 15 | 7,174 | 7,409 | 3.3% |
| Wooded ridge, seed 42 | 15 | 6,552 | 7,488 | 14.3% |
| Open ridge, seed 20261117 | 15 | 6,873 | 7,148 | 4.0% |

The two woodland windows had 271 and 197 natural stems. An independent search found a southern pasture-to-woodland contact in seed 42. There, the nine-chunk sample grew from 92 to 104 trees, including nine new oaks and three new birches. All 92 earlier stems were identical. Ten of the new trees stand within 15 m of the surveyed route from `(33220, 192989)` to `(33172, 192989)`. Both generators completed the same 48 steps through the transition. Tree establishment survey (external artifact: `verification/inland-relief-v212/stage-fringe.rs`) · Matched tree and walking receipts (external artifact: `verification/inland-relief-v212-native/fringe-42/matched-cpu.json`)

## Streaming design

The landform gate tests a signed chunk's local envelope before preparing tiles. The same terrain cache holds both lake grades and ridges. A streamed outdoor chunk resolves its immutable surface once and samples all its plants from it. The understory queries natural crown candidates only within its required five-metre halo. Adjacent trees still supply shelter and ownership checks. The lower vegetation keeps at most one root per tile, one render batch per chunk, and the existing 48,000-triangle Near limit. The densest possible 576-root chunk fits in 31,680 triangles with the light forms. [Outdoor assembly](../../crates/bevy_client/src/assembly_view/outdoors.rs) · [Shelter sampling](../../crates/sandbox_world/src/habitat_cover.rs) · [Geometry budget](../../crates/bevy_client/src/assembly_view/outdoors/habitat_cover.rs)

## Live streaming performance

The same optimized development executable ran each ridge itinerary once per generator. Recording was disabled and every sampled update was focused. The 1440 × 900 game window used the docked RTX 4090 with DirectX 12. Each run provided 20 stream-view samples and 30 outdoor-chunk samples. [Live profiling receipts](../../local/verification/inland-relief-v212/live-profiles.json)

| Route | Version | Update samples | Update p95 | Stream CPU p95 | Outdoor chunk CPU p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Wooded ridge | 211 | 896 | 17.93 ms | 4.87 ms | 2.06 ms |
| Wooded ridge | 212 | 899 | 17.93 ms | 7.76 ms | 1.67 ms |
| Open ridge | 211 | 895 | 17.38 ms | 4.12 ms | 1.43 ms |
| Open ridge | 212 | 897 | 17.50 ms | 8.03 ms | 1.67 ms |

The terrain increased stream CPU p95 by 2.89 ms and 3.91 ms on these routes. Game-update p95 rose by 0.001 ms and 0.123 ms. The 16.67 ms p95 target remains open on both routes. Larger height ranges call for measuring the cost of finer slope projection separately from the work of preparing its signed terrain controls.

## Matched in-game walks

Six paired visits covered 333 signed steps and 26 stop arrivals at the wooded ridge, open ridge, young woodland, lake, dry pasture, and established forest. Both sides of each pair agreed on route events, terminal saves apart from the generator version, decoded PCM audio, and the fixed capture clock. The candidate reel contains 1,502 frames at 15 fps. The docked RTX 4090 ran the native 1440 × 900 capture using DirectX 12. The guards recorded no new hardware or display errors during the visits. 100-second gameplay reel (external artifact: `verification/inland-relief-v212/inland-ridges-and-vegetation-gameplay.mp4`) · Matched game views (external artifact: `verification/inland-relief-v212/native-landscape-comparisons.png`) · [Native checks](../../local/verification/inland-relief-v212/native-checks.json)

Seven focused ecology tests, four terrain-surface tests, workspace formatting, and warning-denying workspace Clippy passed.
