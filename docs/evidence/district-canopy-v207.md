# Street and park canopy, v207

District tree fitting now runs after paving, entrances, drives, crossings, transit and park facilities are placed. A seeded row follows actual curbs and sidewalks in ordinary settlement tracts and urban districts. The fitter tries a larger crown first and uses a narrower form where the ground and clearance allow it. Parks use sampled clear lawn for closely spaced groups while keeping gates, pavilions, benches, courts and the central walk legible. The smaller verge and park trees also contribute to spacing and shade. [Final planting fit](../../crates/worldgen/src/regional/district_canopy.rs)

Trunks occupy signed grass cells. The fit checks a planting footprint beyond the trunk, protects crossing approaches, and spaces crowns against neighboring trees jointly across chunk boundaries. Oak and birch stay over planted ground. The high-branched elm can project above a signed walk with at least 3 m of modeled clearance at its smallest size. Roads and building footprints exclude these crowns. The new roots supply shade to natural ground cover through the existing habitat projection. [Root and crown validation](..\..\crates\worldgen\tests\ecology\urban_verges.rs) · [Understory shelter](../../crates/sandbox_world/src/habitat_cover.rs)

The original elm model has a clear stem, rising scaffold limbs and a vase silhouette. Fitted street specimens stand 6.8–8.5 m high. Three forms share the same planting pivot and bounds at all detail levels. The mesh uses 1,184, 770 and 294 triangles at Near, Mid and Far. The original shared oak leaf mask and layered sprays give the elm a fuller crown with its own vertex palette. Crowns fade when they intersect the camera sightline to the explorer. A small, irregular soil collar seats each Near trunk. Chicago’s street design reference treats the planted strip and clear pedestrian space as separate constraints. The planted rows follow that spatial relationship. [Chicago street and site plan standards](https://www.chicago.gov/dam/city/depts/cdot/StreetandSitePlanDesignStandards407.pdf#page=16) · [University of Minnesota elm morphology](https://trees.umn.edu/research/elm-selection-program) · [Original canopy geometry](../../crates/bevy_client/src/assembly_view/canopy/refined.rs)

The purchased Geo-Scatter proximity-mask source separates proximity sampling from distribution and uses a nearest-particle lookup. The final district fit follows a related order with its own signed chunk index and checks for already established crowns. The native outdoor projection also combines static crossed cards into one chunk mesh with the original texture atlas coordinates. Up to twelve Near plants keep individual wind. The Mid filter and terrain contact still use the same plant recipes. The district fit admits at most eight new trunks to a 24 m chunk. [Plant projection](../../crates/bevy_client/src/assembly_view/outdoors.rs) · [Static card mesh](../../crates/bevy_client/src/assembly_view/outdoors/batched_cards.rs)

## District and render measurements

The two generated land plans matched their v206 counterparts before the tree fit. Within the surveyed tract, district, and park footprints, seed 42 gained 197 trees above 116 existing street and park trees. Seed 731 gained 246 above 125. These placements belong to the normal generator and the two witnesses select walks through the resulting sites.

| Survey window | Earlier managed crown area | v207 managed crown area | New trees in the window |
| --- | ---: | ---: | ---: |
| Seed 42 residential street | 0 m² | 242 m² | 12 |
| Seed 731 neighborhood park | 18.5 m² | 139.5 m² | 4 |

Areas are estimated from signed crown envelopes on a half-metre grid across the selected windows. [Crown and route plan](../../local/verification/district-canopy-v207/street-and-park-crowns.png)

Four ordinary mesic woodland chunks on seed 42 had 728 identical accepted tall fern records in v206 and v207. Applying the v207 renderer's Near batch and wind limits to those records reduces their projected entities from 728 to 52 and keeps the 2,912 triangles. The batch uses 206,720 more raw vertex and index bytes. At Mid, the same projection gives four static entities for 240 filtered plants. Actual GPU draws and frame timing remain unmeasured. [Woodland workload receipt](../../local/verification/district-canopy-v207/card-budget.txt)

## In-game comparison

The seed 42 street walk covered 37 signed steps beside occupied houses and driveways. The seed 731 park walk covered 32 steps past the benches and pavilion. Both pairs matched the expected stop order, signed positions, terminal save contents apart from their generator version, and decoded PCM audio. The docked RTX 4090 rendered all four matched clips on DirectX 12 without new display or hardware events. The two v207 walks run 22.93 seconds at 15 fps. [Matched in-game views](../../local/verification/district-canopy-v207/matched-native-canopy.png) · Gameplay (external artifact: `verification/district-canopy-v207/district-canopy-gameplay.mp4`) · [Capture checks](../../local/verification/district-canopy-v207/native-checks.json)

An additional movement regression test confirmed that the player's step stops at the fitted grass trunk cell. Canopy geometry, minimum branch clearance across all detail levels, root ownership, the legacy verge plan, and the static plant atlas projection passed their focused checks.

The clips were recorded before the final trunk-collision correction. Both complete walks replayed against the corrected simulation with all signed steps and terminal save contents matching. [Final route replay](../../local/verification/district-canopy-v207/final-route-replay.txt)
