# Green belts on existing urban streets

The v106 fitter starts at the signed block edge, checks for the existing carriageway and two rows of sidewalk, and searches inward for public meadow. It plants oak or birch above a lower group of branching shrubs, flowers and ground cover. Seeded spacing and crown profiles create breaks along a frontage. The fit checks the full crown envelope, grade and water, and leaves at least six metres at crossing mouths and park gates. All roots belong to one signed chunk. [World fit](../../crates/worldgen/src/regional/urban_verges.rs) · [Two-seed regression](..\..\crates\worldgen\tests\ecology\urban_verges.rs)

| Seed | Planted districts | New trees | New understory placements |
| --- | ---: | ---: | ---: |
| 42 | 7 | 92 | 341 |
| 13781 | 6 | 62 | 218 |

The renderer uses the regional oak and birch crown forms, batches branching shrubs by chunk, and uses the original flowering model or its lower-detail projection. It removes the generic grass card on a managed stem's own square. Walks, curb approaches, parcels and the terrain beneath each canopy retain their existing positions and movement rules. [Landscape projection](../../crates/bevy_client/src/assembly_view/outdoors.rs)

## Native street comparison

| Ordinary sidewalk | v105 | v106 |
| --- | --- | --- |
| Eastbound on seed 42 | ![Existing open meadow at the roadside](../media/urban-green-belt-42-v105.jpg) | ![The same edge with fitted trees and lower plantings](../media/urban-green-belt-42-v106.jpg) |
| Southbound on seed 13781 | ![Existing road edge beside apartment buildings](../media/urban-green-belt-13781-v105.jpg) | ![Oak and birch shade beside the same sidewalk](../media/urban-green-belt-13781-v106.jpg) |

The docked RTX 4090 rendered all four matched walks on DirectX 12. Each pair shared 17 signed positions, three arrival events, all 216,000 decoded mono samples, and the terminal save after normalizing the generator field. A separate Radeon 8060S replay of seed 42 reproduced the v106 route report, terminal save and decoded audio. At the midpoint, the median of the largest RGB-channel difference per pixel was one level out of 255, and the 95th percentile was two levels. The two same-seed launches took 64.36 and 65.29 seconds respectively.

Each capture used a copy of its input save, a separate output folder, and a 150-second process watchdog. The runs were serial. Windows reported the same boot and no new hardware or display alerts during the five runs. The RTX 4090 reported 33.28–34.59 °C in the checks before and after the captures.
