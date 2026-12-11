# Riverbank frontage setbacks, v214

Ordinary district lots now test the actual water edge when fitting a building and its private sidewalk lead. The river reserve extends 24 m from the channel edge. The lake reserve follows the existing bank outline. Lake County's conservation plan illustrates how public open space can connect to housing, and Kane County's planning examples show how clustered lots can retain flood-prone ground as common open space. The simulation still has a separate, broader 300 m river floodplain. [Lake County community character plan](https://www.lakecountyil.gov/DocumentCenter/View/2510/Chapter-10-Community-Character-PDF#page=8) · [Kane County conservation subdivision examples](https://www.kanecountyil.gov/Lists/Events/Attachments/7062/2024%20Kane%20County%20NHMP%20Volume%20I%20and%20II%20FEMA%20Approved%20%28Full%20Version%29.pdf#page=198)

The atlas derives the reserve from its existing signed river segments and lake profile. A conservative index query clears dry footprints before the exact geometry check. The district checks ordinary infill, building expansions, attached rows, side-street cottages, and private yards and driveways. It can keep a viable earlier fit when a replacement reaches the reserve. An attached row is checked as a whole so it cannot drop one bay after assigning neighboring party walls. Public roads, street surfaces, the mission lot, and higher-priority site ownership follow their existing rules. [Water-edge index](../../crates/worldgen/src/region/riparian.rs) · [Ordinary frontage fit](../../crates/worldgen/src/regional/riparian_frontages.rs) · [Attached row fit](../../crates/worldgen/src/regional/attached.rs)

Released district yards use a narrow silt toe, grass, and seeded woodland pockets. The natural ground takes the existing landscape material and habitat layers. The exposed river edge carries bank plants, while the farther woodland supports roots and shelter from the same finished tiles. [District tile composition](../../crates/worldgen/src/regional.rs) · [Bank and habitat projection](../../crates/bevy_client/src/assembly_view/landscape.rs)

## Exposure and fitted plans

The v213 census sampled 667 addresses around river contacts in 12 towns across seeds 42, 731, and 20261117. The 16, 24, and 36 m inner bands touched 123, 180, and 254 sampled footprints or approaches. The full floodplain touched 543. The windows deliberately favor riverfront exposure. Their counts describe the earlier layout before the new fit. Survey method and output (external artifact: `verification/riparian-frontages-v214/summary-v213.json`)

Two signed, one-metre plan comparisons cover 10,482 tiles. They contain 394 building or threshold cells inside the reserve in v213 and zero in v214. Their road and water cells match at every measured address. Together the windows gain 919 m² of natural ground. Seed 731 also fits 30 m² of new building footprint outside the reserve and outside the earlier occupied footprint.

| Town | Former door | Retained door | Window | Building and threshold area, v213 → v214 | Natural ground, v213 → v214 |
| --- | --- | --- | --- | ---: | ---: |
| Seed 20261117 | (31913, −27661) | (31913, −27644) | 65 × 78 m | 1,311 → 882 m² | 2,304 → 2,739 m² |
| Seed 731 | (−101411, 29664) | (−101436, 29663) | 82 × 66 m | 1,026 → 566 m² | 2,950 → 3,434 m² |

Both former doors now resolve to unowned grass. The matched retained doors keep their complete structural plans. Seed 20261117 plan (external artifact: `verification/riparian-frontages-v214/town-bank-20261117-plan.png`) · Seed 731 plan (external artifact: `verification/riparian-frontages-v214/town-bank-731-plan.png`) · [Plan checks](../../local/verification/riparian-frontages-v214/native-checks.json)

## Native walks and performance

The paired native walks covered 80 and 114 steps along the actual sidewalks and street crossings. Both versions matched each move, the public surface under each step, stop arrivals, the fixed capture clock, and decoded PCM audio. The terminal saves matched apart from the generator version. The 811-frame reel uses 1440 × 900 native captures at 15 fps on the docked RTX 4090 with DirectX 12. Some existing river-end street surfaces still meet the water abruptly. 54-second gameplay reel (external artifact: `verification/riparian-frontages-v214/riparian-frontages-gameplay.mp4`) · Matched game views (external artifact: `verification/riparian-frontages-v214/matched-riverfront-game-views.png`)

The same optimized executable ran both generator versions with recording disabled. All updates were focused. Each route had one run per version, with the order reversed for the second town. [Live profiles](../../local/verification/riparian-frontages-v214/live-profiles.json)

| Town | v213 update p95 | v214 update p95 | v213 stream CPU p95 | v214 stream CPU p95 |
| --- | ---: | ---: | ---: | ---: |
| Seed 20261117 | 17.85 ms | 17.99 ms | 6.84 ms | 7.47 ms |
| Seed 731 | 17.82 ms | 17.65 ms | 6.75 ms | 8.04 ms |

Stream CPU p95 increased by 0.63 and 1.29 ms in the measured windows. The game-update p95 differed by less than 0.18 ms in both pairs. The 16.67 ms update p95 target remains open.

The three atlas tests, two paired town tests, workspace formatting, and warning-denying Clippy passed.
