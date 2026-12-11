# Pocket greens on existing urban frontages

Generator v110 can fit a second public green in a district's first block. The search starts on the finished street, runs along the public side of the block, and only fits outside occupied parcels and the existing verge root and canopy envelopes. It reserves the published crossing and driveway contacts. Established sight areas admit open path and lawn, with clearances checked against the entire envelope of each new planting, bench, and shelter. [Pocket fitting](../../crates/worldgen/src/regional/urban_link/pocket.rs)

The compact program joins two existing sidewalk positions with a narrow path and a short spur to the center. It leaves a two-row planting bed at the rear, with open grass and seats around the path. Bevy uses brick pavers with stone edges from the same signed path and renders the shrubs and lower planting at their signed locations. [Park layout](../../crates/worldgen/src/regional/neighborhood_park.rs) · [Path finishes](../../crates/bevy_client/src/assembly_view/tract.rs)

| Seed | Center | Steps from the two gates | Path cells | Lawn cells | Bed cells | Benches | Flowers | Shrubs |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 42 | `(76537, -232412)` | 6 and 5 | 9 | 21 | 16 | 2 | 9 | 3 |
| 13781 | `(43310, -228918)` | 6 and 5 | 9 | 20 | 16 | 3 | 7 | 4 |
| 731, first site | `(-110423, 181664)` | 6 and 5 | 9 | 20 | 16 | 3 | 12 | 4 |
| 731, second site | `(113054, -290256)` | 6 and 5 | 9 | 20 | 16 | 3 | 11 | 3 |

The census found four additions in 20 urban districts across three seeds. The regression checks both public walks, existing parks, parcels, crossings, roads and verge plants against the archive. The two earlier compact cinema sites remain controls where the existing plant envelopes take the available ground. The sampled pocket beds use low planting and retain the surrounding street trees. [Two-seed regression](..\..\crates\worldgen\tests\ecology\pocket_greens.rs)

## Native pocket-green comparison

| Visit | v109 | v110 |
| --- | --- | --- |
| Seed 42 | ![Public meadow beside the established sidewalk on seed 42](../media/pocket-green-42-v109.jpg) | ![Brick paths, benches and a continuous rear bed in the new pocket](../media/pocket-green-42-v110.jpg) |
| Seed 13781 | ![The second existing public roadside meadow](../media/pocket-green-13781-v109.jpg) | ![The new planted pocket between the same signed sidewalk positions](../media/pocket-green-13781-v110.jpg) |

Each pair walked the same 18 signed positions with nine matching stops and a byte-identical terminal save after normalizing the generator field. Both endpoints cold-loaded and serialized back to the same state in the CPU replay. All four native runs recorded 17 footstep cues and 484,800 decoded audio samples. In each v110 run, ten previously earthen steps used the paved sound.

The docked RTX 4090 rendered the four visits on DirectX 12 in 74–82 seconds per run. They used copied saves, a 150-second watchdog, and live WHEA monitoring. All finished on the same Windows boot with no new hardware or display alerts.
