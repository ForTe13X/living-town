# Civic crossings for connected neighborhood services, v189

## Site fit

The district fitter uses the post office's public sidewalk, the fieldhouse's signed entrance walk, and the bus stop that serves the fieldhouse. It measures current distances through the existing public sidewalks and marked crossings. A new two-lane crossing fits only when it can shorten both walks by at least 12 m. The fitter checks the seven road cells in each lane, both curb ramps, the continuing sidewalks, grade and land ownership. Bus berths and turns, service drives, and existing crossings stay available to their established users. [Civic crossing fitter](../../crates/worldgen/src/regional/urban_link/civic_crossings.rs)

Chicago's published Complete Streets examples include a midblock crossing connecting a school building with its sports field and a neighborhood greenway. The game's siting rule applies the same idea to the actual facilities and sidewalks generated on each block. [Chicago Complete Streets case study](https://chicago.gov/city/en/sites/complete-streets-chicago/home/featured-projects-and-innovations/CompleteStreets2024Highlights.html)

The Bevy view applies broad road bars and flush tactile ramps to the fitted lanes. Ramp cells take the place of curbside poles where the two would share a cell. Optional wayfinding posts sit on clear verge cells with both faces readable. The original Prairie enamel and Art Deco models use ground origins and fit a footprint under 0.44 × 0.34 m. The signed marker cells also participate in ordinary collision. [Paving and paint](../../crates/bevy_client/src/assembly_view/tract/crossing.rs) · [Original model builder](../../tools/art_pipeline/build_civic_links189.py)

## Walks and transit

When the player's destination can be reached over these district sidewalks, the ordinary right-click route prefers the signed public walk. The bus already yields to a pedestrian in its swept lane. The crossing retains that same road space and collision behavior. [Player route](../../crates/bevy_client/src/bin/sandbox.rs) · [Bus movement and yielding](../../crates/sandbox_world/src/transit.rs)

| Seed | Public walk | v188 | v189 |
| --- | --- | ---: | ---: |
| 731 | Post-office sidewalk to fieldhouse sidewalk | 33 m | 17 m |
| 731 | Post-office sidewalk to bus boarding | 46 m | 20 m |
| 42 | Post-office sidewalk to fieldhouse sidewalk on the same side | 23 m | 23 m |

The seed 731 crossing connects ramp cells at x 112997 and x 112989 on rows −290251 and −290250. Both verges admit a marker. The original crossings, parcel plans, transit stops and road tiles agree with the paired v188 world. Both seed 42 entrances open onto the same sidewalk. [Paired geometry tests](..\..\crates\worldgen\tests\transport\civic_crossings.rs)

A further census covered seeds 97, 191, 13781 and 20261117. Across the 27 surveyed urban districts, the four other post office and fieldhouse clusters linked to the same bus service already reached the shortest grid distance for both public walks. The tests also run the normal player routing function and check that the road bars meet across the lane seam in every orientation. Workspace formatting and strict Clippy passed.

## Native play

The matched seed 731 visit covers 50 steps across 12 stops, including the post-office entrance, both curb ramps, the fieldhouse entrance and the bus boarding point. Both versions record 449 frames at 1440 × 900 and 15 fps. The signed positions, route events and decoded audio match exactly. The terminal save contents match after removing the generator version. The seed 42 same-side control also matches all 35 steps, four stops, 201 frames per take, decoded audio, route events and terminal save contents after version normalization.

A separate 84-frame recording starts from a normal save on the new crossing at tick 16. At tick 21 the shuttle yields to the player through its real swept-road rule. The yield checkpoint restores the same bus pose and serialized state. The player then clears three tiles to the west curb. All five native captures selected the RTX 4090 through DX12 on the same system boot and reported zero new hardware or display alerts.
